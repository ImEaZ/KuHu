//! Walks the person through something they do themselves. It marks where to click or type, notices
//! when that is done, and goes on to the next step without asking the model again.
mod eye;
mod walk;

use crate::executor::ShotTransform;
use crate::marks::bounds;
use anyhow::{Result, bail, ensure};
use kuhu_cursor::CursorAnimator;
use kuhu_cursor::annotate::{AnnotationItem, Bounds, corner, window_for};
use kuhu_uia::{Held, UiNode, UiSnapshot, UiaEngine};
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::sync::{Arc, mpsc};
use std::time::Instant;
use tokio::sync::watch;
use walk::{Desk, Note, Order, Walk};

/// What the person does in a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Click,
    DoubleClick,
    RightClick,
    Type,
    Press,
    Drag,
    /// Changes a control, such as a slider or a list.
    Set,
    /// Only reads what is said.
    Look,
}

#[derive(Clone)]
struct Step {
    act: Act,
    /// What to tell them.
    say: String,
    /// What the control may be called, as in `File` and `ไฟล์`.
    names: Vec<String>,
    role: Option<String>,
    /// What to type or choose.
    text: Option<String>,
    keys: Option<String>,
    /// Typing ends with Enter.
    enter: bool,
    /// Where it is, if that is known already.
    target: Option<Target>,
}

impl Step {
    fn has_target(&self) -> bool {
        !self.names.is_empty() || self.target.is_some()
    }
}

/// What a step is about: a control, or only a place in a window.
#[derive(Clone)]
struct Target {
    window: isize,
    /// Its place when it was found, and the window's corner at that time.
    at: Bounds,
    corner: (i32, i32),
    node: Option<UiNode>,
    held: Option<Held>,
    /// Whether it is called just what the step says.
    exact: bool,
}

/// How a guide ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum End {
    Done,
    /// What the step is about can't be found.
    Stuck,
    /// The person has been away for minutes.
    Idle,
}

#[derive(Default)]
struct Plan {
    steps: Vec<Step>,
    /// How many steps the model has announced.
    total: Option<usize>,
    /// More steps may come.
    open: bool,
    /// The step the person is at.
    at: usize,
    /// Steps they did in earlier plans for the same request.
    before: usize,
    /// When they last said something. Someone who only speaks is there too.
    heard: Option<Instant>,
    end: Option<End>,
}

/// A guide on the screen. It leaves when this is dropped.
struct Walking {
    notes: mpsc::Sender<Note>,
    plan: Arc<Mutex<Plan>>,
}

impl Drop for Walking {
    fn drop(&mut self) {
        let _ = self.notes.send(Note::Stop);
    }
}

#[derive(Default)]
struct State {
    walking: Option<Walking>,
    before: usize,
}

impl Plan {
    /// How many steps the person has done, with those of earlier plans.
    fn done(&self) -> usize {
        self.before + if self.end == Some(End::Done) { self.steps.len() } else { self.at }
    }

    /// Such as `2/5`, or only `2` while nobody knows how many there will be.
    fn badge(&self, index: usize) -> String {
        let number = self.before + index + 1;
        let total = self.total.or((!self.open && self.steps.len() > 1).then_some(self.steps.len()));
        match total.map(|t| self.before + t.max(self.steps.len())) {
            Some(total) if total > 1 => format!("{number}/{total}"),
            _ => number.to_string(),
        }
    }
}

/// A guide that is over.
pub(crate) struct Ended {
    pub how: End,
    /// How many steps of the last plan were done.
    pub steps: usize,
    /// What the model has to know about it.
    pub report: String,
}

/// What a sentence means for the guide on the screen.
#[derive(Debug, PartialEq)]
pub(crate) enum Heard {
    /// It has been done, or needs nothing.
    Settled,
    /// The model has to answer.
    Question,
}

pub(crate) struct Guide {
    state: Mutex<State>,
    news: watch::Sender<Option<String>>,
}

impl Default for Guide {
    fn default() -> Self {
        Self { state: Mutex::default(), news: watch::channel(None).0 }
    }
}

impl Guide {
    /// Adds steps. The first one appears at once, while the model may still be writing the others.
    pub async fn add(&self, args: &Value, snap: Option<&UiSnapshot>, shot: Option<ShotTransform>, uia: &UiaEngine, cursor: Option<&CursorAnimator>) -> Result<String> {
        if !cfg!(windows) {
            bail!("guide only works on Windows. Point things out with annotate_screen and say what to do.");
        }
        if args["stop"] == true {
            self.stop();
            return Ok("The guide is off the screen.".into());
        }
        let given = match args["steps"].as_array() {
            Some(list) => list.clone(),
            None => vec![args.clone()],
        };
        let mut steps = Vec::new();
        for one in &given {
            steps.push(read_step(one, snap, shot, uia).await?);
        }
        let total = given.iter().chain([args]).find_map(|s| s["of"].as_u64()).map(|n| n as usize);
        let mut state = self.state.lock();
        if let Some(walking) = state.walking.as_ref().filter(|w| w.plan.lock().open) {
            let mut plan = walking.plan.lock();
            plan.total = total.or(plan.total);
            plan.steps.extend(steps);
            let _ = walking.notes.send(Note::Plan);
            return Ok(added(&plan));
        }
        // Steps from a later turn replace the rest of the way.
        if let Some(old) = state.walking.take() { state.before = old.plan.lock().done(); }
        let plan = Plan { steps, total, open: true, before: state.before, ..Plan::default() };
        let report = added(&plan);
        let plan = Arc::new(Mutex::new(plan));
        let (notes, rx) = mpsc::channel();
        let window = snap.map_or(0, |s| s.window.hwnd);
        #[cfg(all(test, windows))]
        let window = walk::live_tests::window().unwrap_or(window);
        let desk = Desk::new(uia.clone(), cursor.cloned(), notes.clone(), window)?;
        let walk = Walk::new(desk, plan.clone(), rx, self.news.clone());
        std::thread::Builder::new().name("kuhu-guide".into()).spawn(move || walk.run())?;
        state.walking = Some(Walking { notes, plan });
        Ok(report)
    }

    /// There are no more steps to come.
    pub fn close(&self) {
        if let Some(walking) = &self.state.lock().walking && std::mem::take(&mut walking.plan.lock().open) {
            let _ = walking.notes.send(Note::Plan);
        }
    }

    /// Whether the person is being guided, or the end of that hasn't been dealt with.
    pub fn is_on(&self) -> bool {
        self.state.lock().walking.is_some()
    }

    /// Takes everything off the screen and forgets the steps.
    pub fn stop(&self) {
        *self.state.lock() = State::default();
        let _ = self.news.send(None);
    }

    /// Changes whenever the person gets to another step, or the guide ends. It holds what to tell them.
    pub fn news(&self) -> watch::Receiver<Option<String>> {
        self.news.subscribe()
    }

    /// Something else to tell the person, such as the answer to a question.
    pub fn tell(&self, words: &str) {
        self.news.send_replace(Some(words.to_owned()));
    }

    /// How it ended, with a report for the model. Only once for each guide.
    pub fn take_end(&self) -> Option<Ended> {
        let mut state = self.state.lock();
        let ended = state.walking.take_if(|w| w.plan.lock().end.is_some())?;
        let plan = ended.plan.lock();
        let end = plan.end?;
        state.before = plan.done();
        let done = |n: usize| (n > 0).then(|| plan.steps[..n].iter().map(|s| format!("\"{}\"", s.say)).collect::<Vec<_>>().join(", "));
        let at = plan.steps.get(plan.at);
        let report = match end {
            End::Done => format!("The user followed the guide to its end: {}.", done(plan.steps.len()).unwrap_or_default()),
            End::Stuck => format!(
                "The user did {}. The next step {} can't go on, because {} isn't on the screen. Look at the screen and continue with new guide steps from there, or say what is in the way.",
                done(plan.at).unwrap_or_else(|| "no step yet".into()), at.map(|s| format!("\"{}\"", s.say)).unwrap_or_default(),
                at.map(|s| if s.names.is_empty() { "its place".into() } else { format!("\"{}\"", s.names.join("\" or \"")) }).unwrap_or_default(),
            ),
            End::Idle => format!("The user has been away since step {}.", plan.badge(plan.at)),
        };
        Some(Ended { how: end, steps: if end == End::Done { plan.steps.len() } else { plan.at }, report })
    }

    /// The step the person is at, for the notch.
    pub fn at(&self) -> Option<(String, String)> {
        let state = self.state.lock();
        let plan = state.walking.as_ref()?.plan.lock();
        let step = plan.steps.get(plan.at).filter(|_| plan.end.is_none())?;
        Some((plan.badge(plan.at), step.say.clone()))
    }

    /// Deals with short words such as "next", and says whether the model has to answer.
    pub fn heard(&self, text: &str) -> Heard {
        let state = self.state.lock();
        let Some(walking) = &state.walking else { return Heard::Question };
        walking.plan.lock().heard = Some(Instant::now());
        if let Some(order) = order(text) {
            let _ = walking.notes.send(Note::Say(order));
            return Heard::Settled;
        }
        let plan = walking.plan.lock();
        let reads_aloud = plan.steps.get(plan.at).is_some_and(|s| is_read_aloud(text, s));
        if reads_aloud || crate::agenda::is_standalone_acknowledgment(text) || is_filler(text) { Heard::Settled } else { Heard::Question }
    }

    /// Tells the model about the guide on the screen.
    pub fn note(&self) -> Option<String> {
        let state = self.state.lock();
        let plan = state.walking.as_ref()?.plan.lock();
        let at = plan.steps.get(plan.at)?;
        let list = |steps: &[Step]| steps.iter().map(|s| format!("\"{}\"", s.say)).collect::<Vec<_>>().join(", ");
        let mut text = format!("[GUIDE ON SCREEN] The user is at step {} of your guide: \"{}\".", plan.badge(plan.at), at.say);
        if plan.at > 0 { text += &format!(" Done: {}.", list(&plan.steps[..plan.at])); }
        if plan.steps.len() > plan.at + 1 { text += &format!(" Still to come: {}.", list(&plan.steps[plan.at + 1..])); }
        text += " It stays there while you answer. Answer a question with {\"done\":\"...\"} alone. If the rest of the way has to change, send new guide steps from here on, which replace it. If they want you to do it for them, send {\"tool\":\"guide\",\"args\":{\"stop\":true}} and do it.\n";
        Some(text)
    }
}

fn added(plan: &Plan) -> String {
    format!("Step {} is part of the guide on the screen. The user does it, not you.", plan.badge(plan.steps.len() - 1))
}

/// Whether someone only reads what a mark says, or the name it points at.
fn is_read_aloud(text: &str, step: &Step) -> bool {
    let letters = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let said = letters(text);
    let part = said.chars().count() >= 3 && letters(&step.say).contains(&said);
    !said.is_empty() && (part || step.names.iter().any(|n| letters(n) == said))
}

fn words(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

/// Reads one step of the model's, and takes hold of the control it means if that is there.
async fn read_step(args: &Value, snap: Option<&UiSnapshot>, shot: Option<ShotTransform>, uia: &UiaEngine) -> Result<Step> {
    let word = |keys: &[&str]| keys.iter().find_map(|k| words(&args[*k]));
    let mut names: Vec<String> = match &args["name"] {
        Value::Array(all) => all.iter().filter_map(words).collect(),
        one => words(one).map(|n| n.split('|').map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()).collect()).unwrap_or_default(),
    };
    let window = snap.map_or(0, |s| s.window.hwnd);
    let node = word(&["id"]).and_then(|id| snap?.find_node(Some(&id), names.first().map(String::as_str))).filter(|n| !n.rect.is_empty()).cloned();
    let has_place = ["img_rect", "ix", "x", "rect", "bbox"].iter().any(|k| !args[*k].is_null());
    let (node, place) = match node {
        Some(node) => (Some(node), None),
        // A name is looked for when its step comes, because it may not be there yet.
        None if names.is_empty() && has_place => {
            let mut boxed = args.clone();
            boxed["type"] = json!("box");
            let mut asked = crate::marks::parse(&boxed, snap, shot)?;
            crate::marks::snap_to_controls(&mut asked, snap, uia, window).await;
            let asked = asked.remove(0);
            (asked.node, Some(asked.item.bounds()))
        }
        None => (None, None),
    };
    let role = word(&["role"]).or_else(|| node.as_ref().map(|n| n.role.clone()));
    let (text, keys) = (word(&["text", "value"]), word(&["keys", "key"]));
    let has_target = node.is_some() || place.is_some() || !names.is_empty();
    let act = match word(&["do", "action"]).unwrap_or_default().to_lowercase().replace([' ', '-'], "_").as_str() {
        "click" | "tap" | "open" | "choose" => Act::Click,
        "double_click" | "doubleclick" => Act::DoubleClick,
        "right_click" | "rightclick" => Act::RightClick,
        "type" | "write" | "enter" => Act::Type,
        "press" | "keys" | "hotkey" => Act::Press,
        "drag" => Act::Drag,
        "set" | "select" | "toggle" => Act::Set,
        "look" | "read" | "see" => Act::Look,
        _ if text.is_some() => Act::Type,
        _ if keys.is_some() => Act::Press,
        _ if !has_target => Act::Look,
        _ if role.as_deref() == Some("edit") => Act::Type,
        _ => Act::Click,
    };
    let say = word(&["say", "label"]).or_else(|| names.first().cloned()).or_else(|| keys.clone()).or_else(|| text.clone());
    let Some(say) = say else { bail!("A guide step needs `say`: a few words for the user, such as \"Click Export\"") };
    if act == Act::Press {
        ensure!(keys.as_deref().is_some_and(kuhu_cursor::hands::knows), "This guide step needs `keys` such as \"ctrl+s\"");
    } else if act != Act::Look {
        ensure!(has_target, "This guide step needs the `name` that the control has on the screen, or its `id`");
    }
    let target = match (node, place) {
        (Some(node), _) => match uia.hold(&node).await {
            Ok(held) => {
                if names.is_empty() && !node.name.is_empty() { names.push(node.name.clone()); }
                Some(Target::control(window, node, Some(held), true))
            }
            Err(_) => None,
        },
        (None, Some(at)) => {
            let window = window_for((at.0 + at.2) / 2, (at.1 + at.3) / 2, 0);
            Some(Target { window, at, corner: corner(window).unwrap_or_default(), node: None, held: None, exact: true })
        }
        _ => None,
    };
    ensure!(!has_target || target.is_some() || !names.is_empty(), "That control is gone. Give its `name`");
    Ok(Step { act, say, names, role, text, keys, enter: args["enter"] == true || args["press_enter"] == true, target })
}

impl Target {
    fn control(window: isize, node: UiNode, held: Option<Held>, exact: bool) -> Self {
        Self { window, at: bounds(node.rect), corner: corner(window).unwrap_or_default(), node: Some(node), held, exact }
    }

    /// What to draw around it.
    fn mark(&self, say: &str) -> AnnotationItem {
        let (l, t, r, b) = self.at;
        AnnotationItem::Box { x: l, y: t, width: r - l, height: b - t, color: None, label: Some(say.to_owned()) }
    }
}

fn plain(text: &str) -> String {
    let text = text.trim().trim_end_matches(['.', '!', '?', ',']).to_lowercase();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Short words that steer the guide itself.
fn order(text: &str) -> Option<Order> {
    match kuhu_core::thai::guiding(text) {
        Some("next") => return Some(Order::Next),
        Some("back") => return Some(Order::Back),
        Some("again") => return Some(Order::Again),
        _ => {}
    }
    let text = plain(text);
    let lead = |t: &str, word: &str| t.strip_prefix(word).filter(|r| r.starts_with([' ', ','])).map(|r| r.trim_start_matches([' ', ',']).to_owned());
    let text = ["ok", "okay", "alright", "yes", "um", "uh", "and"].iter().fold(text, |t, word| lead(&t, word).unwrap_or(t));
    Some(match text.as_str() {
        "next" | "next step" | "next one" | "skip" | "skip it" | "skip this" | "skip that" | "skip this step" | "done" | "i'm done" | "i did it"
        | "did it" | "i did that" | "finished" | "i already did" | "already done" | "move on" | "what's next" | "what next" | "now what" => Order::Next,
        "back" | "go back" | "previous" | "previous step" | "last step" | "go back a step" | "one step back" => Order::Back,
        "again" | "show me again" | "show it again" | "where" | "where is it" | "where's that" | "which one" | "i don't see it" | "i can't see it" | "i can't find it" => Order::Again,
        _ => return None,
    })
}

/// Sounds and agreement that ask for nothing.
fn is_filler(text: &str) -> bool {
    let text = plain(text);
    kuhu_core::thai::is_agreement(&text)
        || matches!(text.as_str(), "" | "ok" | "okay" | "yes" | "yeah" | "yep" | "alright" | "right" | "um" | "uh" | "hmm" | "i see" | "got it" | "sure" | "let me see" | "one second" | "wait" | "hold on")
}

/// Whether the person wants to be shown how to do something, and not to have it done for them.
pub(crate) fn is_wanted(goal: &str) -> bool {
    if kuhu_core::thai::is_teaching(goal) {
        return true;
    }
    let goal = plain(goal);
    ["teach me", "show me how", "walk me through", "guide me", "how do i ", "how can i ", "how to ", "how would i ", "where do i click", "where do i go to",
        "what do i click", "what do i press", "step by step", "help me learn", "take me through", "which button do i"]
        .iter().any(|w| goal.contains(w))
}

/// What KuHu says when the person has left in the middle of a guide.
pub(crate) fn left_alone(goal: &str) -> String {
    if kuhu_core::thai::has_thai(goal) { "พักไว้ตรงนี้ก่อน บอกได้เลยเมื่ออยากทำต่อ" } else { "I've paused here. Tell me when you want to go on." }.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_words_steer_the_guide_and_questions_go_to_the_model() {
        for text in ["Next.", "okay, next", "ต่อไป", "ข้ามเลยครับ", "เสร็จแล้ว", "กดแล้วค่ะ", "Done!"] {
            assert_eq!(order(text), Some(Order::Next), "{text}");
        }
        for text in ["go back", "ย้อนกลับ", "ขั้นก่อนหน้า"] {
            assert_eq!(order(text), Some(Order::Back), "{text}");
        }
        for text in ["Where is it?", "อยู่ตรงไหนนะ", "อีกทีครับ", "ไม่เห็นเลย"] {
            assert_eq!(order(text), Some(Order::Again), "{text}");
        }
        for text in ["ปุ่มนี้ทำอะไร", "What does this button do?", "อยากได้เป็น PNG แทน", "ต่อไปต้องทำอะไรถ้าไม่มีเมนูนี้", "next to the logo"] {
            assert_eq!(order(text), None, "{text}");
            assert!(!is_filler(text), "{text}");
        }
        for text in ["โอเคครับ", "อืม", "อ๋อ เข้าใจแล้ว", "okay", "Hmm..."] {
            assert!(is_filler(text), "{text}");
        }
    }

    #[test]
    fn reading_a_mark_aloud_is_no_question() {
        let step = Step { act: Act::Click, say: "กด File มุมซ้ายบน".into(), names: vec!["File".into()], role: None, text: None, keys: None, enter: false, target: None };
        for text in ["กด File", "file", "File.", "มุมซ้ายบน"] {
            assert!(is_read_aloud(text, &step), "{text}");
        }
        for text in ["File คืออะไร", "ไม่มี File", "", "กด Edit"] {
            assert!(!is_read_aloud(text, &step), "{text}");
        }
    }

    #[test]
    fn being_shown_how_is_told_apart_from_having_it_done() {
        for goal in ["สอนวิธีส่งออกเป็น PDF หน่อย", "พาทำทีละขั้นหน่อยครับ", "เปลี่ยนภาษาของ Windows ทำยังไง", "ต้องกดตรงไหนถึงจะตัดวิดีโอได้", "Show me how to export this", "How do I add a layer?"] {
            assert!(is_wanted(goal), "{goal}");
        }
        for goal in ["ส่งออกเป็น PDF ให้หน่อย", "เปิด YouTube", "Export this as PDF", "วาดรูปบ้าน"] {
            assert!(!is_wanted(goal), "{goal}");
        }
    }

    #[test]
    fn steps_are_counted_across_new_plans() {
        let step = Step { act: Act::Look, say: "x".into(), names: vec![], role: None, text: None, keys: None, enter: false, target: None };
        let mut plan = Plan { steps: vec![step.clone()], open: true, ..Plan::default() };
        assert_eq!(plan.badge(0), "1", "nobody knows yet how many there are");
        plan.total = Some(4);
        assert_eq!(plan.badge(0), "1/4");
        plan = Plan { steps: vec![step.clone(); 3], before: 2, ..Plan::default() };
        assert_eq!(plan.badge(1), "4/5");
        plan = Plan { steps: vec![step], before: 2, ..Plan::default() };
        assert_eq!(plan.badge(0), "3", "one step at a time has no end in sight");
    }
}
