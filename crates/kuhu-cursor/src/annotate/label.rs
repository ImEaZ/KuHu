//! The words beside a mark, in a rounded shape that hugs each line and grows while they are written.
use super::{Rgb, ease};
use super::soft::halo;
use crate::typography::{draw_tracked, inter, measure_tracked};
use crate::words::wrap;
use tiny_skia::{FillRule, Paint, Path, PathBuilder, Pixmap, Transform};

// Sizes in points.
const PAD_X: f32 = 13.;
const PAD_Y: f32 = 4.5;
const CORNER: f32 = 15.;
const DOT: f32 = 4.2;
/// From the last letter to the middle of the dot.
const GAP: f32 = 9.;
/// Room around the shape for its shadow.
pub const MARGIN: f32 = 20.;
const SHADOW: f32 = 13.;
/// Neighbouring lines whose ends are closer than this end at the same place.
const SNUG: f32 = 20.;
const MAX_ROWS: usize = 5;
/// Letters stand a little further apart than in the app's own windows, to be read at a glance.
const TRACKING: f32 = -0.022;

// Times in milliseconds.
const POP: f32 = 130.;
/// How long the dot is alone before the first word.
const WAIT: f32 = 80.;
const GROW: f32 = 110.;
const LEAVE: f32 = 190.;
/// Letter heights written per second, and the longest a whole text may take.
const SPEED: f32 = 46.;
const LONGEST: f32 = 850.;

struct Row {
    text: String,
    /// Where the words begin, which is after the badge on the first line.
    start: f32,
    width: f32,
    /// Where the inside of the shape ends once the line is written.
    edge: f32,
}

pub struct Label {
    rows: Vec<Row>,
    badge: Option<(String, f32)>,
    px: f32,
    unit: f32,
    /// The finished words, drawn once for a light or a dark shape.
    letters: Option<(bool, Pixmap)>,
}

/// The shape at one moment, measured from its top left corner.
struct Shape {
    /// Right and bottom end of each line that has begun.
    rows: Vec<(f32, f32)>,
    /// How far each line is written.
    fronts: Vec<f32>,
    /// Middle and size of the writing dot.
    dot: (f32, f32, f32),
}

impl Label {
    /// `px` is the letter size in points, and `unit` how many pixels make a point.
    pub fn new(text: &str, badge: Option<&str>, px: f32, unit: f32) -> Option<Self> {
        let (px, font) = (px * unit, inter(true));
        let badge = badge.map(|b| (b.to_owned(), measure_tracked(b, px * 0.78, font, TRACKING) + 15. * unit));
        let measure = |t: &str| measure_tracked(t, px, font, TRACKING);
        let lines = |width: f32| wrap(text, width, MAX_ROWS, &measure);
        let mut best = lines(px * 19.);
        if best.is_empty() {
            return None;
        }
        if best.len() > 1 && !best.iter().any(|l| l.ends_with('…')) {
            // As narrow as it gets without another line, so the last one isn't a single word.
            let (mut low, mut high) = (px * 8., px * 19.);
            for _ in 0..6 {
                let middle = (low + high) * 0.5;
                let next = lines(middle);
                if next.len() <= best.len() && !next.iter().any(|l| l.ends_with('…')) {
                    (best, high) = (next, middle);
                } else {
                    low = middle;
                }
            }
        }
        let mut rows: Vec<Row> = best.into_iter().enumerate().map(|(i, text)| {
            let start = badge.as_ref().filter(|_| i == 0).map_or(0., |b| b.1 + 4. * unit);
            let width = measure(&text);
            Row { text, start, width, edge: start + width }
        }).collect();
        for _ in 0..rows.len() {
            for i in 1..rows.len() {
                let (a, b) = (rows[i - 1].edge, rows[i].edge);
                if (a - b).abs() < SNUG * unit {
                    (rows[i - 1].edge, rows[i].edge) = (a.max(b), a.max(b));
                }
            }
        }
        Some(Self { rows, badge, px, unit, letters: None })
    }

    fn row_height(&self) -> f32 {
        (self.px * 1.5).round()
    }

    /// Width and height of the finished shape.
    pub fn size(&self) -> (f32, f32) {
        let width = self.rows.iter().fold(0f32, |w, r| w.max(r.edge));
        ((width + PAD_X * 2. * self.unit).ceil(), (self.rows.len() as f32 * self.row_height() + PAD_Y * 2. * self.unit).ceil())
    }

    fn writing(&self) -> f32 {
        let total: f32 = self.rows.iter().map(|r| r.width).sum();
        (total / (SPEED * self.px) * 1000.).clamp(90., LONGEST)
    }

    /// Milliseconds until it stops changing.
    pub fn duration(&self) -> f32 {
        WAIT + self.writing() + LEAVE
    }

    fn shape(&self, ms: f32) -> Shape {
        let u = self.unit;
        let (writing, height) = (self.writing(), self.row_height());
        let total: f32 = self.rows.iter().map(|r| r.width).sum::<f32>().max(1.);
        // A little faster at the start than at the end.
        let x = ((ms - WAIT) / writing).clamp(0., 1.);
        let written = total * x * (1.25 - 0.25 * x);
        let reached = |part: f32| WAIT + writing * (5. - (25. - 16. * part.min(1.)).sqrt()) * 0.5;
        let mut shape = Shape { rows: Vec::new(), fronts: Vec::new(), dot: (0., 0., 0.) };
        let (mut before, mut bottom) = (0., PAD_Y * u);
        let last = self.rows.len() - 1;
        for (i, row) in self.rows.iter().enumerate() {
            let begins = reached(before / total);
            let grown = if i == 0 { 1. } else { ease((ms - begins + 50.) / GROW) };
            if grown <= 0. {
                break;
            }
            let seen = (written - before).clamp(0., row.width);
            before += row.width;
            let (done, takes) = if i == last { (WAIT + writing + 40., LEAVE - 40.) } else { (reached(before / total), GROW) };
            let dot = 1. - ease((ms - done) / takes);
            let front = PAD_X * u + row.start + seen;
            let slack = (row.edge - row.start - row.width) * if row.width > 0. { seen / row.width } else { 1. };
            let middle = bottom + height * grown * 0.5;
            bottom += height * grown;
            shape.rows.push((front + slack + (GAP + DOT - 3.) * u * dot + PAD_X * u, bottom));
            shape.fronts.push(front);
            if seen > 0. || i == 0 || ms >= begins {
                shape.dot = (front + GAP * u, middle, DOT * u * dot);
            }
        }
        if let Some(end) = shape.rows.last_mut() {
            end.1 += PAD_Y * u;
        }
        shape
    }

    /// Draws it as it is `ms` after it appeared, with its top left corner at `(x, y)`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&mut self, pixmap: &mut Pixmap, x: i32, y: i32, ms: f32, light: bool, ink: Rgb, opacity: f32) {
        if ms <= 0. || opacity <= 0. {
            return;
        }
        let u = self.unit;
        let shape = self.shape(ms);
        let Some(path) = outline(&shape.rows, CORNER * u) else { return };
        // It pops up around the dot, a little too large at first.
        let t = (ms / POP).min(1.);
        let back = 1. + 2.1 * (t - 1.).powi(3) + 1.1 * (t - 1.).powi(2);
        let (scale, opacity) = (0.45 + 0.55 * back, opacity * (ms / 70.).min(1.));
        let (px, py) = (shape.dot.0.min(PAD_X * u + GAP * u), (self.row_height() * 0.5 + PAD_Y * u));
        let pose = Transform::from_translate(x as f32 + px, y as f32 + py).pre_scale(scale, scale).pre_translate(-px, -py);
        let mut paint = Paint::default();
        paint.anti_alias = true;
        halo(pixmap, &path, pose.post_translate(0., 3.5 * u), SHADOW * u, (0, 0, 0), 0.3 * opacity);
        let (body, face) = if light { ((255, 255, 255), (22, 22, 26)) } else { ((21, 21, 25), (250, 250, 252)) };
        paint.set_color_rgba8(body.0, body.1, body.2, (255. * opacity).round() as u8);
        pixmap.fill_path(&path, &paint, FillRule::Winding, pose, None);

        let height = self.row_height();
        if let Some((_, width)) = &self.badge {
            let tall = (self.px * 1.22).round();
            let top = PAD_Y * u + (height - tall) * 0.5;
            if let Some(chip) = chip(PAD_X * u - 5. * u, top, *width, tall) {
                paint.set_color_rgba8(ink.0, ink.1, ink.2, (255. * opacity).round() as u8);
                pixmap.fill_path(&chip, &paint, FillRule::Winding, pose, None);
            }
        }
        if t >= 1. || ms > WAIT {
            self.paint_letters(light, face, ink);
            if let Some((_, letters)) = &self.letters {
                for (i, front) in shape.fronts.iter().enumerate() {
                    let top = (PAD_Y * u + i as f32 * height).round() as i32;
                    // The first and last line keep what sticks out of them.
                    let from = if i == 0 { 0 } else { top };
                    let to = if i + 1 == self.rows.len() { letters.height() as i32 } else { top + height as i32 };
                    let shown = if self.rows[i].width <= front - PAD_X * u - self.rows[i].start + 0.01 { f32::MAX } else { *front };
                    reveal(pixmap, letters, (x, y), from..to, shown, 13. * u, opacity);
                }
            }
        }
        let (dx, dy, size) = shape.dot;
        if size > 0.2 && let Some(dot) = PathBuilder::from_circle(dx, dy, size) {
            paint.set_color_rgba8(ink.0, ink.1, ink.2, (255. * opacity).round() as u8);
            pixmap.fill_path(&dot, &paint, FillRule::Winding, pose, None);
        }
    }

    fn paint_letters(&mut self, light: bool, face: Rgb, ink: Rgb) {
        if self.letters.as_ref().is_some_and(|(l, _)| *l == light) {
            return;
        }
        let ((w, h), u, height) = (self.size(), self.unit, self.row_height());
        let (Some(mut pixmap), Some(font)) = (Pixmap::new(w as u32, h as u32), inter(true)) else { return };
        // Thai has marks above and below its letters, so they sit a little higher than Latin ones.
        let baseline = |i: usize| (PAD_Y * u + i as f32 * height + height * 0.5 + self.px * 0.35).round() as i32;
        if let Some((text, width)) = &self.badge {
            let size = self.px * 0.78;
            let left = PAD_X * u - 5. * u + (width - measure_tracked(text, size, Some(font), TRACKING)) * 0.5;
            let color = if super::luminance(ink) > 0.42 { (22, 22, 26) } else { (255, 255, 255) };
            draw_tracked(&mut pixmap, font, text, size, (left.round() as i32, baseline(0) - (self.px * 0.07).round() as i32), color, TRACKING);
        }
        for (i, row) in self.rows.iter().enumerate() {
            draw_tracked(&mut pixmap, font, &row.text, self.px, ((PAD_X * u + row.start).round() as i32, baseline(i)), face, TRACKING);
        }
        self.letters = Some((light, pixmap));
    }
}

/// Copies the rows `ys` of the letters up to `front`, softly fading in over the last `soft` pixels.
pub(crate) fn reveal(to: &mut Pixmap, from: &Pixmap, at: (i32, i32), ys: std::ops::Range<i32>, front: f32, soft: f32, opacity: f32) {
    let (w, h, fw) = (to.width() as i32, to.height() as i32, from.width() as i32);
    let shown: Vec<u32> = (0..fw).map(|x| (256. * opacity * ((front - x as f32) / soft).clamp(0., 1.)) as u32).collect();
    let (source, target) = (from.data(), to.data_mut());
    for y in ys.start.max(-at.1).max(0)..ys.end.min(h - at.1).min(from.height() as i32) {
        for x in (-at.0).max(0)..fw.min(w - at.0) {
            let s = &source[((y * fw + x) * 4) as usize..][..4];
            let k = shown[x as usize];
            if s[3] == 0 || k == 0 {
                continue;
            }
            let d = &mut target[(((y + at.1) * w + x + at.0) * 4) as usize..][..4];
            let left = 65280 - u32::from(s[3]) * k;
            for c in 0..4 {
                d[c] = ((u32::from(s[c]) * k * 255 + u32::from(d[c]) * left) / 65280).min(255) as u8;
            }
        }
    }
}

/// How far along a curve's handles sit so that it looks like a quarter circle.
const ROUND: f32 = 0.5523;

/// Rounds the way from the current point to `end` past `corner`.
fn bend(path: &mut PathBuilder, corner: (f32, f32), end: (f32, f32)) {
    let Some(from) = path.last_point() else { return };
    let mix = |a: f32, b: f32| a + (b - a) * ROUND;
    path.cubic_to(mix(from.x, corner.0), mix(from.y, corner.1), mix(end.0, corner.0), mix(end.1, corner.1), end.0, end.1);
}

/// A shape with a straight left side whose right side follows each line, with every corner rounded.
pub(crate) fn outline(rows: &[(f32, f32)], corner: f32) -> Option<Path> {
    let (&(first, end), &(last, bottom)) = (rows.first()?, rows.last()?);
    let left = corner.min(bottom * 0.5).min(first * 0.5).min(last * 0.5);
    let top = corner.min(end * 0.5).min(first * 0.5);
    let mut path = PathBuilder::new();
    path.move_to(left, 0.);
    path.line_to(first - top, 0.);
    bend(&mut path, (first, 0.), (first, top));
    let mut above = 0.;
    for pair in rows.windows(2) {
        let [(x, y), (next, below)] = [pair[0], pair[1]];
        let step = next - x;
        let r = corner.min(step.abs() * 0.5).min((y - above) * 0.5).min((below - y) * 0.5).max(0.) * step.signum();
        path.line_to(x, y - r.abs());
        bend(&mut path, (x, y), (x + r, y));
        path.line_to(next - r, y);
        bend(&mut path, (next, y), (next, y + r.abs()));
        above = y;
    }
    let low = corner.min((bottom - above) * 0.5).min(last * 0.5);
    path.line_to(last, bottom - low);
    bend(&mut path, (last, bottom), (last - low, bottom));
    path.line_to(left, bottom);
    bend(&mut path, (0., bottom), (0., bottom - left));
    path.line_to(0., left);
    bend(&mut path, (0., 0.), (left, 0.));
    path.close();
    path.finish()
}

fn chip(x: f32, y: f32, width: f32, height: f32) -> Option<Path> {
    outline(&[(width, height)], height * 0.5)?.transform(Transform::from_translate(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(label: &mut Label, ms: f32) -> Pixmap {
        let (w, h) = label.size();
        let margin = MARGIN as i32;
        let mut pixmap = Pixmap::new(w as u32 + 2 * margin as u32, h as u32 + 2 * margin as u32).unwrap();
        label.draw(&mut pixmap, margin, margin, ms, false, (255, 92, 61), 1.);
        pixmap
    }

    /// Pixels nearly as bright as finished letters.
    fn letters(pixmap: &Pixmap) -> usize {
        pixmap.pixels().iter().filter(|p| p.red() > 200 && p.green() > 200 && p.blue() > 200).count()
    }

    #[test]
    fn words_arrive_steadily_and_end_as_the_finished_text() {
        for text in ["Click Export to save it", "กดปุ่มส่งออกที่มุมขวาบน แล้วเลือกไฟล์ PDF เพื่อบันทึกลงเครื่อง"] {
            let mut label = Label::new(text, None, 16., 1.).unwrap();
            let end = label.duration();
            let steps: Vec<usize> = (0..=20).map(|i| letters(&picture(&mut label, end * i as f32 / 20.))).collect();
            assert!(steps.windows(2).all(|s| s[1] >= s[0]), "{steps:?}");
            assert!(steps[3] < steps[20] / 3 && steps[20] > 60, "{steps:?}");
            assert_eq!(picture(&mut label, end).data(), picture(&mut label, end + 5000.).data(), "nothing moves afterwards");
            assert!(end < 1200., "{end}");
        }
    }

    #[test]
    fn nothing_is_drawn_outside_the_room_kept_for_it() {
        let mut label = Label::new("Open the menu in the top left corner and choose Preferences, then Keyboard", Some("2/5"), 16., 1.5).unwrap();
        let (w, h) = label.size();
        let margin = (MARGIN * 1.5) as i32;
        for ms in (0..1200).step_by(35) {
            let mut pixmap = Pixmap::new(w as u32 + 2 * margin as u32, h as u32 + 2 * margin as u32).unwrap();
            label.draw(&mut pixmap, margin, margin, ms as f32, true, (255, 92, 61), 1.);
            let (pw, ph) = (pixmap.width(), pixmap.height());
            let edge = (0..pw).flat_map(|x| [(x, 0), (x, ph - 1)]).chain((0..ph).flat_map(|y| [(0, y), (pw - 1, y)]));
            assert!(edge.into_iter().all(|(x, y)| pixmap.pixel(x, y).unwrap().alpha() < 12), "at {ms} ms");
        }
    }

    #[test]
    fn long_text_wraps_evenly_and_empty_text_has_no_label() {
        let label = Label::new("Pick the second option in this list if you want captions in both languages", None, 16., 1.).unwrap();
        assert!((2..=3).contains(&label.rows.len()));
        let widths: Vec<f32> = label.rows.iter().map(|r| r.width).collect();
        let (low, high) = widths.iter().fold((f32::MAX, 0f32), |(a, b), w| (a.min(*w), b.max(*w)));
        assert!(low > high * 0.55, "{widths:?}");
        assert!(Label::new("  ", None, 16., 1.).is_none());
        let long = Label::new(&"many words ".repeat(90), None, 16., 1.).unwrap();
        assert_eq!(long.rows.len(), MAX_ROWS);
        assert!(long.rows[MAX_ROWS - 1].text.ends_with('…'));
    }
}
