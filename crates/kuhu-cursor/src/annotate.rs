//! Marks drawn over the screen: hand-drawn loops, arrows and lines with words beside them. They
//! never take the focus or a click.
mod follow;
mod ink;
pub(crate) mod label;
mod look;
mod mark;
#[cfg(all(test, windows))]
mod screen_tests;
pub(crate) mod soft;
mod stage;
mod stroke;

pub use follow::{Bounds, Found, Locate, Pin, corner, is_own_window, window_for};
pub use ink::Ink;

use crate::panel::scale_at;
use crate::typography::{draw_text, inter, measure_text, text_zoom};
use anyhow::{Result, anyhow};
use mark::{LETTERS, Mark, Picture, Style, join};
use serde::{Deserialize, Serialize};
use stage::{Cmd, Drawing, New};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke as Pen, Transform};

type Rgb = (u8, u8, u8);

const TITLE: &str = "KuHu Screen Annotations";
/// Ink when nobody asks for a colour.
pub(crate) const INK: Rgb = (255, 92, 61);
/// More marks than this are shown at once, as small numbers or names on thin boxes.
const MANY: usize = 8;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum AnnotationItem {
    /// Circles a control, or frames a larger area.
    #[serde(alias = "rect", alias = "highlight")]
    Box {
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        label: Option<String>,
    },
    #[serde(alias = "oval", alias = "ellipse")]
    Circle {
        cx: i32,
        cy: i32,
        rx: i32,
        #[serde(default)]
        ry: Option<i32>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        label: Option<String>,
    },
    Underline {
        x: i32,
        y: i32,
        width: i32,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        label: Option<String>,
    },
    Arrow {
        from_x: i32,
        from_y: i32,
        to_x: i32,
        to_y: i32,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        label: Option<String>,
    },
    #[serde(alias = "polyline", alias = "stroke", alias = "freehand")]
    Line {
        points: Vec<(i32, i32)>,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        width: Option<f32>,
    },
    #[serde(alias = "tick")]
    Check {
        x: i32,
        y: i32,
        size: i32,
        #[serde(default)]
        color: Option<String>,
    },
    Cross {
        x: i32,
        y: i32,
        size: i32,
        #[serde(default)]
        color: Option<String>,
    },
    #[serde(alias = "text", alias = "callout")]
    Label {
        x: i32,
        y: i32,
        text: String,
        #[serde(default)]
        color: Option<String>,
    },
}

impl AnnotationItem {
    /// The same mark after its target went from one place to another.
    pub fn moved(&self, from: Bounds, to: Bounds) -> Self {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let (wider, taller) = (to.2 - to.0 - (from.2 - from.0), to.3 - to.1 - (from.3 - from.1));
        let mut item = self.clone();
        match &mut item {
            Self::Box { x, y, width, height, .. } => {
                (*x, *y, *width, *height) = (*x + dx, *y + dy, (*width + wider).max(6), (*height + taller).max(6));
            }
            Self::Underline { x, y, width, .. } => (*x, *y, *width) = (*x + dx, *y + dy + taller, (*width + wider).max(6)),
            Self::Circle { cx: x, cy: y, .. } => (*x, *y) = (*x + dx + wider / 2, *y + dy + taller / 2),
            Self::Label { x, y, .. } => (*x, *y) = (*x + dx, *y + dy),
            Self::Check { x, y, .. } | Self::Cross { x, y, .. } => (*x, *y) = (*x + dx + wider, *y + dy + taller / 2),
            Self::Arrow { from_x, from_y, to_x, to_y, .. } => {
                (*from_x, *from_y, *to_x, *to_y) = (*from_x + dx, *from_y + dy, *to_x + dx, *to_y + dy);
            }
            Self::Line { points, .. } => for p in points { *p = (p.0 + dx, p.1 + dy) },
        }
        item
    }

    /// Whether only the pen is used, so that several can be one drawing.
    fn is_ink(&self) -> bool {
        matches!(self, Self::Line { .. } | Self::Check { .. } | Self::Cross { .. } | Self::Underline { label: None, color: None, .. })
    }

    /// What it covers, without words.
    pub fn bounds(&self) -> Bounds {
        match self {
            Self::Box { x, y, width, height, .. } => (*x, *y, x + width, y + height),
            Self::Circle { cx, cy, rx, ry, .. } => {
                let (rx, ry) = (rx.abs(), ry.unwrap_or(*rx).abs());
                (cx - rx, cy - ry, cx + rx, cy + ry)
            }
            Self::Underline { x, y, width, .. } => (*x, y - 2, x + width, y + 2),
            Self::Arrow { from_x, from_y, to_x, to_y, .. } => (*from_x.min(to_x), *from_y.min(to_y), *from_x.max(to_x), *from_y.max(to_y)),
            Self::Line { points, .. } => points.iter().fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), |b, p| {
                (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))
            }),
            Self::Check { x, y, size, .. } | Self::Cross { x, y, size, .. } => (x - size / 2, y - size / 2, x + size / 2, y + size / 2),
            Self::Label { x, y, .. } => (*x, *y, *x, *y),
        }
    }
}

/// A mark to show, and how.
pub struct NewMark {
    pub item: AnnotationItem,
    /// A few letters in a coloured chip before the words, such as `2/5`.
    pub badge: Option<String>,
    /// Letter size in points.
    pub letters: Option<f32>,
    /// Words of their own (`Label`) have their middle at the given place, not their corner.
    pub middle: bool,
    /// The control it stays on.
    pub pin: Option<Pin>,
}

impl From<AnnotationItem> for NewMark {
    fn from(item: AnnotationItem) -> Self {
        Self { item, badge: None, letters: None, middle: false, pin: None }
    }
}

fn stage() -> Result<&'static mpsc::Sender<Cmd>> {
    static STAGE: OnceLock<mpsc::Sender<Cmd>> = OnceLock::new();
    if let Some(tx) = STAGE.get() {
        return Ok(tx);
    }
    let (tx, rx) = mpsc::channel();
    let news = tx.clone();
    std::thread::Builder::new().name("kuhu-screen-annotate".into()).spawn(move || {
        if let Err(e) = stage::run(rx, news) {
            tracing::warn!("Screen annotation overlay loop ended: {e:#}");
        }
    })?;
    Ok(STAGE.get_or_init(|| tx))
}

/// Gets the drawing thread and the letters ready, so the first mark appears as fast as the next ones.
pub fn warm_up() {
    if stage().is_ok() {
        std::thread::spawn(|| label::Label::new("Ready พร้อม", None, LETTERS, 1.).map(|mut l| {
            Pixmap::new(200, 80).map(|mut p| l.draw(&mut p, 16, 16, 5000., true, INK, 1.))
        }));
    }
}

/// Shows marks without words from a pointer. See `show_marks`.
pub fn show_screen_annotations(items: Vec<AnnotationItem>, duration_ms: u64, append: bool) -> Result<usize> {
    let count = items.len();
    show_marks(items.into_iter().map(NewMark::from).collect(), duration_ms, append, None)?;
    Ok(count)
}

/// Draws marks one after the other, led by the pointer if there is one. They leave after
/// `duration_ms`, or stay until cleared if it is 0. Returns a number for each separate mark.
pub fn show_marks(marks: Vec<NewMark>, duration_ms: u64, append: bool, cursor: Option<&crate::CursorAnimator>) -> Result<Vec<u64>> {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    if marks.is_empty() {
        return Err(anyhow!("annotate_screen requires at least one annotation item"));
    }
    let tx = stage()?;
    let stay = (duration_ms != 0).then(|| Duration::from_millis(duration_ms.clamp(500, 120_000)));
    // Lines next to each other are one drawing.
    let mut groups: Vec<(Vec<AnnotationItem>, NewMark)> = Vec::new();
    for mark in marks {
        let alone = |pin: &Option<Pin>| pin.as_ref().is_none_or(|p| p.locate.is_none());
        match groups.last_mut() {
            Some((items, first)) if mark.item.is_ink() && items.iter().all(AnnotationItem::is_ink) && alone(&mark.pin) && alone(&first.pin) => {
                items.push(mark.item);
            }
            _ => groups.push((vec![mark.item.clone()], mark)),
        }
    }
    let (many, several) = (groups.len() > MANY, groups.len() > 1);
    let mut start = Instant::now();
    let mut lead = Vec::new();
    let mut new = Vec::new();
    if many {
        let items: Vec<_> = groups.into_iter().flat_map(|g| g.0).collect();
        let picture = hints(&items).ok_or_else(|| anyhow!("Those marks are not on the screen"))?;
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        new.push(New { id, drawing: Drawing::Still(picture), items: Vec::new(), badge: None, letters: LETTERS, unit: 1., middle: false, pin: None });
    } else {
        for (items, mark) in groups {
            let bounds = items.iter().map(AnnotationItem::bounds).reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))).unwrap_or_default();
            let unit = scale_at((bounds.0 + bounds.2) / 2, (bounds.1 + bounds.3) / 2);
            let letters = (mark.letters.unwrap_or(LETTERS) * text_zoom()).clamp(11., 110.);
            let style = Style { unit, letters, badge: mark.badge.as_deref(), hurry: several, read: false, middle: mark.middle };
            let Some(drawn) = Mark::new(&items, start, &style) else { continue };
            start = drawn.lifted().map_or(start, |at| at + Duration::from_millis(70));
            lead.extend_from_slice(drawn.inks());
            new.push(New {
                id: NEXT.fetch_add(1, Ordering::Relaxed), drawing: Drawing::Mark(drawn), items, badge: mark.badge, letters, unit, middle: mark.middle,
                pin: mark.pin.map(|p| (p, bounds)),
            });
        }
    }
    if new.is_empty() {
        return Err(anyhow!("There was nothing to draw"));
    }
    let ids = new.iter().map(|n| n.id).collect();
    tx.send(Cmd::Show { marks: new, stay, append }).map_err(|_| anyhow!("screen annotation overlay channel closed"))?;
    if let Some(cursor) = cursor {
        if lead.is_empty() { cursor.hide() } else { cursor.trace(lead) }
    }
    Ok(ids)
}

/// Turns a mark green with a tick, then takes it away.
pub fn finish_mark(id: u64) {
    send(Cmd::Finish(id));
}

/// Lets rings spread from a mark, to remind of it.
pub fn call_mark(id: u64) {
    send(Cmd::Call(id));
}

pub fn remove_mark(id: u64) {
    send(Cmd::Remove(id));
}

/// Takes all marks away.
pub fn clear_screen_annotations() -> Result<()> {
    send(Cmd::Clear);
    Ok(())
}

fn send(cmd: Cmd) {
    if let Ok(tx) = stage() {
        let _ = tx.send(cmd);
    }
}

/// How often the user cleared marks with Esc. Compare two readings to notice it.
pub fn dismissals() -> u64 {
    stage::DISMISSED.load(Ordering::Relaxed)
}


/// Marks on a picture of a screen, for recordings and previews.
pub struct Scene {
    screen: Pixmap,
    marks: Vec<Mark>,
}

impl Scene {
    pub fn new(screen: Pixmap) -> Self {
        Self { screen, marks: Vec::new() }
    }

    /// Adds a mark that is drawn from `start` on.
    pub fn add(&mut self, mark: NewMark, start: Instant) -> Vec<Ink> {
        let style = Style { unit: 1., letters: mark.letters.unwrap_or(LETTERS) * text_zoom(), badge: mark.badge.as_deref(), hurry: false, read: false, middle: mark.middle };
        let Some(mut new) = Mark::new(std::slice::from_ref(&mark.item), start, &style) else { return Vec::new() };
        let taken: Vec<_> = self.marks.iter().flat_map(|m| std::iter::once(m.bounds()).chain(m.words())).collect();
        if let Some(seat) = look::seat_on(&new.ask(0), &self.screen, &taken) {
            new.sit(seat, start);
        }
        let inks = new.inks().to_vec();
        self.marks.push(new);
        inks
    }

    pub fn call(&mut self, index: usize, now: Instant) {
        if let Some(mark) = self.marks.get_mut(index) { mark.call(now); }
    }

    pub fn finish(&mut self, index: usize, now: Instant) {
        if let Some(mark) = self.marks.get_mut(index) { mark.finish(now); }
    }

    /// All marks at a moment, and where they go.
    pub fn frame(&mut self, now: Instant) -> Option<(i32, i32, Pixmap)> {
        let pictures: Vec<Picture> = self.marks.iter_mut().filter_map(|m| m.picture(now, 1.)).collect();
        let all = join(&pictures.iter().map(|p| (p, 1.)).collect::<Vec<_>>())?;
        Some((all.x, all.y, all.pixmap))
    }
}

/// Many targets at once: a thin box for each, with its name or number on a small tag.
fn hints(items: &[AnnotationItem]) -> Option<Picture> {
    let boxes: Vec<Bounds> = items.iter().map(AnnotationItem::bounds).collect();
    let (l, t) = (boxes.iter().map(|b| b.0).min()? - 8, boxes.iter().map(|b| b.1).min()? - 24);
    let (r, b) = (boxes.iter().map(|b| b.2).max()? + 90, boxes.iter().map(|b| b.3).max()? + 24);
    let unit = scale_at((l + r) / 2, (t + b) / 2);
    let mut pixmap = Pixmap::new((r - l).clamp(16, 7680) as u32, (b - t).clamp(16, 4320) as u32)?;
    let font = inter(true)?;
    let mut paint = Paint::default();
    paint.anti_alias = true;
    for (item, area) in items.iter().zip(boxes) {
        let (x, y) = ((area.0 - l) as f32, (area.1 - t) as f32);
        let (w, h) = ((area.2 - area.0).max(12) as f32, (area.3 - area.1).max(12) as f32);
        let (color, label) = match item {
            AnnotationItem::Box { color, label, .. } | AnnotationItem::Circle { color, label, .. } | AnnotationItem::Arrow { color, label, .. }
                | AnnotationItem::Underline { color, label, .. } => (color.as_deref(), label.as_deref()),
            AnnotationItem::Label { text, color, .. } => (color.as_deref(), Some(text.as_str())),
            AnnotationItem::Line { color, .. } | AnnotationItem::Check { color, .. } | AnnotationItem::Cross { color, .. } => (color.as_deref(), None),
        };
        let ink = color.map_or(INK, |c| parse_color(Some(c)));
        if !matches!(item, AnnotationItem::Label { .. }) {
            let path = rounded(x, y, w, h, 6. * unit)?;
            paint.set_color_rgba8(20, 20, 24, 120);
            pixmap.stroke_path(&path, &paint, &Pen { width: 3.4 * unit, ..Pen::default() }, Transform::identity(), None);
            paint.set_color_rgba8(ink.0, ink.1, ink.2, 255);
            pixmap.stroke_path(&path, &paint, &Pen { width: 1.8 * unit, ..Pen::default() }, Transform::identity(), None);
        }
        let Some(label) = label else { continue };
        let unit = unit * text_zoom();
        let size = 12. * unit;
        let text = crate::typography::fit(label, size, Some(font), 200. * unit);
        let (tw, th) = (measure_text(&text, size, Some(font)) + 9. * unit, 17. * unit);
        // On the corner, so it hides as little as possible.
        let (tx, ty) = ((x - 5. * unit).max(0.), (y - th * 0.6).max(0.));
        paint.set_color_rgba8(ink.0, ink.1, ink.2, 255);
        pixmap.fill_path(&rounded(tx, ty, tw, th, th * 0.5)?, &paint, FillRule::Winding, Transform::identity(), None);
        let letters = if luminance(ink) > 0.3 { (20, 20, 24) } else { (255, 255, 255) };
        draw_text(&mut pixmap, font, &text, size, (tx + 4.5 * unit) as i32, (ty + 12.6 * unit) as i32, letters);
    }
    Some(Picture { x: l, y: t, pixmap })
}

/// A sheet with every kind of mark, on a light and a dark background.
pub fn preview(path: &str) -> Result<()> {
    let (w, h) = (1500., 760.);
    let mut sheet = Pixmap::new(w as u32, h as u32).ok_or_else(|| anyhow!("No sheet"))?;
    sheet.fill(Color::from_rgba8(250, 250, 251, 255));
    let mut dark = Paint::default();
    dark.set_color_rgba8(24, 25, 29, 255);
    if let Some(half) = tiny_skia::Rect::from_xywh(w / 2., 0., w / 2., h) {
        sheet.fill_rect(half, &dark, Transform::identity(), None);
    }
    let (start, font) = (Instant::now(), inter(false));
    let later = start + Duration::from_secs(20);
    let halves = [(0, (52, 53, 58)), (w as i32 / 2, (214, 216, 222))];
    for (left, ink) in halves {
        let text = |sheet: &mut Pixmap, t: &str, x: i32, y: i32| if let Some(font) = font { draw_text(sheet, font, t, 16., left + x, y, ink) };
        text(&mut sheet, "Personalization", 62, 78);
        text(&mut sheet, "Export", 560, 190);
        text(&mut sheet, "Payment is due on 31 December", 62, 300);
        text(&mut sheet, "12 x 12 = 144", 62, 640);
        text(&mut sheet, "7 x 8 = 54", 62, 690);
    }
    for (left, _) in halves {
        let boxed = |x: i32, y: i32, width: i32, height: i32, label: &str| AnnotationItem::Box {
            x: left + x, y, width, height, color: None, label: Some(label.to_owned()),
        };
        let mark = |item, badge: Option<&str>| NewMark { badge: badge.map(str::to_owned), ..NewMark::from(item) };
        let marks = [
            mark(boxed(60, 62, 122, 22, "Themes and fonts are in here"), None),
            mark(boxed(558, 174, 54, 22, "กดปุ่มนี้เพื่อส่งออกไฟล์ แล้วเลือกที่เก็บไฟล์"), Some("2/5")),
            mark(AnnotationItem::Underline { x: left + 60, y: 308, width: 236, color: None, label: None }, None),
            mark(boxed(330, 400, 340, 210, "Only this part of the page changes"), None),
            mark(AnnotationItem::Check { x: left + 196, y: 634, size: 24, color: None }, None),
            mark(AnnotationItem::Cross { x: left + 172, y: 684, size: 22, color: None }, None),
            mark(boxed(60, 440, 60, 24, "Done"), None),
        ];
        let mut scene = Scene::new(sheet.clone());
        for mark in marks { scene.add(mark, start); }
        scene.finish(6, start + Duration::from_secs(5));
        if let Some((x, y, picture)) = scene.frame(later) {
            sheet.draw_pixmap(x, y, picture.as_ref(), &Default::default(), Transform::identity(), None);
        }
    }
    sheet.save_png(path)?;
    Ok(())
}

pub fn parse_color(name: Option<&str>) -> Rgb {
    let Some(raw) = name.map(str::trim).filter(|s| !s.is_empty()) else {
        return INK;
    };
    if let Some(hex) = raw.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii()) {
        let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16);
        if let (Ok(r), Ok(g), Ok(b)) = (part(0), part(2), part(4)) {
            return (r, g, b);
        }
    }
    match raw.to_ascii_lowercase().as_str() {
        "green" | "lime" | "emerald" => (34, 197, 94),
        "yellow" | "amber" | "gold" => (250, 204, 21),
        "orange" => (251, 146, 60),
        "red" | "crimson" => (239, 68, 68),
        "pink" | "magenta" | "rose" => (236, 72, 153),
        "purple" | "violet" => (168, 85, 247),
        "white" => (248, 250, 252),
        "black" => (24, 24, 28),
        "coral" => INK,
        "blue" => (38, 126, 255),
        _ => (56, 189, 248),
    }
}

/// `value` after one step towards `goal`.
pub(crate) fn toward(value: f32, goal: f32, step: f32) -> f32 {
    if value < goal { (value + step).min(goal) } else { (value - step).max(goal) }
}

/// Speeds up and slows down again, from 0 to 1.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// How bright a colour looks, from 0 to 1, as WCAG defines it.
fn luminance((r, g, b): Rgb) -> f32 {
    let part = |c: u8| {
        let c = f32::from(c) / 255.;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * part(r) + 0.7152 * part(g) + 0.0722 * part(b)
}

fn contrast(a: Rgb, b: Rgb) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<tiny_skia::Path> {
    let r = r.min(w * 0.5).min(h * 0.5);
    let mut path = PathBuilder::new();
    path.move_to(x + r, y);
    path.line_to(x + w - r, y);
    path.quad_to(x + w, y, x + w, y + r);
    path.line_to(x + w, y + h - r);
    path.quad_to(x + w, y + h, x + w - r, y + h);
    path.line_to(x + r, y + h);
    path.quad_to(x, y + h, x, y + h - r);
    path.line_to(x, y + r);
    path.quad_to(x, y, x + r, y);
    path.close();
    path.finish()
}
