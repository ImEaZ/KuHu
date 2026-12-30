//! What the model asks to have drawn on the screen: where it goes, and which control it stays on.
use crate::executor::{ShotTransform, parse_points_array};
use anyhow::{Result, anyhow};
use kuhu_cursor::AnnotationItem;
use kuhu_cursor::annotate::{Bounds, Found, Locate, NewMark, Pin, window_for};
use kuhu_uia::{Held, Reading, Rect, UiNode, UiSnapshot, UiaEngine};
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub(crate) struct Asked {
    pub item: AnnotationItem,
    /// The control it belongs to.
    pub node: Option<UiNode>,
    /// Letter size in points.
    pub letters: Option<f32>,
}

/// Icons smaller than this don't show their own name.
const ICON: i32 = 56;

pub(crate) fn bounds(r: Rect) -> Bounds {
    (r.left, r.top, r.right, r.bottom)
}

fn number(obj: &Value, keys: &[&str]) -> Option<i32> {
    let value = keys.iter().find_map(|k| obj.get(*k).filter(|v| v.is_number()))?;
    value.as_f64().map(|v| v.round() as i32)
}

fn four(obj: &Value, keys: &[&str]) -> Option<[f64; 4]> {
    let list = keys.iter().find_map(|k| obj.get(*k)?.as_array())?;
    let v: Vec<f64> = list.iter().filter_map(Value::as_f64).collect();
    v.try_into().ok()
}

fn pair(value: Option<&Value>) -> Option<(f64, f64)> {
    let v = value?;
    let part = |i: usize, key: &str| v.get(i).or_else(|| v.get(key)).and_then(Value::as_f64);
    Some((part(0, "x")?, part(1, "y")?))
}

fn letters(size: Option<&Value>) -> Option<f32> {
    match size? {
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "small" => Some(13.),
            "large" | "big" => Some(24.),
            "huge" | "xl" | "very large" => Some(36.),
            other => other.trim_end_matches("px").trim_end_matches("pt").trim().parse().ok(),
        },
        v => v.as_f64().map(|v| v as f32),
    }
}

/// The place an item names by its position: left, top, width and height on the screen.
fn area(obj: &Value, shot: Option<ShotTransform>) -> Option<(i32, i32, i32, i32)> {
    if let Some(shot) = shot {
        if let Some([a, b, c, d]) = four(obj, &["img_rect", "image_rect"]) {
            return Some(shot.to_screen_rect(a, b, c, d));
        }
        let at = |key: &str| obj.get(key).and_then(Value::as_f64);
        if let (Some(x), Some(y)) = (at("ix"), at("iy")) {
            let size = |keys: [&str; 3]| keys.into_iter().find_map(at);
            return Some(match (size(["iw", "width", "w"]), size(["ih", "height", "h"])) {
                (Some(w), Some(h)) => shot.to_screen_rect(x, y, x + w, y + h),
                _ => {
                    let (x, y) = shot.to_screen_point(x, y);
                    (x - 24, y - 16, 48, 32)
                }
            });
        }
    }
    if let Some(r) = four(obj, &["rect", "bbox", "bounds"]) {
        let [a, b, c, d] = r.map(|v| v.round() as i32);
        return Some((a.min(c), b.min(d), (c - a).abs().max(12), (d - b).abs().max(12)));
    }
    let (x, y) = (number(obj, &["x", "cx"])?, number(obj, &["y", "cy"])?);
    match (number(obj, &["width", "w"]), number(obj, &["height", "h"])) {
        (Some(w), Some(h)) => Some((x, y, w.max(12), h.max(12))),
        _ => Some((x - 24, y - 16, 48, 32)),
    }
}

fn one(obj: &Value, snap: Option<&UiSnapshot>, top: &Value, shot: Option<ShotTransform>) -> Option<Asked> {
    let text = |keys: &[&str]| keys.iter().find_map(|k| obj.get(*k).or_else(|| top.get(*k)).and_then(Value::as_str))
        .map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned);
    let (color, label) = (text(&["color"]), text(&["label", "text"]));
    let size = obj.get("size").or_else(|| top.get("size"));
    let kind = obj.get("type").or_else(|| obj.get("shape")).and_then(Value::as_str).unwrap_or("box").to_ascii_lowercase();
    let done = |item| Some(Asked { item, node: None, letters: letters(size) });

    let named = |key: &str| obj.get(key).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let node = if named("id").is_some() || named("name").is_some() {
        snap.and_then(|s| s.find_node(named("id"), named("name"))).filter(|n| !n.rect.is_empty()).cloned()
    } else {
        None
    };
    let point = |img: &str, plain: [&str; 2], x: [&str; 2], y: [&str; 2]| -> Option<(i32, i32)> {
        if let (Some(shot), Some((x, y))) = (shot, pair(obj.get(img))) {
            return Some(shot.to_screen_point(x, y));
        }
        let given = plain.iter().find_map(|k| pair(obj.get(*k))).map(|(x, y)| (x.round() as i32, y.round() as i32));
        given.or_else(|| Some((number(obj, &x)?, number(obj, &y)?)))
    };
    match kind.as_str() {
        "arrow" => {
            let from = point("img_from", ["from", "start"], ["from_x", "x1"], ["from_y", "y1"]);
            let to = node.as_ref().map(UiNode::center).or_else(|| point("img_to", ["to", "end"], ["to_x", "x2"], ["to_y", "y2"]));
            if let (Some((from_x, from_y)), Some((to_x, to_y))) = (from, to) {
                return done(AnnotationItem::Arrow { from_x, from_y, to_x, to_y, color, label });
            }
        }
        "line" | "polyline" | "stroke" | "freehand" => {
            let points = match (shot, obj.get("img_points").and_then(Value::as_array)) {
                (Some(shot), Some(list)) => list.iter().filter_map(|p| pair(Some(p))).map(|(x, y)| shot.to_screen_point(x, y)).collect(),
                _ => obj.get("points").map(parse_points_array).unwrap_or_default(),
            };
            let width = obj.get("width").and_then(Value::as_f64).map(|v| v as f32);
            return (points.len() >= 2).then_some(()).and_then(|()| done(AnnotationItem::Line { points, color, width }));
        }
        "circle" | "oval" | "ellipse" if node.is_none() => {
            if let (Some(cx), Some(cy), Some(rx)) = (number(obj, &["cx", "x"]), number(obj, &["cy", "y"]), number(obj, &["rx", "r", "radius"])) {
                return done(AnnotationItem::Circle { cx, cy, rx, ry: number(obj, &["ry"]), color, label });
            }
        }
        "label" | "text" | "callout" if node.is_none() => {
            let at = shot.zip(obj.get("ix").and_then(Value::as_f64)).zip(obj.get("iy").and_then(Value::as_f64))
                .map(|((shot, x), y)| shot.to_screen_point(x, y));
            let (x, y) = at.or_else(|| Some((number(obj, &["x"])?, number(obj, &["y"])?)))?;
            return done(AnnotationItem::Label { x, y, text: label?, color });
        }
        _ => {}
    }
    let (x, y, width, height) = match &node {
        Some(n) => (n.rect.left, n.rect.top, n.rect.width(), n.rect.height()),
        None => area(obj, shot)?,
    };
    // A control's own name says nothing new beside it, unless it is only an icon.
    let label = label.or_else(|| node.as_ref().filter(|n| n.rect.width() < ICON && !n.name.is_empty()).map(|n| n.name.clone()));
    let tick = number(obj, &["size"]).unwrap_or_else(|| if node.is_some() { 22 } else { width.min(height).clamp(16, 64) }).clamp(10, 400);
    // Beside a control, but in the middle of a place.
    let (middle, side) = (y + height / 2, if node.is_some() { x + width + 8 + tick / 2 } else { x + width / 2 });
    let item = match kind.as_str() {
        "underline" => AnnotationItem::Underline { x, y: y + height + 3, width, color, label },
        "check" | "tick" => AnnotationItem::Check { x: side, y: middle, size: tick, color },
        "cross" | "x" => AnnotationItem::Cross { x: side, y: middle, size: tick, color },
        _ => AnnotationItem::Box { x, y, width, height, color, label },
    };
    Some(Asked { item, node, letters: letters(size) })
}

/// Reads the arguments of `annotate_screen`.
pub(crate) fn parse(args: &Value, snap: Option<&UiSnapshot>, shot: Option<ShotTransform>) -> Result<Vec<Asked>> {
    let out: Vec<Asked> = match args.get("items").and_then(Value::as_array) {
        Some(items) => items.iter().filter_map(|item| one(item, snap, args, shot)).collect(),
        None => one(args, snap, &Value::Null, shot).into_iter().collect(),
    };
    if out.is_empty() {
        return Err(anyhow!(
            "annotate_screen requires 'id'/'name' (UIA target), explicit box/circle/arrow/line/label args, or 'items' array"
        ));
    }
    // Pixels of a screenshot passed as places on the screen miss the window, most clearly when
    // it is on another monitor.
    if let Some(win) = snap.map(|s| s.window.rect).filter(|r| !r.is_empty()) {
        const MARGIN: i32 = 140;
        for asked in out.iter().filter(|a| a.node.is_none()) {
            let (l, t, r, b) = asked.item.bounds();
            let (x, y) = ((l + r) / 2, (t + b) / 2);
            let lost_its_sign = win.bottom < 0 && y > 0 || win.right < 0 && x > 0;
            if lost_its_sign || x < win.left - MARGIN || x > win.right + MARGIN || y < win.top - MARGIN || y > win.bottom + MARGIN {
                return Err(anyhow!(
                    "annotate_screen coord ({x},{y}) is outside active window [{},{}..{},{}] — convert screenshot (ix,iy) pixels to real screen coords using the screenshot formula (or pass UIA id/name)!",
                    win.left, win.top, win.right, win.bottom
                ));
            }
        }
    }
    Ok(out)
}

/// How much two areas have in common, from 0 to 1.
fn overlap(a: Rect, b: Rect) -> f32 {
    let area = |r: Rect| (r.width().max(0) as f32) * (r.height().max(0) as f32);
    let both = Rect { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) };
    if both.is_empty() { 0. } else { area(both) / (area(a) + area(b) - area(both)) }
}

/// The control a box from a screenshot was meant to go around. Boxes from models are a few pixels
/// off, while controls know exactly where they are.
fn meant<'a>(target: Rect, label: Option<&str>, nodes: &'a [UiNode]) -> Option<&'a UiNode> {
    let named = |n: &UiNode| label.is_some_and(|l| kuhu_uia::find::fit(n, keyword(l), None) >= kuhu_uia::find::EXACT);
    let near = |n: &UiNode| {
        let ((ax, ay), (bx, by)) = (target.center(), n.center());
        ((ax - bx) as f32).hypot((ay - by) as f32) < 200.
    };
    let usable = nodes.iter().filter(|n| !n.rect.is_empty() && !matches!(n.role.as_str(), "doc" | "window" | "pane"));
    let score = |n: &UiNode| overlap(target, n.rect) + if named(n) && near(n) { 0.6 } else { 0. };
    usable.map(|n| (score(n), n)).filter(|(s, _)| *s >= 0.42).max_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1)
}

/// The part of a label that may be a control's name, as in `Releases (6)` or `Save button`.
fn keyword(label: &str) -> &str {
    let base = label.split('(').next().unwrap_or(label).trim();
    let ends = [" section", " button", " card", " area", " link"];
    ends.iter().find_map(|e| base.strip_suffix(e)).unwrap_or(base).trim()
}

/// Moves boxes onto the controls they were meant for.
pub(crate) async fn snap_to_controls(asked: &mut [Asked], snap: Option<&UiSnapshot>, uia: &UiaEngine, window: isize) {
    for a in asked.iter_mut().filter(|a| a.node.is_none()) {
        let AnnotationItem::Box { x, y, width, height, label, .. } = &a.item else { continue };
        let target = Rect { left: *x, top: *y, right: x + width, bottom: y + height };
        let mut node = snap.and_then(|s| meant(target, label.as_deref(), &s.nodes)).cloned();
        if node.is_none() && window != 0 {
            let found = uia.query_region(window, target, 24).await.unwrap_or_default();
            node = meant(target, label.as_deref(), &found).cloned();
        }
        if let Some(node) = node {
            a.item = a.item.moved(bounds(target), bounds(node.rect));
            a.node = Some(node);
        }
    }
}

/// Attaches marks to their controls, at the place where these are now.
pub(crate) async fn pinned(asked: Vec<Asked>, uia: &UiaEngine, window: isize) -> Vec<NewMark> {
    let mut marks = Vec::new();
    for Asked { mut item, node, letters } in asked {
        let mut locate = None;
        if let Some(node) = node
            && let Ok(held) = uia.hold(&node).await
        {
            if let Some(Reading::Here(now)) = held.read() {
                item = item.moved(bounds(node.rect), bounds(now.rect));
            }
            locate = Some(follow(held, node, uia.clone(), window));
        }
        let (l, t, r, b) = item.bounds();
        let window = window_for((l + r) / 2, (t + b) / 2, if locate.is_some() { window } else { 0 });
        let pin = (window != 0).then_some(Pin { window, locate });
        marks.push(NewMark { letters, pin, ..NewMark::from(item) });
    }
    marks
}

/// Tells where a control is. Pages often replace a control by a new one that looks the same, so it
/// is looked for again before it counts as gone.
pub(crate) fn follow(held: Held, node: UiNode, uia: UiaEngine, window: isize) -> Locate {
    let runtime = tokio::runtime::Handle::try_current().ok();
    let (mut held, mut at, mut lost) = (held, node.center(), None::<Instant>);
    Box::new(move || {
        match held.read()? {
            Reading::Here(now) if now.name == node.name || node.name.is_empty() => {
                (at, lost) = (now.center(), None);
                return Some(Found::At(bounds(now.rect)));
            }
            Reading::Hidden => return Some(Found::Hidden),
            // Lists also reuse a control for another entry.
            Reading::Here(_) | Reading::Gone => {}
        }
        let since = *lost.get_or_insert_with(Instant::now);
        if since.elapsed() > Duration::from_millis(1500) || node.name.is_empty() {
            return Some(Found::Gone);
        }
        let search = uia.find(window, vec![node.name.clone()], Some(node.role.clone()), Some(at));
        if let Some(hit) = runtime.as_ref()?.block_on(search).ok().flatten()
            && let Some(new) = hit.held.filter(|_| hit.node.name == node.name)
        {
            held = new;
            return Some(Found::At(bounds(hit.node.rect)));
        }
        Some(Found::Hidden)
    })
}

/// How long marks stay when nobody says: long enough to read their words twice.
pub(crate) fn stay(asked: &[Asked]) -> u64 {
    let letters: usize = asked.iter().map(|a| match &a.item {
        AnnotationItem::Box { label, .. } | AnnotationItem::Circle { label, .. } | AnnotationItem::Arrow { label, .. }
            | AnnotationItem::Underline { label, .. } => label.as_ref().map_or(0, |l| l.chars().count()),
        AnnotationItem::Label { text, .. } => text.chars().count(),
        _ => 0,
    }).sum();
    (9_000 + letters as u64 * 90).min(45_000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn node(id: &str, role: &str, name: &str, (left, top, right, bottom): Bounds) -> UiNode {
        UiNode { id: id.into(), role: role.into(), name: name.into(), is_enabled: true, rect: Rect { left, top, right, bottom }, ..UiNode::default() }
    }

    #[test]
    fn rect_arrays_inherit_the_top_color_and_wrong_monitor_places_are_refused() {
        let mut upper_win = UiSnapshot::default();
        upper_win.window.rect = Rect { left: -381, top: -2171, right: 3481, bottom: -61 };
        let shot = Some(ShotTransform { orig_left: -381, orig_top: -2171, orig_width: 3862, orig_height: 2110, img_width: 854, img_height: 467 });
        let args = json!({"color": "#ffaa00", "items": [{"label": "Releases (6)", "rect": [2210, -960, 2620, -760]}]});
        let boxed = |x, y, width, height, color: Option<&str>, label: &str| AnnotationItem::Box {
            x, y, width, height, color: color.map(str::to_owned), label: Some(label.to_owned()),
        };
        let parsed = parse(&args, Some(&upper_win), shot).unwrap();
        assert_eq!(parsed[0].item, boxed(2210, -960, 410, 200, Some("#ffaa00"), "Releases (6)"));
        // Pixels of the picture become the exact place on the upper monitor.
        let parsed = parse(&json!({"img_rect": [570, 270, 665, 318], "label": "Releases"}), Some(&upper_win), shot).unwrap();
        assert_eq!(parsed[0].item, boxed(2197, -951, 429, 217, None, "Releases"));
        let wrong = json!({"items": [{"label": "1 star", "x": 608, "y": 55, "width": 61, "height": 17}]});
        assert!(parse(&wrong, Some(&upper_win), shot).is_err());
        assert_eq!(keyword("Releases (6)"), "Releases");
        assert_eq!(keyword("Releases section"), "Releases");
    }

    #[test]
    fn controls_are_marked_exactly_where_they_are() {
        let mut snap = UiSnapshot::default();
        snap.nodes.push(node("e18", "item", "setup.exe", (400, 320, 640, 348)));
        snap.nodes.push(node("e19", "btn", "Settings", (20, 20, 44, 44)));
        let one = |args: Value| parse(&args, Some(&snap), None).unwrap().remove(0);
        let ring = |label: Option<&str>| AnnotationItem::Box { x: 400, y: 320, width: 240, height: 28, color: None, label: label.map(str::to_owned) };
        assert_eq!(one(json!({"id": "e18", "label": "It is here", "arrow": true})).item, ring(Some("It is here")));
        assert_eq!(one(json!({"id": "e18", "type": "circle"})).item, ring(None), "its name is there already");
        let icon = one(json!({"name": "settings"}));
        assert!(matches!(&icon.item, AnnotationItem::Box { label: Some(l), .. } if l == "Settings"), "an icon doesn't show its name");
        assert_eq!(icon.node.unwrap().id, "e19");
        assert_eq!(one(json!({"id": "e18", "type": "underline"})).item, AnnotationItem::Underline { x: 400, y: 351, width: 240, color: None, label: None });
        assert!(matches!(one(json!({"id": "e18", "type": "check"})).item, AnnotationItem::Check { x: 659, y: 334, size: 22, .. }));
        assert_eq!(one(json!({"id": "e18", "label": "Big", "size": "large"})).letters, Some(24.));
        assert!(parse(&json!({"type": "arrow"}), Some(&snap), None).is_err());
    }

    #[test]
    fn pictures_are_marked_with_every_shape() {
        let shot = Some(ShotTransform { orig_left: 100, orig_top: 50, orig_width: 1000, orig_height: 500, img_width: 500, img_height: 250 });
        let args = json!({"items": [
            {"type": "arrow", "img_from": [10, 10], "img_to": [60, 30], "label": "this way"},
            {"type": "line", "img_points": [[0, 0], [10, 20], [20, 0]]},
            {"type": "cross", "img_rect": [100, 100, 120, 120]},
            {"type": "text", "ix": 30, "iy": 40, "text": "x = 4", "size": 30},
            {"type": "underline", "img_rect": [10, 10, 60, 20]}
        ]});
        let items: Vec<_> = parse(&args, None, shot).unwrap().into_iter().map(|a| a.item).collect();
        assert_eq!(items, [
            AnnotationItem::Arrow { from_x: 120, from_y: 70, to_x: 220, to_y: 110, color: None, label: Some("this way".into()) },
            AnnotationItem::Line { points: vec![(100, 50), (120, 90), (140, 50)], color: None, width: None },
            AnnotationItem::Cross { x: 320, y: 270, size: 40, color: None },
            AnnotationItem::Label { x: 160, y: 130, text: "x = 4".into(), color: None },
            AnnotationItem::Underline { x: 120, y: 93, width: 100, color: None, label: None },
        ]);
    }

    #[test]
    fn a_rough_box_goes_to_the_control_it_was_meant_for() {
        let nodes = [
            node("e1", "pane", "", (0, 0, 1000, 800)), node("e2", "btn", "Export", (300, 100, 380, 130)),
            node("e3", "btn", "Share", (390, 100, 470, 130)), node("e4", "link", "Help", (300, 260, 360, 280)),
        ];
        let rough = |l, t, r, b| Rect { left: l, top: t, right: r, bottom: b };
        let id = |r: Rect, label: Option<&str>| meant(r, label, &nodes).map(|n| n.id.as_str());
        assert_eq!(id(rough(294, 92, 388, 134), None), Some("e2"));
        assert_eq!(id(rough(310, 200, 350, 230), Some("Help link")), Some("e4"), "a name close by");
        assert_eq!(id(rough(310, 160, 350, 190), None), None, "nothing is there");
        assert_eq!(id(rough(290, 90, 480, 140), None), None, "both buttons together");
        assert_eq!(id(rough(0, 0, 1000, 790), None), None, "a whole pane is a place, not a control");
    }
}
