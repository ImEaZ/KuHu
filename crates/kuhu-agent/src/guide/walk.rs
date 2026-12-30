//! Takes the person from one step to the next, on a thread of its own.
use super::eye::{Eye, within};
use super::{Act, End, Plan, Step, Target};
use kuhu_cursor::annotate::{self, AnnotationItem, Bounds, NewMark, Pin, corner, window_for};
use kuhu_cursor::hands::{self, Button, Did, Listening};
use kuhu_cursor::{CursorAnimator, LumaFrame, capture_cv_frame, foreground_window_rect};
use kuhu_uia::{Hit, Reading, Rect, UiNode, UiaEngine, find::EXACT};
use parking_lot::Mutex;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use tokio::runtime::Handle;
use tokio::sync::watch;

pub(super) enum Note {
    Did(Did),
    /// Steps were added, or there will be no more.
    Plan,
    Say(Order),
    /// Whether the control of a later step is there already.
    Ahead(usize, Option<Target>),
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Order {
    Next,
    Back,
    Again,
}

/// What a guide does with the screen.
pub(super) trait Screen {
    /// Looks for the control of a step. The one closest to `near` is meant if several fit.
    fn find(&mut self, step: &Step, near: Option<(i32, i32)>) -> Option<Target>;
    /// Does that in the background and sends `Note::Ahead`.
    fn peek(&mut self, index: usize, step: &Step);
    /// What a control is like now. `None` if it didn't answer.
    fn read(&mut self, target: &Target) -> Option<Reading>;
    /// Brings a control into view that is on the page already.
    fn scroll_to(&mut self, step: &Step);
    /// Whether the picture has changed since the last call.
    fn is_changing(&mut self) -> bool;
    fn show(&mut self, step: &Step, badge: String, target: Option<&Target>) -> Option<u64>;
    fn finish(&mut self, mark: u64);
    fn remove(&mut self, mark: u64);
    /// Reminds of a mark.
    fn call(&mut self, mark: u64);
    /// Which shortcut to watch for.
    fn expect(&mut self, keys: Option<&str>);
    /// How long nobody touched mouse or keyboard.
    fn idle(&mut self) -> Duration;
}

const fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

/// How often a control is read while its step lasts.
const LOOK: Duration = ms(50);
/// An app needs this long to start reacting to a click.
const REACTION: Duration = ms(120);
/// A window that hasn't changed for this long isn't loading any more.
const QUIET: Duration = ms(900);
enum Went {
    /// The step is done.
    On,
    To(usize),
    /// Its control isn't there any more.
    Lost,
    Over(End),
    Stopped,
}

pub(super) struct Walk<S> {
    screen: S,
    plan: Arc<Mutex<Plan>>,
    notes: mpsc::Receiver<Note>,
    news: watch::Sender<Option<String>>,
    down: Option<Button>,
    last_click: Option<((i32, i32), Instant)>,
    /// Clicks since the last step was done.
    clicks: Vec<(i32, i32)>,
    /// The control of a later step, if it was found early.
    ahead: Option<(usize, Target)>,
    returns: usize,
    /// Without any sign of the person for this long, they have left.
    away: Duration,
}

impl<S: Screen> Walk<S> {
    pub fn new(screen: S, plan: Arc<Mutex<Plan>>, notes: mpsc::Receiver<Note>, news: watch::Sender<Option<String>>) -> Self {
        Self { screen, plan, notes, news, down: None, last_click: None, clicks: Vec::new(), ahead: None, returns: 0, away: Duration::from_secs(180) }
    }

    pub fn run(mut self) {
        let mut index = 0;
        let end = loop {
            let Some(step) = self.step(index) else {
                if !self.plan.lock().open { break End::Done }
                // The model is still writing.
                if let Some(Went::Stopped) = self.pause(ms(500), index) { return }
                continue;
            };
            self.plan.lock().at = index;
            let _ = self.news.send(Some(step.say.clone()));
            index = match self.one(index, &step) {
                Went::On => index + 1,
                Went::To(other) => other,
                Went::Lost => break End::Stuck,
                Went::Over(end) => break end,
                Went::Stopped => return,
            };
        };
        self.plan.lock().end = Some(end);
        let _ = self.news.send(None);
    }

    fn step(&self, index: usize) -> Option<Step> {
        self.plan.lock().steps.get(index).cloned()
    }

    fn one(&mut self, index: usize, step: &Step) -> Went {
        let mut was_there = false;
        loop {
            let target = if step.has_target() {
                match self.seek(index, step, was_there) { Ok(target) => Some(target), Err(went) => return went }
            } else {
                None
            };
            match self.watch(index, step, target) {
                Went::Lost => was_there = true,
                went => return went,
            }
        }
    }

    /// Keeps track of clicks.
    fn saw(&mut self, did: Did, now: Instant) {
        match did {
            Did::Press(button, ..) => self.down = Some(button),
            Did::Release(button, x, y) if self.down.take() == Some(button) && button == Button::Left => {
                // The second half of a double click belongs to the first.
                let again = self.last_click.is_some_and(|(at, when)| now - when < ms(500) && (at.0 - x).abs() + (at.1 - y).abs() < 10);
                if !again { self.clicks.push((x, y)); }
                self.last_click = Some(((x, y), now));
            }
            _ => {}
        }
    }

    /// Lets time pass until something decides about the step.
    fn pause(&mut self, time: Duration, index: usize) -> Option<Went> {
        let until = Instant::now() + time;
        loop {
            match self.notes.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Note::Did(did)) => self.saw(did, Instant::now()),
                Ok(Note::Say(Order::Next)) => return Some(Went::On),
                Ok(Note::Say(Order::Back)) => return Some(Went::To(index.saturating_sub(1))),
                Ok(Note::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => return Some(Went::Stopped),
                Ok(Note::Plan) if time > ms(200) => return None,
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Timeout) => return None,
            }
        }
    }

    /// The same control at the place where it is now.
    fn again(&mut self, target: &Target) -> Option<Target> {
        match self.screen.read(target)? {
            Reading::Here(node) if is_same(target, &node) => {
                let at = crate::marks::bounds(node.rect);
                Some(Target { at, node: target.node.is_some().then_some(*node), ..target.clone() })
            }
            _ => None,
        }
    }

    /// Waits until the control of a step is there and stands still.
    fn seek(&mut self, index: usize, step: &Step, was_there: bool) -> Result<Target, Went> {
        let near = self.last_click.map(|c| c.0);
        let mut known = self.ahead.take().filter(|a| a.0 == index).map(|a| a.1).or_else(|| step.target.clone().filter(|_| !was_there));
        let began = Instant::now();
        let (mut changed, mut looked, mut scrolled) = (began, began, false);
        let (mut last, mut partly, mut later) = (None, None::<Instant>, None::<bool>);
        loop {
            let found = known.take().and_then(|t| self.again(&t))
                .or_else(|| if step.names.is_empty() { None } else { self.screen.find(step, near) });
            let now = Instant::now();
            if let Some(target) = found {
                // The right one may still be on its way if this one is only called something like it.
                let sure = target.exact || now - *partly.get_or_insert(now) > ms(600);
                let still = last.replace(target.at) == Some(target.at);
                if sure && still && self.last_click.is_none_or(|c| now - c.1 >= REACTION) {
                    return Ok(target);
                }
                if target.exact { known = Some(target); }
                if let Some(went) = self.pause(ms(16), index) { return Err(went) }
                continue;
            }
            (last, partly) = (None, None);
            if now - looked > ms(200) {
                looked = now;
                if self.screen.is_changing() { changed = now; }
                // What the next step needs has appeared, so the person has got there on their own.
                if let Some(next) = self.step(index + 1).filter(|n| !n.names.is_empty()) {
                    let there = self.screen.find(&next, near).filter(|t| t.exact);
                    if later == Some(false) && let Some(target) = there {
                        self.ahead = Some((index + 1, target));
                        return Err(Went::To(index + 1));
                    }
                    later.get_or_insert(there.is_some());
                }
            }
            let waited = now - began;
            if !scrolled && waited > ms(450) && !step.names.is_empty() {
                scrolled = true;
                self.screen.scroll_to(step);
            }
            if waited > ms(1600) && now - changed > QUIET || waited > Duration::from_secs(12) {
                return Err(self.give_up(index, was_there));
            }
            if let Some(went) = self.pause(ms(60), index) { return Err(went) }
        }
    }

    /// A menu that has closed is opened again by the step before.
    fn give_up(&mut self, index: usize, was_there: bool) -> Went {
        let before = index.checked_sub(1).and_then(|i| self.step(i)).filter(|s| s.has_target() && matches!(s.act, Act::Click | Act::RightClick | Act::DoubleClick));
        if was_there && self.returns < 2 && let Some(step) = before {
            let there = match &step.target {
                Some(target) if step.names.is_empty() => self.again(target),
                _ => self.screen.find(&step, None),
            };
            if there.is_some() {
                self.returns += 1;
                return Went::To(index - 1);
            }
        }
        Went::Lost
    }

    /// Shows a step until it is done.
    fn watch(&mut self, index: usize, step: &Step, mut target: Option<Target>) -> Went {
        let began = Instant::now();
        let mut eye = Eye::new(step, target.as_ref().map(|t| t.at), target.as_ref().and_then(|t| t.node.clone()), began);
        // They may have been quicker than the mark.
        let early = step.act == Act::Click && target.as_ref().is_some_and(|t| self.clicks.iter().any(|c| within(t.at, 4, *c)));
        self.clicks.clear();
        if early || eye.is_needless() {
            return Went::On;
        }
        let badge = self.plan.lock().badge(index);
        let mut mark = self.screen.show(step, badge.clone(), target.as_ref());
        self.screen.expect(step.keys.as_deref().filter(|_| step.act == Act::Press));
        let (mut looked, mut called, mut gone, mut hidden) = (began, began, None::<Instant>, false);
        // Whether the next step's control was there from the start, and what is known about it.
        let (mut there, mut next, mut peeked, mut waiting, mut busy) = (None::<bool>, None::<Target>, began, false, false);
        let went = loop {
            let note = self.notes.recv_timeout(LOOK.saturating_sub(looked.elapsed()));
            let now = Instant::now();
            match note {
                Ok(Note::Did(did)) => {
                    self.saw(did, now);
                    busy = true;
                    if eye.did(did, now) { break Went::On }
                    // Whoever uses the next control is done with this one.
                    if let (Did::Release(Button::Left, ..), Some(click), Some(other)) = (did, self.clicks.last().copied(), &next)
                        && self.again(&other.clone()).is_some_and(|t| within(t.at, 4, click))
                    {
                        let clicked = self.step(index + 1).is_some_and(|s| s.act == Act::Click);
                        break Went::To(index + if clicked { 2 } else { 1 });
                    }
                }
                Ok(Note::Say(Order::Next)) => break Went::On,
                Ok(Note::Say(Order::Back)) => break Went::To(index.saturating_sub(1)),
                Ok(Note::Say(Order::Again)) => {
                    called = now;
                    if hidden { self.screen.scroll_to(step) }
                    if let Some(mark) = mark { self.screen.call(mark) }
                    let _ = self.news.send(Some(step.say.clone()));
                }
                Ok(Note::Ahead(i, found)) if i == index + 1 => {
                    waiting = false;
                    match there {
                        None => (there, next) = (Some(found.is_some()), found),
                        Some(false) if found.as_ref().is_some_and(|t| t.exact) => {
                            self.ahead = found.map(|t| (i, t));
                            break Went::On;
                        }
                        _ => {}
                    }
                }
                Ok(Note::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => break Went::Stopped,
                Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if now - looked < LOOK {
                continue;
            }
            looked = now;
            if let Some(t) = &target {
                match self.screen.read(t) {
                    Some(Reading::Here(node)) if is_same(t, &node) => {
                        (gone, hidden) = (None, false);
                        if t.node.is_some() { eye.sees(*node, now) } else { eye.moved(crate::marks::bounds(node.rect)) }
                    }
                    Some(Reading::Hidden) => (gone, hidden) = (None, true),
                    Some(_) => { gone.get_or_insert(now); }
                    None => {}
                }
            }
            if eye.is_done(now) { break Went::On }
            if let Some(since) = gone.filter(|since| now - *since > ms(100)) {
                // Pages often replace a control by a new one that looks the same.
                let near = target.as_ref().map(|t| ((t.at.0 + t.at.2) / 2, (t.at.1 + t.at.3) / 2));
                let new = if step.names.is_empty() { None } else { self.screen.find(step, near).filter(|t| t.exact) };
                if let Some(new) = new {
                    // By then its mark has left.
                    if now - since > ms(1300) {
                        if let Some(old) = mark { self.screen.remove(old) }
                        mark = self.screen.show(step, badge.clone(), Some(&new));
                    }
                    eye.moved(new.at);
                    (target, gone) = (Some(new), None);
                } else if now - since > ms(700) {
                    break Went::Lost;
                }
            }
            let due = match there {
                None => now - began > ms(200),
                Some(false) => (busy || gone.is_some()) && now - peeked > ms(450),
                Some(true) => false,
            };
            if due && !waiting && let Some(later) = self.step(index + 1).filter(|n| !n.names.is_empty()) {
                (waiting, busy, peeked) = (true, false, now);
                self.screen.peek(index + 1, &later);
            }
            // Whoever asked by voice may not have touched anything for a long time.
            let present = self.plan.lock().heard.map_or(began, |h| h.max(began));
            let idle = self.screen.idle().min(now.saturating_duration_since(present));
            if idle > self.away { break Went::Over(End::Idle) }
            let patience = if called == began { ms(5000) } else { ms(10_000) };
            if step.act != Act::Look && now - called > patience && idle > ms(4000) {
                called = now;
                if hidden { self.screen.scroll_to(step) } else if let Some(mark) = mark { self.screen.call(mark) }
            }
        };
        self.screen.expect(None);
        if let Some(mark) = mark {
            match went {
                Went::On if step.act != Act::Look => self.screen.finish(mark),
                Went::To(other) if other > index => self.screen.finish(mark),
                _ => self.screen.remove(mark),
            }
        }
        // The click that finished this step says nothing about the next one.
        self.clicks.clear();
        went
    }
}

fn is_same(target: &Target, node: &UiNode) -> bool {
    target.node.as_ref().is_none_or(|n| n.name == node.name || n.name.is_empty())
}

/// The real screen.
pub(super) struct Desk {
    uia: UiaEngine,
    runtime: Handle,
    cursor: Option<CursorAnimator>,
    notes: mpsc::Sender<Note>,
    hands: Listening,
    /// The app in front.
    window: isize,
    /// Where the guide has found its last control, which may be beside the app in front.
    place: isize,
    picture: Option<LumaFrame>,
    escape: bool,
}

impl Desk {
    pub fn new(uia: UiaEngine, cursor: Option<CursorAnimator>, notes: mpsc::Sender<Note>, window: isize) -> anyhow::Result<Self> {
        let tell = notes.clone();
        let hands = hands::listen(move |did| { let _ = tell.send(Note::Did(did)); })?;
        Ok(Self { uia, runtime: Handle::try_current()?, cursor, notes, hands, window, place: window, picture: None, escape: false })
    }

    /// The windows to look for a control in, the most likely one first.
    fn windows(&mut self) -> Vec<isize> {
        let front = self.front();
        let beside = Some(self.place).filter(|w| *w != front && *w != 0 && corner(*w).is_some());
        std::iter::once(front).chain(beside).collect()
    }

    /// The window in front, unless that is KuHu's own.
    fn front(&mut self) -> isize {
        if let Some((window, ..)) = foreground_window_rect().filter(|w| !annotate::is_own_window(w.0)) {
            self.window = window;
        }
        self.window
    }
}

fn target(hit: Hit) -> Target {
    Target::control(hit.window, hit.node, hit.held, hit.score >= EXACT)
}

/// Looks for a control in several windows.
async fn search(uia: UiaEngine, windows: Vec<isize>, names: Vec<String>, role: Option<String>, near: Option<(i32, i32)>) -> Option<Target> {
    let mut best: Option<Target> = None;
    for window in windows {
        let Some(hit) = uia.find(window, names.clone(), role.clone(), near).await.ok().flatten() else { continue };
        let found = target(hit);
        if found.exact { return Some(found) }
        best.get_or_insert(found);
    }
    best
}

impl Screen for Desk {
    fn find(&mut self, step: &Step, near: Option<(i32, i32)>) -> Option<Target> {
        let windows = self.windows();
        let found = self.runtime.block_on(search(self.uia.clone(), windows, step.names.clone(), step.role.clone(), near))?;
        if found.exact { self.place = found.window }
        Some(found)
    }

    fn peek(&mut self, index: usize, step: &Step) {
        let found = search(self.uia.clone(), self.windows(), step.names.clone(), step.role.clone(), None);
        let notes = self.notes.clone();
        self.runtime.spawn(async move {
            let _ = notes.send(Note::Ahead(index, found.await));
        });
    }

    fn read(&mut self, target: &Target) -> Option<Reading> {
        if let Some(held) = &target.held {
            return held.read();
        }
        let Some((x, y)) = corner(target.window) else { return Some(Reading::Gone) };
        let (dx, dy) = (x - target.corner.0, y - target.corner.1);
        let (l, t, r, b) = target.at;
        let rect = Rect { left: l + dx, top: t + dy, right: r + dx, bottom: b + dy };
        Some(Reading::Here(Box::new(UiNode { rect, ..UiNode::default() })))
    }

    fn scroll_to(&mut self, step: &Step) {
        for window in self.windows() {
            if self.runtime.block_on(self.uia.reveal(window, step.names.clone(), step.role.clone())).unwrap_or(false) { break }
        }
    }

    fn is_changing(&mut self) -> bool {
        let window = self.front();
        let Ok(now) = capture_cv_frame(Some(window)) else { return false };
        let changed = self.picture.as_ref().is_some_and(|old| old.diff(&now).is_visual_change());
        self.picture = Some(now);
        changed
    }

    fn show(&mut self, step: &Step, badge: String, target: Option<&Target>) -> Option<u64> {
        let mark = match target {
            Some(target) => {
                let (l, t, r, b): Bounds = target.at;
                let window = window_for((l + r) / 2, (t + b) / 2, target.window);
                // Following a control needs the runtime.
                let _context = self.runtime.enter();
                let locate = target.held.clone().zip(target.node.clone())
                    .map(|(held, node)| crate::marks::follow(held, node, self.uia.clone(), window));
                NewMark { badge: Some(badge), pin: Some(Pin { window, locate }), ..NewMark::from(target.mark(&step.say)) }
            }
            None => {
                let window = self.front();
                let (l, t, r, b) = foreground_window_rect().filter(|w| w.0 == window).map_or_else(
                    || { let s = kuhu_cursor::screenshot::primary_screen(); (s.0, s.1, s.0 + s.2, s.1 + s.3) }, |w| (w.1, w.2, w.3, w.4),
                );
                let item = AnnotationItem::Label { x: (l + r) / 2, y: t + (b - t) * 4 / 5, text: step.say.clone(), color: None };
                let pin = (window != 0).then_some(Pin { window, locate: None });
                NewMark { badge: Some(badge), letters: Some(20.), middle: true, pin, ..NewMark::from(item) }
            }
        };
        annotate::show_marks(vec![mark], 0, true, self.cursor.as_ref()).ok()?.first().copied()
    }

    fn finish(&mut self, mark: u64) {
        annotate::finish_mark(mark);
    }

    fn remove(&mut self, mark: u64) {
        annotate::remove_mark(mark);
    }

    fn call(&mut self, mark: u64) {
        annotate::call_mark(mark);
    }

    fn expect(&mut self, keys: Option<&str>) {
        self.hands.expect(keys);
        self.escape = keys.is_some_and(|k| k.to_lowercase().contains("esc"));
    }

    fn idle(&mut self) -> Duration {
        // Esc stops KuHu, unless the step asks for it.
        if self.escape { kuhu_cursor::input::allow_escape(400) }
        hands::idle()
    }
}

#[cfg(all(test, windows))]
#[path = "live_tests.rs"]
pub(super) mod live_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use kuhu_uia::UiAction;

    /// A window with controls that come and go.
    #[derive(Default)]
    struct Window {
        /// Name, place and what is written in it.
        controls: Vec<(&'static str, Bounds, Option<String>)>,
        log: Vec<String>,
        marks: Vec<(u64, String)>,
        shortcut: Option<String>,
        idle: Duration,
        /// Scrolling brings these into view.
        below: Vec<(&'static str, Bounds)>,
    }

    struct Fake {
        window: Arc<Mutex<Window>>,
        notes: mpsc::Sender<Note>,
    }

    fn node(name: &str, at: Bounds, value: Option<String>) -> UiNode {
        let role = if value.is_some() { "edit" } else { "btn" };
        UiNode {
            name: name.into(), role: role.into(), has_focus: value.is_some(), value, actions: vec![UiAction::Value], is_enabled: true,
            rect: Rect { left: at.0, top: at.1, right: at.2, bottom: at.3 }, ..UiNode::default()
        }
    }

    impl Screen for Fake {
        fn find(&mut self, step: &Step, _near: Option<(i32, i32)>) -> Option<Target> {
            let window = self.window.lock();
            let (name, at, value) = window.controls.iter().find(|c| step.names.iter().any(|n| n == c.0))?.clone();
            Some(Target::control(0, node(name, at, value), None, true))
        }

        fn peek(&mut self, index: usize, step: &Step) {
            let found = self.find(step, None);
            let _ = self.notes.send(Note::Ahead(index, found));
        }

        fn read(&mut self, target: &Target) -> Option<Reading> {
            let window = self.window.lock();
            let name = &target.node.as_ref()?.name;
            let found = window.controls.iter().find(|c| c.0 == name.as_str());
            Some(found.map_or(Reading::Gone, |(name, at, value)| Reading::Here(Box::new(node(name, *at, value.clone())))))
        }

        fn scroll_to(&mut self, step: &Step) {
            let mut window = self.window.lock();
            if let Some(i) = window.below.iter().position(|c| step.names.iter().any(|n| n == c.0)) {
                let (name, at) = window.below.remove(i);
                window.controls.push((name, at, None));
            }
        }

        fn is_changing(&mut self) -> bool {
            false
        }

        fn show(&mut self, step: &Step, badge: String, _target: Option<&Target>) -> Option<u64> {
            let mut window = self.window.lock();
            window.log.push(format!("{badge} {}", step.say));
            let id = window.log.len() as u64;
            window.marks.push((id, step.say.clone()));
            Some(id)
        }

        fn finish(&mut self, mark: u64) {
            self.remove(mark);
            self.window.lock().log.push("done".into());
        }

        fn remove(&mut self, mark: u64) {
            self.window.lock().marks.retain(|m| m.0 != mark);
        }

        fn call(&mut self, _mark: u64) {
            self.window.lock().log.push("look here".into());
        }

        fn expect(&mut self, keys: Option<&str>) {
            self.window.lock().shortcut = keys.map(Into::into);
        }

        fn idle(&mut self) -> Duration {
            self.window.lock().idle
        }
    }

    struct Person {
        window: Arc<Mutex<Window>>,
        plan: Arc<Mutex<Plan>>,
        notes: mpsc::Sender<Note>,
        news: watch::Receiver<Option<String>>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    const FILE: Bounds = (0, 0, 60, 24);
    const EXPORT: Bounds = (0, 80, 160, 104);
    const NAME: Bounds = (300, 300, 600, 330);
    const SAVE: Bounds = (620, 300, 700, 330);

    fn click(name: &str) -> Step {
        Step { act: Act::Click, say: format!("Click {name}"), names: vec![name.into()], role: None, text: None, keys: None, enter: false, target: None }
    }

    fn typing(name: &str, text: &str) -> Step {
        Step { act: Act::Type, say: format!("Type {text}"), text: Some(text.into()), ..click(name) }
    }

    fn start(controls: &[(&'static str, Bounds)], steps: Vec<Step>, open: bool) -> Person {
        let controls = controls.iter().map(|c| (c.0, c.1, (c.0 == "Name").then(String::new))).collect();
        let window = Arc::new(Mutex::new(Window { controls, ..Window::default() }));
        let plan = Arc::new(Mutex::new(Plan { steps, open, ..Plan::default() }));
        let (notes, rx) = mpsc::channel();
        let (news, told) = watch::channel(None);
        let mut walk = Walk::new(Fake { window: window.clone(), notes: notes.clone() }, plan.clone(), rx, news);
        walk.away = ms(400);
        Person { window, plan, notes, news: told, thread: Some(std::thread::spawn(move || walk.run())) }
    }

    impl Person {
        fn until(&self, what: &str, done: impl Fn(&Window) -> bool) {
            let began = Instant::now();
            while !done(&self.window.lock()) {
                assert!(began.elapsed() < Duration::from_secs(12), "{what}: {:?}", self.window.lock().log);
                std::thread::sleep(ms(4));
            }
        }

        fn sees(&self, say: &str) {
            self.until(say, |w| w.marks.iter().any(|m| m.1 == say) && w.marks.len() == 1);
        }

        fn click(&self, at: Bounds) {
            let (x, y) = ((at.0 + at.2) / 2, (at.1 + at.3) / 2);
            for did in [Did::Press(Button::Left, x, y), Did::Release(Button::Left, x, y)] { self.notes.send(Note::Did(did)).unwrap(); }
        }

        fn has(&self, name: &'static str, at: Bounds) {
            self.window.lock().controls.push((name, at, None));
        }

        fn loses(&self, name: &str) {
            self.window.lock().controls.retain(|c| c.0 != name);
        }

        fn writes(&self, text: &str) {
            for control in &mut self.window.lock().controls { if let Some(v) = &mut control.2 { *v = text.into(); } }
        }

        fn end(mut self) -> (Option<End>, Vec<String>) {
            self.thread.take().unwrap().join().unwrap();
            let window = self.window.lock();
            assert!(window.marks.is_empty(), "something was left behind: {:?}", window.marks);
            (self.plan.lock().end, window.log.clone())
        }
    }

    #[test]
    fn each_step_appears_as_soon_as_the_one_before_is_done() {
        let p = start(&[("File", FILE)], vec![click("File"), click("Export"), typing("Name", "report"), click("Save")], false);
        p.sees("Click File");
        p.click(SAVE);
        std::thread::sleep(ms(150));
        p.sees("Click File");
        p.click(FILE);
        p.has("Export", EXPORT);
        p.sees("Click Export");
        p.click(EXPORT);
        p.loses("Export");
        p.window.lock().controls.push(("Name", NAME, Some(String::new())));
        p.has("Save", SAVE);
        p.sees("Type report");
        p.writes("report");
        p.sees("Click Save");
        p.click(SAVE);
        let (end, log) = p.end();
        assert_eq!(end, Some(End::Done));
        assert_eq!(log, ["1/4 Click File", "done", "2/4 Click Export", "done", "3/4 Type report", "done", "4/4 Click Save", "done"]);
    }

    #[test]
    fn each_step_is_told_once_and_again_when_asked() {
        let p = start(&[("File", FILE), ("Save", SAVE)], vec![click("File"), click("Save")], false);
        let mut news = p.news.clone();
        let mut told = |want: Option<&str>| {
            let began = Instant::now();
            while !news.has_changed().unwrap_or(true) {
                assert!(began.elapsed() < Duration::from_secs(5), "{want:?}");
                std::thread::sleep(ms(4));
            }
            assert_eq!(news.borrow_and_update().as_deref(), want);
        };
        told(Some("Click File"));
        p.sees("Click File");
        p.notes.send(Note::Say(Order::Again)).unwrap();
        told(Some("Click File"));
        p.notes.send(Note::Say(Order::Next)).unwrap();
        told(Some("Click Save"));
        p.notes.send(Note::Say(Order::Next)).unwrap();
        told(None);
        assert_eq!(p.end().0, Some(End::Done));
    }

    #[test]
    fn whoever_is_quicker_than_the_marks_is_not_held_up() {
        let p = start(&[("File", FILE), ("Name", NAME), ("Save", SAVE)], vec![click("File"), click("Export"), typing("Name", "report"), click("Save")], false);
        p.sees("Click File");
        p.click(FILE);
        p.has("Export", EXPORT);
        // Before the second mark is there.
        std::thread::sleep(ms(30));
        p.click(EXPORT);
        p.sees("Type report");
        // Saves under another name, without a pause.
        std::thread::sleep(ms(400));
        p.click(SAVE);
        let (end, log) = p.end();
        assert_eq!(end, Some(End::Done));
        assert!(!log.iter().any(|l| l.ends_with("Click Export") || l.ends_with("Click Save")), "{log:?}");
    }

    #[test]
    fn a_shortcut_does_as_well_as_the_menu() {
        let p = start(&[("File", FILE)], vec![click("File"), click("Save")], false);
        p.sees("Click File");
        std::thread::sleep(ms(400));
        p.notes.send(Note::Did(Did::Key)).unwrap();
        p.has("Save", SAVE);
        p.sees("Click Save");
        p.click(SAVE);
        assert_eq!(p.end().0, Some(End::Done));
    }

    #[test]
    fn a_menu_that_closes_is_opened_again() {
        let p = start(&[("File", FILE)], vec![click("File"), click("Export")], false);
        p.sees("Click File");
        p.click(FILE);
        p.has("Export", EXPORT);
        p.sees("Click Export");
        p.loses("Export");
        p.sees("Click File");
        p.click(FILE);
        p.has("Export", EXPORT);
        p.sees("Click Export");
        p.click(EXPORT);
        assert_eq!(p.end().0, Some(End::Done));
    }

    #[test]
    fn something_that_is_not_there_ends_the_guide_unless_it_can_be_scrolled_to() {
        let began = Instant::now();
        let p = start(&[("File", FILE)], vec![click("Nowhere"), click("File")], false);
        let (end, log) = p.end();
        assert_eq!((end, log.len()), (Some(End::Stuck), 0));
        assert!(began.elapsed() < ms(3500), "{:?}", began.elapsed());
        let p = start(&[], vec![click("Save")], false);
        p.window.lock().below.push(("Save", SAVE));
        p.sees("Click Save");
        p.click(SAVE);
        assert_eq!(p.end().0, Some(End::Done));
    }

    #[test]
    fn steps_may_come_while_the_first_is_shown_and_words_move_it() {
        let p = start(&[("File", FILE), ("Save", SAVE)], vec![click("File")], true);
        p.sees("Click File");
        let add = |step| { p.plan.lock().steps.push(step); p.notes.send(Note::Plan).unwrap(); };
        add(Step { act: Act::Press, say: "Press Ctrl+S".into(), keys: Some("ctrl+s".into()), names: vec![], ..click("") });
        p.notes.send(Note::Say(Order::Next)).unwrap();
        p.sees("Press Ctrl+S");
        assert_eq!(p.window.lock().shortcut.as_deref(), Some("ctrl+s"));
        p.notes.send(Note::Say(Order::Back)).unwrap();
        p.sees("Click File");
        p.click(FILE);
        p.sees("Press Ctrl+S");
        p.notes.send(Note::Did(Did::Shortcut)).unwrap();
        p.until("no mark while the model writes", |w| w.marks.is_empty());
        add(click("Save"));
        p.plan.lock().open = false;
        p.sees("Click Save");
        p.click(SAVE);
        assert_eq!(p.end().0, Some(End::Done));
    }

    #[test]
    fn a_guide_leaves_when_it_is_stopped_or_nobody_is_there() {
        let p = start(&[("File", FILE)], vec![click("File")], false);
        p.sees("Click File");
        p.notes.send(Note::Stop).unwrap();
        assert_eq!(p.end().0, None);
        let p = start(&[("File", FILE)], vec![click("File")], false);
        p.sees("Click File");
        // Asked for by voice, long after they last touched the mouse.
        p.window.lock().idle = Duration::from_secs(9000);
        std::thread::sleep(ms(250));
        assert_eq!(p.plan.lock().end, None);
        p.plan.lock().heard = Some(Instant::now());
        std::thread::sleep(ms(300));
        assert_eq!(p.plan.lock().end, None, "they are still talking");
        assert_eq!(p.end().0, Some(End::Idle));
    }

    #[test]
    fn a_control_that_moves_or_is_replaced_keeps_its_mark() {
        let p = start(&[("File", FILE)], vec![click("File")], false);
        p.sees("Click File");
        p.loses("File");
        std::thread::sleep(ms(300));
        let moved = (400, 400, 460, 424);
        p.has("File", moved);
        std::thread::sleep(ms(300));
        p.click(FILE);
        p.click(moved);
        let (end, log) = p.end();
        assert_eq!((end, log), (Some(End::Done), vec!["1 Click File".to_owned(), "done".to_owned()]));
    }
}
