//! Picks the control someone means by a name.
use crate::engine::Held;
use crate::types::UiNode;

/// A control found by its name.
pub struct Hit {
    pub node: UiNode,
    /// The window it is in, which may be a menu in front of the app's own.
    pub window: isize,
    pub held: Option<Held>,
    /// How well it fits. See `fit`.
    pub score: u32,
}

pub const EXACT: u32 = 100;

/// A name without case, extra spaces, a trailing ellipsis or a menu's shortcut.
pub fn plain(name: &str) -> String {
    let name = name.split('\t').next().unwrap_or_default().replace('&', "");
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    name.trim_end_matches(['.', '…', ':', ' ']).to_owned()
}

/// How well a control fits a name, or 0 if it doesn't. `role` is only a hint.
pub fn fit(node: &UiNode, wanted: &str, role: Option<&str>) -> u32 {
    let wanted = plain(wanted);
    if wanted.is_empty() || node.rect.is_empty() {
        return 0;
    }
    let whole = |text: &str| text.match_indices(&wanted).any(|(at, _)| {
        let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
        // Thai has no spaces between words.
        !wanted.is_ascii() || !letter(text[..at].chars().next_back()) && !letter(text[at + wanted.len()..].chars().next())
    });
    let score = |text: &str| {
        let text = plain(text);
        if text == wanted {
            EXACT
        } else if wanted.chars().count() < 3 || !text.contains(&wanted) || !whole(&text) {
            0
        } else {
            // The more of the text it is, the more likely it is meant.
            let part = (wanted.chars().count() * 20 / text.chars().count()) as u32;
            part + if text.starts_with(&wanted) { 50 } else { 30 }
        }
    };
    let content = if matches!(node.role.as_str(), "edit" | "combo") { node.value.as_deref() } else { None };
    let name = score(&node.name).max(score(&node.automation_id).saturating_sub(4));
    let name = name.max(content.map_or(0, score).saturating_sub(25));
    if name == 0 {
        return 0;
    }
    let same = role.is_some_and(|r| r.eq_ignore_ascii_case(&node.role));
    name + if node.is_interactive() { 15 } else { 0 } + if same { 12 } else { 0 } + if node.is_enabled { 3 } else { 0 }
}

/// Whether a control's place and kind make it the better one of two that fit equally well.
pub(crate) fn distance(node: &UiNode, near: Option<(i32, i32)>) -> i64 {
    let Some((x, y)) = near else { return 0 };
    let r = node.rect;
    let away = |v: i32, low: i32, high: i32| i64::from((low - v).max(v - high).max(0));
    away(x, r.left, r.right).pow(2) + away(y, r.top, r.bottom).pow(2)
}

#[test]
fn the_control_that_is_meant_fits_best() {
    let node = |role: &str, name: &str| UiNode {
        role: role.into(), name: name.into(), is_enabled: true,
        rect: crate::Rect { left: 0, top: 0, right: 80, bottom: 24 }, ..UiNode::default()
    };
    let fit = |role: &str, name: &str, wanted: &str| fit(&node(role, name), wanted, None);
    assert!(fit("menu", "Save As...\tCtrl+Shift+S", "save as") >= EXACT);
    assert!(fit("btn", "Export", "export") > fit("text", "Export", "export"), "the button, not its caption");
    assert!(fit("btn", "Export", "Export") > fit("btn", "Export as PDF", "Export"));
    assert!(fit("btn", "Export as PDF", "Export") > fit("btn", "Learn about Export here", "Export"));
    assert_eq!(fit("btn", "Exporter", "Export"), 0, "only whole words");
    assert_eq!(fit("btn", "Page 12", "1"), 0, "short names must match exactly");
    assert!(fit("btn", "ส่งออกไฟล์", "ส่งออก") > 0);
    let wanted = node("link", "Settings");
    assert!(super::find::fit(&wanted, "Settings", Some("link")) > super::find::fit(&wanted, "Settings", Some("btn")));
}
