//! The thread that shows marks. Each has a small click-through window of its own, redrawn in step
//! with the display while something moves.
use super::follow::{self, Bounds, Pin, Seen, Task, origin};
use super::look::{self, Area, Ask, Look, Seat};
use super::mark::{Mark, Picture, Style, join};
use super::{AnnotationItem, Rgb, TITLE, ease, toward};
use crate::placement;
use crate::panel::{Panel, escape_down, next_frame, pump_messages};
use anyhow::Result;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

pub enum Cmd {
    Show { marks: Vec<New>, stay: Option<Duration>, append: bool },
    Look(u64, Look),
    Seat(u64, Seat),
    Seen(u64, Seen),
    Finish(u64),
    Call(u64),
    Remove(u64),
    Clear,
}

pub enum Drawing {
    Mark(Mark),
    /// Many marks at once, all there from the start.
    Still(Picture),
}

pub struct New {
    pub id: u64,
    pub drawing: Drawing,
    /// What it was made from, to draw it again where the target went.
    pub items: Vec<AnnotationItem>,
    pub badge: Option<String>,
    pub letters: f32,
    pub unit: f32,
    pub middle: bool,
    /// The control it stays on, and where that was when this was drawn.
    pub pin: Option<(Pin, Bounds)>,
}

const CLASS: &str = "KuHuScreenAnnotateClass";

/// How often Esc cleared marks.
pub static DISMISSED: AtomicU64 = AtomicU64::new(0);

/// Each window is a process on Linux, so all marks share one there.
const SHARED: bool = cfg!(target_os = "linux");
/// How long a target must rest before its mark returns.
const REST: Duration = Duration::from_millis(110);
/// A target that moves less than this keeps its mark, such as a button that grows under the mouse.
const SLACK: i32 = 3;

struct Held {
    window: isize,
    /// The window's corner when the mark was drawn.
    origin: (i32, i32),
    /// The control inside the window.
    rect: Bounds,
    /// Where it went, and when.
    next: Option<(Bounds, Instant)>,
    away: bool,
    covered: bool,
    lost: bool,
}

struct Live {
    id: u64,
    /// `None` for many still ones, which are only a picture.
    mark: Option<Mark>,
    items: Vec<AnnotationItem>,
    badge: Option<String>,
    letters: f32,
    unit: f32,
    middle: bool,
    /// When the pen gets to it. Until then it has no window.
    begins: Instant,
    panel: Option<Panel>,
    visible: bool,
    picture: Option<Picture>,
    /// The moment the picture shows.
    drawn: Option<Instant>,
    /// How far the window went since the mark was drawn, and when it last moved.
    shift: (i32, i32),
    moved: Option<Instant>,
    /// Opacity while the target is in view, of the words, and of what is on the screen now.
    veil: f32,
    words: f32,
    alpha: f32,
    expires: Option<Instant>,
    leaves: Option<(Instant, f32)>,
    pin: Option<Held>,
}

struct Job {
    asks: Vec<(Ask, Option<Rgb>)>,
    taken: Vec<Area>,
}

struct Stage {
    lives: Vec<Live>,
    spare: Vec<Panel>,
    follower: Sender<Task>,
    looker: Sender<Job>,
}

impl Live {
    fn end(&self) -> Option<Instant> {
        self.mark.as_ref().map(Mark::end)
    }

    /// The outline and the words on the screen.
    fn areas(&self) -> Vec<Area> {
        let (dx, dy) = (self.shift.0 as f32, self.shift.1 as f32);
        let mark = self.mark.as_ref();
        mark.map(Mark::bounds).into_iter().chain(mark.and_then(Mark::words)).map(|a| (a.0 + dx, a.1 + dy, a.2 + dx, a.3 + dy)).collect()
    }

    fn leave(&mut self, now: Instant, ms: f32) {
        // Only an earlier end replaces one already set.
        if self.leaves.is_none_or(|(at, took)| at + Duration::from_secs_f32(took / 1000.) > now + Duration::from_secs_f32(ms / 1000.)) {
            self.leaves = Some((now, ms));
        }
    }

    fn see(&mut self, seen: Seen, now: Instant) {
        let Some(held) = &mut self.pin else { return };
        match seen {
            Seen::At(r) => {
                let from = held.next.map_or(held.rect, |n| n.0);
                let off = |a: Bounds, b: Bounds| (a.0 - b.0).abs().max((a.1 - b.1).abs()).max((a.2 - b.2).abs()).max((a.3 - b.3).abs());
                if held.lost || off(r, from) > SLACK || held.next.is_some() && r != from {
                    held.next = Some((r, now));
                }
                held.lost = false;
            }
            Seen::Hidden => (held.lost, held.next) = (true, None),
            Seen::Covered(covered) => held.covered = covered,
            Seen::Gone => self.leave(now, 160.),
        }
    }

    /// Draws the mark where its target is now. Its words were read before, so they are there at once.
    fn redraw(&mut self, now: Instant) -> bool {
        let Some((held, (r, _), at)) = self.pin.as_mut().and_then(|h| { let next = h.next?; let at = origin(h.window)?; Some((h, next, at)) }) else { return false };
        let on = |b: Bounds, o: (i32, i32)| (b.0 + o.0, b.1 + o.1, b.2 + o.0, b.3 + o.1);
        let items: Vec<_> = self.items.iter().map(|i| i.moved(on(held.rect, held.origin), on(r, at))).collect();
        let style = Style { unit: self.unit, letters: self.letters, badge: self.badge.as_deref(), hurry: true, read: true, middle: self.middle };
        let Some(mut mark) = Mark::new(&items, now, &style) else { return false };
        if let Some(old) = &self.mark { mark.set_look(old.look()); }
        (held.rect, held.origin, held.next) = (r, at, None);
        (self.items, self.mark, self.shift, self.drawn, self.veil) = (items, Some(mark), (0, 0), None, 1.);
        true
    }

    /// Moves on to this moment. Returns whether there is more to come right away.
    fn step(&mut self, now: Instant, dt: f32, mouse: Option<(i32, i32)>) -> bool {
        if now < self.begins {
            return true;
        }
        if let Some(held) = &mut self.pin {
            match origin(held.window) {
                Some(at) => {
                    held.away = false;
                    let shift = (at.0 - held.origin.0, at.1 - held.origin.1);
                    if shift != self.shift {
                        (self.shift, self.moved) = (shift, Some(now));
                    }
                }
                None => held.away = true,
            }
        }
        let hidden = self.pin.as_ref().is_some_and(|h| h.away || h.covered || h.lost || h.next.is_some());
        let goal = if hidden { 0. } else { 1. };
        self.veil = toward(self.veil, goal, dt / 0.07);
        let (dx, dy) = self.shift;
        let over = self.mark.as_ref().and_then(Mark::words).zip(mouse).is_some_and(|(w, (x, y))| {
            let (x, y) = ((x - dx) as f32, (y - dy) as f32);
            x > w.0 - 4. && x < w.2 + 4. && y > w.1 - 4. && y < w.3 + 4.
        });
        let clear = if over { 0.1 } else { 1. };
        let words = toward(self.words, clear, dt / 0.11);
        let changed = words != self.words;
        self.words = words;
        if let Some(mark) = &mut self.mark {
            let done = self.drawn.is_some_and(|d| d >= mark.end());
            // Out of sight, only the last moment before it shows again matters.
            if !done && (self.veil > 0. || self.drawn.is_none()) || changed {
                self.picture = mark.picture(now, words);
                self.drawn = Some(now);
                self.alpha = -1.;
            }
        }
        if self.expires.is_some_and(|e| now >= e) {
            self.leave(now, 170.);
        }
        let leaving = self.leaves.map_or(1., |(from, ms)| {
            1. - ease(now.saturating_duration_since(from).as_secs_f32() * 1000. / ms)
        });
        let alpha = self.veil * leaving;
        self.show(alpha);
        self.leaves.is_some_and(|l| now >= l.0) || self.veil != goal || self.words != clear
            || self.end().is_some_and(|end| now < end || self.drawn.is_some_and(|d| d < end) && self.veil > 0.)
            || self.moved.is_some_and(|m| now - m < Duration::from_millis(300))
            || self.pin.as_ref().is_some_and(|h| h.next.is_some())
    }

    fn show(&mut self, alpha: f32) {
        let (Some(panel), Some(picture)) = (&self.panel, &self.picture) else {
            self.alpha = alpha;
            return;
        };
        let at = (picture.x + self.shift.0, picture.y + self.shift.1);
        if alpha != self.alpha {
            panel.present(at.0, at.1, &picture.pixmap, alpha);
        } else if self.moved.is_some() {
            panel.move_to(at.0, at.1, &picture.pixmap, alpha);
        }
        self.alpha = alpha;
        if (alpha > 0.) != self.visible {
            self.visible = alpha > 0.;
            if self.visible { panel.raise(); }
            panel.set_visible(self.visible);
        }
    }

    fn gone(&self, now: Instant) -> bool {
        self.leaves.is_some_and(|(from, ms)| now.saturating_duration_since(from).as_secs_f32() * 1000. >= ms)
    }
}

impl Stage {
    fn handle(&mut self, cmd: Cmd, now: Instant) {
        match cmd {
            Cmd::Show { marks, stay, append } => {
                if !append {
                    for live in &mut self.lives { live.leave(now, 120.); }
                }
                let mut ids = Vec::new();
                for new in marks {
                    ids.push(new.id);
                    let pin = new.pin.map(|(pin, at)| {
                        let held = Held {
                            window: pin.window, origin: origin(pin.window).unwrap_or_default(), rect: at, next: None,
                            away: false, covered: false, lost: false,
                        };
                        let _ = self.follower.send(Task::Follow { id: new.id, pin, at });
                        Held { rect: (at.0 - held.origin.0, at.1 - held.origin.1, at.2 - held.origin.0, at.3 - held.origin.1), ..held }
                    });
                    let (mark, picture) = match new.drawing { Drawing::Mark(m) => (Some(m), None), Drawing::Still(p) => (None, Some(p)) };
                    let mut live = Live {
                        id: new.id, items: new.items, badge: new.badge, letters: new.letters, unit: new.unit, middle: new.middle,
                        begins: mark.as_ref().map_or(now, Mark::begins), panel: None, visible: false, picture, drawn: None, shift: (0, 0), moved: None,
                        // A pen starts drawing at once, while a picture fades in.
                        veil: if mark.is_some() { 1. } else { 0. }, mark, words: 1., alpha: -1., expires: None, leaves: None, pin,
                    };
                    live.expires = stay.map(|s| live.end().unwrap_or(now) + s);
                    self.lives.push(live);
                }
                self.look(&ids);
            }
            Cmd::Look(id, look) => {
                if let Some(Live { mark: Some(mark), drawn, .. }) = self.lives.iter_mut().find(|l| l.id == id) {
                    mark.set_look(look);
                    *drawn = None;
                }
            }
            Cmd::Seat(id, seat) => {
                if let Some(live) = self.lives.iter_mut().find(|l| l.id == id) && let Some(mark) = &mut live.mark {
                    let before = mark.end();
                    mark.sit(seat, now);
                    // The words take a while to appear, and stay as long as planned.
                    if let Some(expires) = &mut live.expires { *expires += mark.end().saturating_duration_since(before); }
                    live.drawn = None;
                }
            }
            Cmd::Seen(id, seen) => {
                if let Some(live) = self.lives.iter_mut().find(|l| l.id == id) { live.see(seen, now); }
            }
            Cmd::Finish(id) => {
                if let Some(live) = self.lives.iter_mut().find(|l| l.id == id) {
                    if let Some(mark) = &mut live.mark { mark.finish(now); }
                    live.drawn = None;
                    // Opening a menu may cover the target, but the tick should still be seen.
                    let _ = self.follower.send(Task::Forget(id));
                    live.pin = None;
                    live.expires = None;
                    live.leaves = Some((now + Duration::from_millis(270), 150.));
                }
            }
            Cmd::Call(id) => {
                if let Some(live) = self.lives.iter_mut().find(|l| l.id == id && l.leaves.is_none()) && let Some(mark) = &mut live.mark {
                    mark.call(now);
                    live.drawn = None;
                }
            }
            Cmd::Remove(id) => {
                if let Some(live) = self.lives.iter_mut().find(|l| l.id == id) { live.leave(now, 130.); }
            }
            Cmd::Clear => for live in &mut self.lives { live.leave(now, 160.) },
        }
    }

    /// Asks for the ink and the place of the words of these marks.
    fn look(&self, ids: &[u64]) {
        let marks = |new: bool| self.lives.iter().filter(move |l| ids.contains(&l.id) == new && l.leaves.is_none())
            .filter_map(|l| Some((l, l.mark.as_ref()?)));
        let asks: Vec<_> = marks(true).map(|(l, m)| (m.ask(l.id), m.asked())).collect();
        if asks.is_empty() {
            return;
        }
        let answer = placement::answer().map(|a| (a.0 as f32, a.1 as f32, a.2 as f32, a.3 as f32));
        let taken = marks(false).flat_map(|(l, _)| l.areas()).chain(answer).collect();
        let _ = self.looker.send(Job { asks, taken });
    }

    fn step(&mut self, now: Instant, dt: f32) -> bool {
        let mut busy = false;
        let mouse = if self.lives.is_empty() { None } else { crate::input::cursor_pos() };
        for live in &mut self.lives {
            if !SHARED && live.panel.is_none() && now >= live.begins {
                live.panel = self.spare.pop().or_else(|| Panel::new(CLASS, TITLE).ok());
            }
            busy |= live.step(now, dt, mouse);
        }
        // A target that came to rest gets its mark back.
        let rested: Vec<u64> = self.lives.iter_mut()
            .filter(|l| l.veil <= 0. && l.leaves.is_none() && l.pin.as_ref().is_some_and(|h| h.next.is_some_and(|n| now - n.1 >= REST)))
            .filter_map(|l| l.redraw(now).then_some(l.id)).collect();
        if !rested.is_empty() {
            self.look(&rested);
            busy = true;
        }
        let gone: Vec<Live> = self.lives.extract_if(.., |l| l.gone(now)).collect();
        for live in gone {
            let _ = self.follower.send(Task::Forget(live.id));
            if let Some(panel) = live.panel {
                panel.set_visible(false);
                if self.spare.len() < 4 { self.spare.push(panel); }
            }
        }
        // Answers keep away from marks.
        let there = self.lives.iter().filter(|l| l.leaves.is_none() && l.veil > 0.).flat_map(Live::areas);
        placement::set_marks(there.map(|a| (a.0 as i32, a.1 as i32, a.2.ceil() as i32, a.3.ceil() as i32)).collect());
        busy
    }
}

fn look_around(jobs: Receiver<Job>, news: Sender<Cmd>) {
    for Job { asks, taken } in jobs {
        for (ask, asked) in &asks {
            let _ = news.send(Cmd::Look(ask.id, look::ink(ask.bounds, *asked)));
        }
        let asks: Vec<Ask> = asks.into_iter().map(|a| a.0).collect();
        for (id, seat) in look::seats(&asks, taken) {
            let _ = news.send(Cmd::Seat(id, seat));
        }
    }
}

pub fn run(rx: Receiver<Cmd>, tx: Sender<Cmd>) -> Result<()> {
    let ((follower, tasks), (looker, jobs)) = (mpsc::channel(), mpsc::channel());
    let news = tx.clone();
    std::thread::Builder::new().name("kuhu-mark-follow".into()).spawn(move || follow::run(tasks, news))?;
    std::thread::Builder::new().name("kuhu-mark-look".into()).spawn(move || look_around(jobs, tx))?;
    let mut stage = Stage { lives: Vec::new(), spare: Vec::new(), follower, looker };
    // Made early, so the first marks don't wait for them.
    for _ in 0..if SHARED { 1 } else { 3 } { stage.spare.push(Panel::new(CLASS, TITLE)?); }
    let (mut busy, mut last, mut escape) = (false, Instant::now(), false);
    let mut shared = false;
    loop {
        pump_messages();
        let wait = if stage.lives.is_empty() { 100 } else { 15 };
        let first = if busy { rx.try_recv().ok() } else { rx.recv_timeout(Duration::from_millis(wait)).ok() };
        let now = Instant::now();
        for cmd in first.into_iter().chain(rx.try_iter().collect::<Vec<_>>()) {
            stage.handle(cmd, now);
        }
        let pressed = !stage.lives.is_empty() && !crate::input::is_synthetic_escape_active() && escape_down();
        if pressed && !escape {
            DISMISSED.fetch_add(1, Ordering::Relaxed);
            for live in &mut stage.lives { live.leave(now, 110.); }
        }
        escape = pressed;
        let dt = if busy { (now - last).as_secs_f32().min(0.05) } else { 0.008 };
        last = now;
        busy = stage.step(now, dt);
        #[cfg(test)]
        crate::panel::frames::note(now, busy);
        if SHARED && let Some(panel) = stage.spare.first() {
            let pictures = stage.lives.iter().filter(|l| l.alpha > 0.).filter_map(|l| Some((l.picture.as_ref()?, l.alpha)));
            let joined = join(&pictures.collect::<Vec<_>>());
            if let Some(p) = &joined && (busy || !shared) { panel.present(p.x, p.y, &p.pixmap, 1.); }
            if joined.is_some() != shared {
                shared = joined.is_some();
                panel.set_visible(shared);
            }
        }
        if busy {
            next_frame();
        }
    }
}
