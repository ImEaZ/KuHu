//! Notices when the person has done a step, from what they do and how the control changes.
use super::{Act, Step, plain};
use kuhu_cursor::annotate::Bounds;
use kuhu_cursor::hands::{Button, Did};
use kuhu_uia::{UiAction, UiNode};
use std::time::{Duration, Instant};

/// A field has what it should have, and nobody is typing any more.
const SETTLED: Duration = Duration::from_millis(350);
/// Two clicks further apart than this are no double click.
const DOUBLE: Duration = Duration::from_millis(650);

pub(super) struct Eye<'a> {
    step: &'a Step,
    began: Instant,
    /// Where the control is now. A place from a picture isn't exact, so more counts as inside.
    at: Option<Bounds>,
    slack: i32,
    first: Option<UiNode>,
    now: Option<UiNode>,
    press: Option<(i32, i32)>,
    clicked: Option<Instant>,
    /// When the person last changed something.
    changed: Option<Instant>,
    was_focused: bool,
}

pub(super) fn within(b: Bounds, slack: i32, (x, y): (i32, i32)) -> bool {
    x >= b.0 - slack && x < b.2 + slack && y >= b.1 - slack && y < b.3 + slack
}

fn apart(a: (i32, i32), b: (i32, i32)) -> f32 {
    ((a.0 - b.0) as f32).hypot((a.1 - b.1) as f32)
}

/// What a control is set to, without what the app itself changes.
fn state(node: &UiNode) -> Vec<&str> {
    node.state.as_deref().unwrap_or_default().split(',').map(str::trim).filter(|s| !matches!(*s, "" | "disabled")).collect()
}

/// Whether a control says what is written in it. Passwords and some editors don't.
fn tells(node: &UiNode) -> bool {
    !node.is_protected && (node.value.is_some() || node.actions.contains(&UiAction::Value))
}

fn has(node: &UiNode, wanted: &str) -> bool {
    let (is, wanted) = (plain(node.value.as_deref().unwrap_or_default()), plain(wanted));
    let number = |s: &str| s.trim_end_matches(['%', ' ']).split(' ').next().and_then(|n| n.replace(',', "").parse::<f64>().ok());
    is == wanted || wanted.chars().count() >= 3 && is.contains(&wanted) || number(&is).is_some() && number(&is) == number(&wanted)
}

impl<'a> Eye<'a> {
    pub fn new(step: &'a Step, at: Option<Bounds>, node: Option<UiNode>, now: Instant) -> Self {
        let slack = match (&node, at) {
            (None, Some(b)) => ((b.2 - b.0).min(b.3 - b.1) / 2).clamp(14, 40),
            _ => 4,
        };
        let was_focused = node.as_ref().is_some_and(|n| n.has_focus);
        Self { step, began: now, at, slack, now: node.clone(), first: node, press: None, clicked: None, changed: None, was_focused }
    }

    /// Whether there is nothing left to do.
    pub fn is_needless(&self) -> bool {
        let Some(node) = &self.first else { return false };
        match self.step.act {
            // The cursor is in the field already.
            Act::Click => node.role == "edit" && node.has_focus,
            Act::Type => !self.step.enter && tells(node) && self.step.text.as_deref().is_some_and(|t| has(node, t)),
            Act::Set => self.step.text.as_deref().is_some_and(|t| has(node, t)),
            _ => false,
        }
    }

    /// Whether the control has what it should have, and the person is done with it.
    fn is_right(&self, quiet: impl Fn(Duration) -> bool) -> bool {
        let Some((node, text)) = self.now.as_ref().zip(self.step.text.as_deref()) else { return false };
        let exactly = plain(node.value.as_deref().unwrap_or_default()) == plain(text);
        exactly && quiet(SETTLED / 3) || quiet(SETTLED) && has(node, text)
    }

    fn is_focused(&self) -> bool {
        self.now.as_ref().is_some_and(|n| n.has_focus)
    }

    /// Returns whether that was the step.
    pub fn did(&mut self, did: Did, now: Instant) -> bool {
        let inside = |place| self.at.is_some_and(|b| within(b, self.slack, place));
        match (self.step.act, did) {
            (Act::Press, Did::Shortcut) => true,
            (Act::Click | Act::DoubleClick | Act::Drag, Did::Press(Button::Left, x, y)) | (Act::RightClick, Did::Press(Button::Right, x, y)) => {
                self.press = inside((x, y)).then_some((x, y));
                false
            }
            (Act::Click, Did::Release(Button::Left, x, y)) | (Act::RightClick, Did::Release(Button::Right, x, y)) => {
                self.press.take().is_some_and(|p| apart(p, (x, y)) < 12. || inside((x, y)))
            }
            (Act::DoubleClick, Did::Release(Button::Left, ..)) => {
                self.press.take().is_some() && self.clicked.replace(now).is_some_and(|first| now - first < DOUBLE)
            }
            (Act::Drag, Did::Release(Button::Left, x, y)) => self.press.take().is_some_and(|p| apart(p, (x, y)) >= 14.),
            (Act::Click, Did::Enter | Did::Space) | (Act::DoubleClick, Did::Enter) => self.is_focused(),
            (Act::Type, Did::Enter) => self.step.enter || self.changed.is_some(),
            (Act::Type, Did::Tab) => !self.step.enter && self.changed.is_some(),
            (Act::Type, Did::Press(Button::Left, x, y)) => self.changed.is_some() && !inside((x, y)),
            (Act::Type, Did::Key | Did::Space) => {
                if self.now.as_ref().is_none_or(|n| !tells(n)) { self.changed = Some(now); }
                false
            }
            _ => false,
        }
    }

    /// What the control is like now.
    pub fn sees(&mut self, node: UiNode, now: Instant) {
        if let Some(old) = &self.now
            && (old.value != node.value || state(old) != state(&node))
        {
            self.changed = Some(now);
        }
        self.at = Some(crate::marks::bounds(node.rect));
        self.was_focused |= node.has_focus;
        self.now = Some(node);
    }

    pub fn moved(&mut self, at: Bounds) {
        self.at = Some(at);
    }

    /// Whether the step is done although no single press or key was it.
    pub fn is_done(&self, now: Instant) -> bool {
        let quiet = |time: Duration| self.changed.is_some_and(|at| now - at >= time);
        match self.step.act {
            Act::Click => self.first.as_ref().zip(self.now.as_ref()).is_some_and(|(first, node)| {
                state(first) != state(node) || node.role == "edit" && node.has_focus && !first.has_focus
            }),
            Act::Type if self.step.enter => false,
            Act::Type => {
                let left = self.was_focused && !self.is_focused();
                let pause = match &self.step.text {
                    _ if self.now.as_ref().is_none_or(|n| !tells(n)) => 2500,
                    Some(_) => 4000,
                    None => 1800,
                };
                self.is_right(quiet) || quiet(SETTLED) && left || quiet(Duration::from_millis(pause))
            }
            Act::Set if self.step.text.is_some() => self.is_right(quiet) || quiet(Duration::from_secs(4)),
            Act::Set => quiet(Duration::from_millis(1200)),
            Act::Look => {
                let letters = self.step.say.chars().count() as u64;
                now - self.began >= Duration::from_millis((1500 + letters * 55).clamp(2500, 9000))
            }
            Act::DoubleClick | Act::RightClick | Act::Press | Act::Drag => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuhu_uia::Rect;

    const AT: Bounds = (100, 100, 200, 130);
    const IN: (i32, i32) = (150, 115);

    fn step(act: Act) -> Step {
        Step { act, say: "Do it".into(), names: vec!["It".into()], role: None, text: None, keys: None, enter: false, target: None }
    }

    fn node(role: &str, value: Option<&str>, state: Option<&str>, has_focus: bool) -> UiNode {
        UiNode {
            role: role.into(), name: "It".into(), value: value.map(Into::into), state: state.map(Into::into), has_focus, is_enabled: true,
            actions: if role == "edit" { vec![UiAction::Value] } else { vec![] },
            rect: Rect { left: AT.0, top: AT.1, right: AT.2, bottom: AT.3 }, ..UiNode::default()
        }
    }

    fn click(eye: &mut Eye, button: Button, down: (i32, i32), up: (i32, i32), now: Instant) -> bool {
        assert!(!eye.did(Did::Press(button, down.0, down.1), now), "nothing happens before the button is up");
        eye.did(Did::Release(button, up.0, up.1), now)
    }

    #[test]
    fn a_click_counts_only_on_the_control_and_with_the_right_button() {
        let (step, t) = (step(Act::Click), Instant::now());
        let mut eye = Eye::new(&step, Some(AT), Some(node("btn", None, None, false)), t);
        let out = (300, 115);
        assert!(!click(&mut eye, Button::Left, out, out, t));
        assert!(!click(&mut eye, Button::Right, IN, IN, t));
        assert!(!click(&mut eye, Button::Left, IN, out, t), "let go of beside it");
        assert!(!eye.did(Did::Release(Button::Left, IN.0, IN.1), t), "began somewhere else");
        assert!(!eye.did(Did::Enter, t), "it doesn't have the focus");
        assert!(click(&mut eye, Button::Left, IN, (152, 116), t));
        // It may move away while it is pressed.
        assert!(!eye.did(Did::Press(Button::Left, IN.0, IN.1), t));
        eye.moved((900, 900, 1000, 930));
        assert!(eye.did(Did::Release(Button::Left, IN.0, IN.1), t));
        // The keyboard and other ways to use it.
        let mut eye = Eye::new(&step, Some(AT), Some(node("btn", None, None, true)), t);
        assert!(eye.did(Did::Space, t));
        let mut eye = Eye::new(&step, Some(AT), Some(node("chk", None, Some("unchecked"), false)), t);
        eye.sees(node("chk", None, Some("unchecked, disabled"), false), t);
        assert!(!eye.is_done(t));
        eye.sees(node("chk", None, Some("checked"), false), t);
        assert!(eye.is_done(t));
    }

    #[test]
    fn double_and_right_clicks_and_drags_are_told_apart() {
        let t = Instant::now();
        let later = |ms| t + Duration::from_millis(ms);
        let double = step(Act::DoubleClick);
        let mut eye = Eye::new(&double, Some(AT), None, t);
        assert!(!click(&mut eye, Button::Left, IN, IN, t));
        assert!(!click(&mut eye, Button::Left, IN, IN, later(1500)), "too slow");
        assert!(click(&mut eye, Button::Left, IN, IN, later(1800)));
        let right = step(Act::RightClick);
        let mut eye = Eye::new(&right, Some(AT), None, t);
        assert!(!click(&mut eye, Button::Left, IN, IN, t));
        assert!(click(&mut eye, Button::Right, IN, IN, t));
        let drag = step(Act::Drag);
        let mut eye = Eye::new(&drag, Some(AT), None, t);
        assert!(!click(&mut eye, Button::Left, IN, (153, 116), t));
        assert!(click(&mut eye, Button::Left, IN, (600, 400), t));
    }

    #[test]
    fn typing_is_done_when_the_text_is_there_and_not_in_the_middle() {
        let t = Instant::now();
        let later = |ms| t + Duration::from_millis(ms);
        let mut named = step(Act::Type);
        named.text = Some("Report 2026".into());
        let field = |text: &str, focus| node("edit", Some(text), None, focus);
        let mut eye = Eye::new(&named, Some(AT), Some(field("", true)), t);
        assert!(!eye.is_needless());
        eye.sees(field("Repo", true), later(200));
        assert!(!eye.is_done(later(1500)), "still thinking");
        eye.sees(field("report 2026", true), later(1600));
        assert!(!eye.is_done(later(1700)));
        assert!(eye.is_done(later(1730)));
        eye.sees(field("my report 2026", true), later(3000));
        assert!(!eye.is_done(later(3200)), "more may come");
        assert!(eye.is_done(later(3400)));
        assert!(Eye::new(&named, Some(AT), Some(field("Report 2026.docx", false)), t).is_needless());
        // Their own words count as well, once they leave the field.
        let mut eye = Eye::new(&named, Some(AT), Some(field("", true)), t);
        assert!(!eye.did(Did::Tab, t), "nothing is written yet");
        eye.sees(field("Budget", true), later(100));
        assert!(eye.did(Did::Tab, later(200)));
        assert!(eye.did(Did::Press(Button::Left, 500, 500), later(200)));
        assert!(!eye.did(Did::Press(Button::Left, IN.0, IN.1), later(200)));
        eye.sees(field("Budget", false), later(300));
        assert!(eye.is_done(later(500)));
        // A search needs Enter.
        named.enter = true;
        let mut eye = Eye::new(&named, Some(AT), Some(field("", true)), t);
        eye.sees(field("Report 2026", true), later(100));
        assert!(!eye.is_done(later(9000)));
        assert!(eye.did(Did::Enter, later(9000)));
    }

    #[test]
    fn a_field_that_keeps_its_text_secret_is_judged_by_the_keys() {
        let (secret, t) = (step(Act::Type), Instant::now());
        let field = || UiNode { is_protected: true, ..node("edit", None, None, true) };
        let mut eye = Eye::new(&secret, Some(AT), Some(field()), t);
        assert!(!eye.did(Did::Tab, t));
        assert!(!eye.did(Did::Key, t));
        eye.sees(field(), t + Duration::from_millis(500));
        assert!(!eye.is_done(t + Duration::from_millis(2000)));
        assert!(eye.is_done(t + Duration::from_millis(2600)));
        assert!(eye.did(Did::Enter, t));
    }

    #[test]
    fn sliders_wait_for_the_hand_and_words_for_the_reader() {
        let t = Instant::now();
        let later = |ms| t + Duration::from_millis(ms);
        let mut set = step(Act::Set);
        let mut eye = Eye::new(&set, Some(AT), Some(node("slider", Some("10"), None, false)), t);
        assert!(!eye.is_done(later(60_000)), "untouched");
        eye.sees(node("slider", Some("30"), None, false), later(100));
        eye.sees(node("slider", Some("42"), None, false), later(900));
        assert!(!eye.is_done(later(1500)));
        assert!(eye.is_done(later(2200)));
        set.text = Some("50%".into());
        let mut eye = Eye::new(&set, Some(AT), Some(node("slider", Some("10"), None, false)), t);
        eye.sees(node("slider", Some("50"), None, false), later(100));
        assert!(eye.is_done(later(500)));
        let look = step(Act::Look);
        let eye = Eye::new(&look, None, None, t);
        assert!(!eye.is_done(later(2000)));
        assert!(eye.is_done(later(2600)));
    }

    #[test]
    fn a_field_that_has_the_cursor_needs_no_click() {
        let click = step(Act::Click);
        assert!(Eye::new(&click, Some(AT), Some(node("edit", None, None, true)), Instant::now()).is_needless());
        assert!(!Eye::new(&click, Some(AT), Some(node("btn", None, None, true)), Instant::now()).is_needless());
    }
}
