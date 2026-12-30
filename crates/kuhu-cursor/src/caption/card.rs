//! An answer in a rounded shape that grows while a dot writes it, like the words beside a mark.
use crate::annotate::label::{outline, reveal};
use crate::annotate::soft::halo;
use crate::annotate::{INK, toward};
use crate::typography::{draw_tracked, inter, measure_tracked};
use crate::words::wrap;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Transform};

// Sizes in points.
const LETTERS: f32 = 17.;
const ROW: f32 = 26.;
const PAD_X: f32 = 17.;
const PAD_Y: f32 = 10.;
const CORNER: f32 = 18.;
const DOT: f32 = 4.4;
/// From the last letter to the middle of the dot.
const GAP: f32 = 10.;
/// Room around the shape for its shadow.
pub const MARGIN: f32 = 26.;
const SHADOW: f32 = 17.;
/// How far letters may stick out of their line, such as Thai ones with marks.
const OVER: f32 = 8.;
const TRACKING: f32 = -0.018;
pub const MAX_LINES: usize = 20;

// Times in milliseconds.
const POP: f32 = 150.;
/// How long the dot is alone before the first word.
const WAIT: f32 = 90.;
/// Letter heights written per second. Faster if more words wait than are written in `CATCH_UP`.
const SPEED: f32 = 46.;
const CATCH_UP: f32 = 320.;
/// A line gets its room this long before the first letter is written on it.
const AHEAD: f32 = 55.;

struct Row {
    text: String,
    width: f32,
    letters: Pixmap,
}

pub struct Card {
    rows: Vec<Row>,
    column: f32,
    light: bool,
    unit: f32,
    /// Whether no more text will come.
    complete: bool,
    age: f32,
    /// Pixels written, over all lines together.
    written: f32,
    /// Width and height of the shape now.
    size: (f32, f32),
    dot: f32,
}

fn measure(text: &str, unit: f32) -> f32 {
    measure_tracked(text, LETTERS * unit, inter(true), TRACKING)
}

/// The lines of a text in a column, and how wide the widest is. In points.
pub fn lines(text: &str, column: f32) -> (Vec<String>, f32) {
    let lines = wrap(text, column, MAX_LINES, &|t| measure(t, 1.));
    let widest = lines.iter().map(|l| measure(l, 1.)).fold(0., f32::max);
    (lines, widest.ceil())
}

/// The narrowest column that needs no more lines, so the last one isn't a single word.
pub fn even_column(text: &str, column: f32) -> f32 {
    let most = lines(text, column).0.len();
    let (mut low, mut high) = (LETTERS * 7., column);
    if most < 2 || most == MAX_LINES {
        return column;
    }
    for _ in 0..6 {
        let middle = (low + high) * 0.5;
        if lines(text, middle).0.len() <= most { high = middle } else { low = middle }
    }
    high.ceil()
}

/// Width and height of the shape around lines of this width, in points.
pub fn size(width: f32, rows: usize) -> (f32, f32) {
    (width + PAD_X * 2., rows as f32 * ROW + PAD_Y * 2.)
}

impl Row {
    fn new(text: String, light: bool, u: f32) -> Option<Self> {
        let width = measure(&text, u);
        let mut letters = Pixmap::new((width + 6. * u).ceil() as u32, ((ROW + OVER * 2.) * u).ceil() as u32)?;
        // Thai has marks above and below its letters, so they sit a little higher than Latin ones.
        let baseline = ((OVER + ROW * 0.5 + LETTERS * 0.35) * u).round() as i32;
        let face = if light { (22, 22, 26) } else { (250, 250, 252) };
        draw_tracked(&mut letters, inter(true)?, &text, LETTERS * u, ((3. * u).round() as i32, baseline), face, TRACKING);
        Some(Self { text, width, letters })
    }
}

impl Card {
    /// `column` is the widest a line may be, and `unit` how many pixels make a point.
    pub fn new(text: &str, column: f32, light: bool, unit: f32, complete: bool) -> Self {
        let mut card = Self { rows: Vec::new(), column, light, unit, complete, age: 0., written: 0., size: (0., 0.), dot: 1. };
        card.write(text, complete);
        card
    }

    /// Replaces the text. What is the same as before stays written.
    pub fn write(&mut self, text: &str, complete: bool) {
        let u = self.unit;
        let mut old = std::mem::take(&mut self.rows).into_iter();
        self.rows = wrap(text, self.column * u, MAX_LINES, &|t| measure(t, u)).into_iter()
            .filter_map(|text| match old.next() { Some(row) if row.text == text => Some(row), _ => Row::new(text, self.light, u) }).collect();
        self.complete = complete;
        self.written = self.written.min(self.total());
    }

    /// Goes to a column of another width or colour, or to a display with other pixels, with everything written.
    pub fn settle(&mut self, text: &str, column: f32, light: bool, unit: f32) {
        self.rows.clear();
        (self.column, self.light, self.unit) = (column, light, unit);
        self.write(text, self.complete);
        self.written = self.total();
        self.size = self.goal(0.);
    }

    pub fn lines(&self) -> usize {
        self.rows.len()
    }

    /// Width and height once all of it is written, in points.
    pub fn full_size(&self) -> (f32, f32) {
        size(self.rows.iter().fold(0f32, |w, r| w.max(r.width)) / self.unit, self.rows.len())
    }

    fn total(&self) -> f32 {
        self.rows.iter().map(|r| r.width).sum()
    }

    /// Whether all of it can be read.
    pub fn is_written(&self) -> bool {
        self.complete && self.written >= self.total()
    }

    /// The line that `written` pixels end in, and how far along it.
    fn front(&self, written: f32) -> (usize, f32) {
        let mut left = written;
        for (i, row) in self.rows.iter().enumerate() {
            if left < row.width || i + 1 == self.rows.len() {
                return (i, left.min(row.width));
            }
            left -= row.width;
        }
        (0, 0.)
    }

    fn goal(&self, ahead: f32) -> (f32, f32) {
        let u = self.unit;
        let (row, x) = self.front(self.written);
        let before = self.rows[..row].iter().fold(0f32, |w, r| w.max(r.width));
        let width = before.max(x + (GAP + DOT - 3.) * u * self.dot) + PAD_X * 2. * u;
        (width, (self.front(self.written + ahead).0 + 1) as f32 * ROW * u + PAD_Y * 2. * u)
    }

    /// Moves on. Returns whether there is something new to see.
    pub fn step(&mut self, ms: f32) -> bool {
        let before = (self.written, self.dot, self.size);
        self.age += ms;
        let total = self.total();
        let speed = (SPEED * LETTERS * self.unit / 1000.).max((total - self.written) / CATCH_UP);
        if self.age > WAIT {
            self.written = (self.written + speed * ms).min(total);
        }
        self.dot = toward(self.dot, if self.is_written() { 0. } else { 1. }, ms / 170.);
        let goal = self.goal(speed * AHEAD);
        let near = |from: f32, to: f32, time: f32| if (to - from).abs() < 0.3 { to } else { from + (to - from) * (1. - (-ms / time).exp()) };
        // The words are never ahead of the shape.
        let width = if goal.0 > self.size.0 { goal.0 } else { near(self.size.0, goal.0, 40.) };
        self.size = (width, if self.size.1 == 0. { goal.1 } else { near(self.size.1, goal.1, 32.) });
        // The dot keeps moving while more words are on their way.
        self.age < POP + ms || self.dot > 0. || before != (self.written, self.dot, self.size)
    }

    /// The card with its shadow, which reaches `MARGIN` beyond its corner.
    pub fn picture(&self) -> Option<Pixmap> {
        let u = self.unit;
        let margin = (MARGIN * u).round();
        let (w, h) = self.size;
        let mut pixmap = Pixmap::new((w + margin * 2.).ceil() as u32, (h + margin * 2.).ceil() as u32)?;
        // It pops up around the dot, a little too large at first.
        let t = (self.age / POP).min(1.);
        let scale = 0.5 + 0.5 * (1. + 2.1 * (t - 1.).powi(3) + 1.1 * (t - 1.).powi(2));
        let opacity = (self.age / 80.).min(1.);
        let (px, py) = ((PAD_X + GAP) * u, (PAD_Y + ROW * 0.5) * u);
        let pose = Transform::from_translate(margin + px, margin + py).pre_scale(scale, scale).pre_translate(-px, -py);
        let path = outline(&[(w, h)], CORNER * u)?;
        let mut paint = Paint::default();
        paint.anti_alias = true;
        halo(&mut pixmap, &path, pose.post_translate(0., 5. * u), SHADOW * u, (0, 0, 0), 0.32 * opacity);
        let body = if self.light { (255, 255, 255) } else { (21, 21, 25) };
        paint.set_color_rgba8(body.0, body.1, body.2, (255. * opacity).round() as u8);
        pixmap.fill_path(&path, &paint, FillRule::Winding, pose, None);
        let (last, x) = self.front(self.written);
        for (i, row) in self.rows.iter().enumerate().take(last + 1) {
            let front = if i < last || x > row.width - 0.5 { f32::MAX } else { x + 3. * u };
            let at = (margin + (PAD_X - 3.) * u, margin + (PAD_Y + i as f32 * ROW - OVER) * u);
            reveal(&mut pixmap, &row.letters, (at.0.round() as i32, at.1.round() as i32), 0..row.letters.height() as i32, front, 13. * u, opacity);
        }
        // It breathes while it waits for more words.
        let waits = !self.complete && self.written >= self.total();
        let size = DOT * u * self.dot * if waits { 1. + 0.18 * (self.age / 150.).sin() } else { 1. };
        if size > 0.2 && let Some(dot) = PathBuilder::from_circle(PAD_X * u + x + if self.written > 0. { GAP * u } else { DOT * u }, (PAD_Y + (last as f32 + 0.5) * ROW) * u, size) {
            paint.set_color_rgba8(INK.0, INK.1, INK.2, (255. * opacity).round() as u8);
            pixmap.fill_path(&dot, &paint, FillRule::Winding, pose, None);
        }
        Some(pixmap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "คลิปที่มียอดวิวเยอะที่สุดคือ The Little Dragon มี 1.2 ล้านวิว อยู่แถวบนสุด กดปุ่มเล่นได้เลยครับ แล้วกดหัวใจถ้าชอบ";

    #[test]
    fn it_is_written_steadily_however_the_words_arrive() {
        for unit in [1., 1.5] {
            // In parts with pauses, and all at once.
            for parts in [vec![24, 60, 130, TEXT.len()], vec![TEXT.len()]] {
                let mut card: Option<Card> = None;
                let mut fronts = Vec::new();
                for end in &parts {
                    let end = (0..=*end).rev().find(|i| TEXT.is_char_boundary(*i)).unwrap();
                    let complete = end == TEXT.len();
                    match &mut card {
                        Some(card) => card.write(&TEXT[..end], complete),
                        None => card = Some(Card::new(&TEXT[..end], 320., false, unit, complete)),
                    }
                    let card = card.as_mut().unwrap();
                    for _ in 0..if complete { 400 } else { 30 } {
                        card.step(5.5);
                        fronts.push(card.written);
                        let (w, h) = card.size;
                        let (full, room) = (card.full_size(), (GAP + DOT) * unit);
                        assert!(w <= full.0 * unit + room && h <= full.1 * unit + 0.5, "{:?} {full:?}", card.size);
                    }
                }
                let card = card.unwrap();
                assert!(fronts.windows(2).all(|f| f[1] >= f[0] - 0.01), "never goes back");
                assert!(card.is_written() && card.dot == 0. && card.lines() >= 3);
                let (w, h) = card.full_size();
                assert!((card.size.0 - w * unit).abs() < 1. && (card.size.1 - h * unit).abs() < 1., "{:?} {w} {h}", card.size);
                assert!(!Card::new("Done", 320., false, unit, true).is_written());
            }
        }
    }

    #[test]
    fn a_long_answer_is_readable_within_two_seconds_and_then_rests() {
        let text = "Several words that need wrapping, one after the other. ".repeat(14);
        let mut card = Card::new(&text, 400., true, 1., true);
        let mut ms = 0.;
        while !card.is_written() { card.step(5.5); ms += 5.5; }
        assert!((600. ..2000.).contains(&ms), "{ms}");
        for _ in 0..80 { card.step(5.5); }
        assert!(!card.step(5.5), "nothing moves any more");
    }

    #[test]
    fn words_are_on_an_opaque_shape_with_room_for_its_shadow() {
        for light in [false, true] {
            let mut card = Card::new(TEXT, 320., light, 1., true);
            for step in 0..300 {
                card.step(5.5);
                let Some(p) = card.picture() else { panic!("no picture") };
                let (w, h) = (p.width(), p.height());
                let edge = (0..w).flat_map(|x| [(x, 0), (x, h - 1)]).chain((0..h).flat_map(|y| [(0, y), (w - 1, y)]));
                assert!(edge.into_iter().all(|(x, y)| p.pixel(x, y).unwrap().alpha() < 12), "step {step}");
            }
            let p = card.picture().unwrap();
            let inside = |x: u32, y: u32| p.pixel(MARGIN as u32 + x, MARGIN as u32 + y).unwrap();
            assert!((20..200).all(|x| (12..60).all(|y| inside(x, y).alpha() == 255)));
            assert_eq!(inside(8, 30).red() > 128, light);
            // The last letters are as clear as the first ones.
            card.written -= 0.001;
            assert_eq!(card.picture().unwrap().data(), p.data());
        }
    }

    #[test]
    fn a_finished_answer_has_no_single_word_on_its_last_line() {
        let text = "The export button is in the top right corner. It saves a PDF to your Downloads folder.";
        let (plain, _) = lines(text, 400.);
        let (even, widest) = lines(text, even_column(text, 400.));
        assert_eq!(plain.len(), even.len());
        assert!(measure(even.last().unwrap(), 1.) > widest * 0.5, "{even:?}");
    }
}
