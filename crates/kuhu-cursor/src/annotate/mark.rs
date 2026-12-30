//! One mark: what the pen draws, an arrow to it and its words. It knows how it looks at any moment.
use super::ink::Ink;
use super::label::{self, Label};
use super::look::{Area, Ask, Look, Place, Seat};
use super::soft::halo;
use super::stroke::{self, Stroke};
use super::{AnnotationItem, INK, Rgb, ease, parse_color};
use std::time::{Duration, Instant};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Transform};

pub struct Picture {
    pub x: i32,
    pub y: i32,
    pub pixmap: Pixmap,
}

pub struct Style<'a> {
    /// Pixels in a point.
    pub unit: f32,
    /// Letter size in points.
    pub letters: f32,
    pub badge: Option<&'a str>,
    /// Several marks follow each other, so each is drawn faster.
    pub hurry: bool,
    /// The words were read before, so they are there at once.
    pub read: bool,
    /// Words of their own have their middle at the given place, not their corner.
    pub middle: bool,
}

pub const LETTERS: f32 = 16.;
const DONE: Rgb = (30, 176, 98);
const WRONG: Rgb = (236, 62, 62);
/// Half the size of the disc with a tick.
const DISC: f32 = 11.;
/// Larger targets get a frame instead of a loop.
const LOOP: (f32, f32) = (640., 150.);
/// Two rings spread from a mark that calls for attention: when each starts, how long it takes and
/// how far it goes.
const RINGS: [f32; 2] = [0., 430.];
const RING: f32 = 980.;
const SPREAD: f32 = 17.;

fn ms(from: Instant, to: Instant) -> f32 {
    to.saturating_duration_since(from).as_secs_f32() * 1000.
}

pub struct Mark {
    inks: Vec<Ink>,
    arrow: Vec<Ink>,
    look: Look,
    asked: Option<Rgb>,
    label: Option<Label>,
    /// When the words appear.
    speaks: Instant,
    read: bool,
    seat: Option<Seat>,
    place: Place,
    unit: f32,
    done: Option<Instant>,
    called: Option<Instant>,
    /// What the picture covers on the screen.
    area: (i32, i32, i32, i32),
    /// The strokes that are finished, and how many.
    base: Option<(usize, Pixmap)>,
}

impl Mark {
    /// `items` are one thing: a marked place with its words, or all the lines of one drawing.
    pub fn new(items: &[AnnotationItem], start: Instant, style: &Style) -> Option<Self> {
        let u = style.unit;
        let mut inks: Vec<Ink> = Vec::new();
        let pace = if style.hurry { 0.72 } else { 1. };
        let mut draw = |stroke: Option<Stroke>, width: f32, (base, each, least, most): (f32, f32, f32, f32), color: Option<Rgb>| {
            let Some(stroke) = stroke else { return };
            let start = inks.last().map_or(start, |i| i.end());
            let time = (base + stroke.length() / u * each).clamp(least, most) * pace;
            let mut ink = Ink::new(stroke, width * u, start, time);
            ink.color = color;
            inks.push(ink);
        };
        const LOOPING: (f32, f32, f32, f32) = (190., 0.34, 230., 400.);
        const FRAMING: (f32, f32, f32, f32) = (240., 0.12, 280., 520.);
        const LINE: (f32, f32, f32, f32) = (110., 0.4, 130., 620.);
        const SHORT: (f32, f32, f32, f32) = (90., 1., 90., 150.);
        let (mut words, mut place, mut asked) = (None, Place::Around, None);
        let float = |v: i32| v as f32;
        for item in items {
            match item {
                AnnotationItem::Box { x, y, width, height, color, label } => {
                    let (l, t) = (float(*x), float(*y));
                    let (r, b) = (l + float(*width).max(6.), t + float(*height).max(6.));
                    if r - l <= LOOP.0 * u && b - t <= LOOP.1 * u {
                        let width = if (r - l).min(b - t) < 26. * u { 3.7 } else { 4.3 };
                        draw(stroke::loop_around(l, t, r, b, 10.5 * u), width, LOOPING, None);
                    } else {
                        draw(stroke::frame(l - 5. * u, t - 5. * u, r + 5. * u, b + 5. * u, 14. * u), 3.8, FRAMING, None);
                    }
                    (words, asked) = (label.as_deref(), color.as_deref());
                }
                AnnotationItem::Circle { cx, cy, rx, ry, color, label } => {
                    let (rx, ry) = (float(rx.abs()).max(6.), float(ry.unwrap_or(*rx).abs()).max(6.));
                    draw(stroke::ellipse(float(*cx), float(*cy), rx, ry), 4.3, LOOPING, None);
                    (words, asked) = (label.as_deref(), color.as_deref());
                }
                AnnotationItem::Underline { x, y, width, color, label } => {
                    draw(stroke::underline(float(*x), float(x + width), float(*y)), 4., LINE, None);
                    (words, asked) = (label.as_deref(), color.as_deref());
                }
                AnnotationItem::Arrow { from_x, from_y, to_x, to_y, color, label } => {
                    let (from, to) = ((float(*from_x), float(*from_y)), (float(*to_x), float(*to_y)));
                    let [shaft, head] = stroke::arrow(from, to, 17. * u)?;
                    draw(Some(shaft), 4.2, LINE, None);
                    draw(Some(head), 4.2, SHORT, None);
                    (words, asked, place) = (label.as_deref(), color.as_deref(), Place::Tail(from, to));
                }
                AnnotationItem::Check { x, y, size, color } => {
                    draw(stroke::check(float(*x), float(*y), float(*size)), 4.6, SHORT, Some(color.as_deref().map_or(DONE, |c| parse_color(Some(c)))));
                }
                AnnotationItem::Cross { x, y, size, color } => {
                    let color = Some(color.as_deref().map_or(WRONG, |c| parse_color(Some(c))));
                    for line in stroke::cross(float(*x), float(*y), float(*size))? {
                        draw(Some(line), 4.6, SHORT, color);
                    }
                }
                AnnotationItem::Line { points, color, width } => {
                    let color = color.as_deref().map(|c| parse_color(Some(c)));
                    draw(stroke::smooth(points), width.unwrap_or(4.).clamp(1.5, 24.) / u, LINE, color);
                }
                AnnotationItem::Label { x, y, text, color } => {
                    let at = (float(*x), float(*y));
                    (words, asked, place) = (Some(text.as_str()), color.as_deref(), if style.middle { Place::Middle(at) } else { Place::At(at) });
                }
            }
        }
        // A long drawing still finishes soon.
        if let Some(end) = inks.last().map(Ink::end) {
            let (total, most) = (ms(start, end), 2600.);
            if total > most {
                let mut at = start;
                for ink in &mut inks {
                    let mut next = Ink::new(stroke::Stroke::clone(&ink.stroke), ink.width, at, ms(ink.start, ink.end()) * most / total);
                    (next.color, at) = (ink.color, next.end());
                    *ink = next;
                }
            }
        }
        let label = words.and_then(|w| Label::new(w, style.badge, style.letters, u));
        if inks.is_empty() && label.is_none() {
            return None;
        }
        let asked = asked.map(|c| parse_color(Some(c)));
        let drawn = inks.last().map_or(0., |i| ms(start, i.end()));
        let speaks = if style.read { start } else { start + Duration::from_secs_f32(drawn * 0.42 / 1000.) };
        let mut mark = Self {
            inks, label, speaks, place, asked, arrow: Vec::new(), look: Look { ink: asked.unwrap_or(INK), edge: None },
            read: style.read, seat: None, unit: u, done: None, called: None, area: (0, 0, 0, 0), base: None,
        };
        mark.measure();
        Some(mark)
    }

    pub fn inks(&self) -> &[Ink] {
        &self.inks
    }

    /// When there is something to see of it.
    pub fn begins(&self) -> Instant {
        self.inks.first().map_or(self.speaks, |i| i.start)
    }

    /// When the pen is lifted.
    pub fn lifted(&self) -> Option<Instant> {
        self.inks.last().map(Ink::end)
    }

    /// Everything the pen draws, without the words.
    pub fn bounds(&self) -> Area {
        let (w, h) = self.label.as_ref().map_or((1., 1.), Label::size);
        match self.place {
            Place::At((x, y)) if self.inks.is_empty() => return (x, y, x + w, y + h),
            Place::Middle((x, y)) if self.inks.is_empty() => return (x - w * 0.5, y - h * 0.5, x + w * 0.5, y + h * 0.5),
            _ => {}
        }
        around(&self.inks)
    }

    pub fn asked(&self) -> Option<Rgb> {
        self.asked
    }

    pub fn ask(&self, id: u64) -> Ask {
        let outline = self.inks.iter().flat_map(|i| i.stroke.points().iter().copied()).collect();
        Ask { id, bounds: self.bounds(), outline, label: self.label.as_ref().map(Label::size), place: self.place, unit: self.unit }
    }

    /// Where the words are on the screen.
    pub fn words(&self) -> Option<Area> {
        let ((w, h), seat) = (self.label.as_ref()?.size(), self.seat?);
        Some((seat.x as f32, seat.y as f32, seat.x as f32 + w, seat.y as f32 + h))
    }

    pub fn look(&self) -> Look {
        self.look
    }

    pub fn set_look(&mut self, look: Look) {
        if self.look != look {
            (self.look, self.base) = (look, None);
        }
    }

    /// Gives the words their place. They start now if they are due.
    pub fn sit(&mut self, seat: Seat, now: Instant) {
        let u = self.unit;
        self.speaks = self.speaks.max(now);
        let begin = if self.read { now } else { self.speaks + Duration::from_millis(110) };
        self.arrow = seat.arrow.and_then(|(from, to)| stroke::arrow(from, to, 13. * u)).map_or_else(Vec::new, |[shaft, head]| {
            let time = (110. + shaft.length() / u * 0.7).clamp(150., 250.);
            let shaft = Ink::new(shaft, 3.1 * u, begin, time);
            let head = Ink::new(head, 3.1 * u, shaft.end(), 75.);
            vec![shaft, head]
        });
        self.seat = Some(seat);
        self.measure();
    }

    /// The person did what this mark asked for.
    pub fn finish(&mut self, now: Instant) {
        if self.done.is_none() {
            self.done = Some(now);
            self.measure();
        }
    }

    /// Calls for attention without covering anything new.
    pub fn call(&mut self, now: Instant) {
        let (l, t, r, b) = self.bounds();
        // Rings around a line would only make it thicker.
        if self.done.is_none() && !self.inks.is_empty() && (r - l).min(b - t) > 14. * self.unit {
            self.called = Some(now);
            self.measure();
        }
    }

    /// When it stops changing.
    pub fn end(&self) -> Instant {
        let mut end = self.speaks;
        for ink in self.inks.last().into_iter().chain(self.arrow.last()) {
            end = end.max(ink.end());
        }
        if self.seat.is_some() && let Some(label) = &self.label {
            end = end.max(self.speaks + Duration::from_secs_f32(if self.read { 0.13 } else { label.duration() / 1000. }));
        }
        if let Some(called) = self.called { end = end.max(called + Duration::from_millis((RINGS[1] + RING) as u64)); }
        self.done.map_or(end, |d| end.max(d + Duration::from_millis(290)))
    }

    fn disc(&self) -> (f32, f32) {
        let (_, t, r, _) = self.bounds();
        (r - 3. * self.unit, t + 3. * self.unit)
    }

    fn measure(&mut self) {
        let u = self.unit;
        let pen = self.inks.iter().chain(&self.arrow).fold(0f32, |w, i| w.max(i.width)) * 0.6 + 11. * u;
        let mut all: Option<Area> = None;
        let mut add = |(l, t, r, b): Area, room: f32| {
            let a = (l - room, t - room, r + room, b + room);
            all = Some(all.map_or(a, |o| (o.0.min(a.0), o.1.min(a.1), o.2.max(a.2), o.3.max(a.3))));
        };
        for strokes in [&self.inks, &self.arrow] {
            if !strokes.is_empty() { add(around(strokes), pen); }
        }
        if self.called.is_some() { add(around(&self.inks), pen + SPREAD * u); }
        if let Some(words) = self.words() { add(words, label::MARGIN * u); }
        if self.done.is_some() {
            let (x, y) = self.disc();
            add((x, y, x, y), (DISC + 5.) * u);
        }
        let (l, t, r, b) = all.unwrap_or_default();
        self.area = (l.floor() as i32, t.floor() as i32, r.ceil() as i32, b.ceil() as i32);
        self.base = None;
    }

    /// How it looks at a moment. `words` is how opaque the words are.
    pub fn picture(&mut self, now: Instant, words: f32) -> Option<Picture> {
        if self.called.is_some_and(|c| ms(c, now) >= RINGS[1] + RING) {
            self.called = None;
            self.measure();
        }
        let (l, t, r, b) = self.area;
        let (w, h) = (u32::try_from(r - l).ok()?, u32::try_from(b - t).ok()?);
        let green = self.done.map_or(0., |d| ease(ms(d, now) / 130.));
        let look = Look { ink: mix(self.look.ink, DONE, green), ..self.look };
        let strokes = || self.inks.iter().chain(&self.arrow);
        let finished = if green > 0. && green < 1. { 0 } else { strokes().take_while(|i| now >= i.end()).count() };
        let mut base = self.base.take().filter(|(n, _)| *n <= finished);
        if base.is_none() {
            base = Some((0, Pixmap::new(w, h)?));
        }
        let (kept, mut below) = base?;
        for ink in strokes().take(finished).skip(kept) {
            lay(&mut below, ink, 1., look, green > 0., self.unit, (l, t));
        }
        let mut pixmap = match self.called {
            Some(called) => {
                let mut rings = Pixmap::new(w, h)?;
                self.rings(&mut rings, ms(called, now), look.ink);
                rings.draw_pixmap(0, 0, below.as_ref(), &PixmapPaint::default(), Transform::identity(), None);
                rings
            }
            None => below.clone(),
        };
        for ink in strokes().skip(finished) {
            lay(&mut pixmap, ink, ink.progress(now), look, green > 0., self.unit, (l, t));
        }
        self.base = Some((finished, below));
        if let (Some(seat), Some(label)) = (self.seat, &mut self.label) {
            let age = if self.read { f32::MAX } else { ms(self.speaks, now) };
            let opacity = if self.read { words * (ms(self.speaks, now) / 130.).min(1.) } else { words };
            label.draw(&mut pixmap, seat.x - l, seat.y - t, age, seat.light, look.ink, opacity);
        }
        if let Some(done) = self.done {
            self.tick(&mut pixmap, ms(done, now));
        }
        Some(Picture { x: l, y: t, pixmap })
    }

    /// Rings in the shape of the mark that grow and fade.
    fn rings(&self, pixmap: &mut Pixmap, age: f32, color: Rgb) {
        let u = self.unit;
        let (l, t, r, b) = around(&self.inks);
        let mut paint = Paint::default();
        paint.anti_alias = true;
        for start in RINGS {
            let at = (age - start) / RING;
            if !(0. ..1.).contains(&at) { continue; }
            let grown = SPREAD * u * (1. - (1. - at).powi(3));
            let (sx, sy) = (1. + 2. * grown / (r - l), 1. + 2. * grown / (b - t));
            let (x, y) = ((l + r) * 0.5, (t + b) * 0.5);
            let pose = Transform::from_row(sx, 0., 0., sy, x - x * sx - self.area.0 as f32, y - y * sy - self.area.1 as f32);
            paint.set_color_rgba8(color.0, color.1, color.2, (150. * (1. - at).powf(1.4)) as u8);
            for ink in &self.inks {
                if let Some(path) = ink.stroke.ink(1., ink.width * (0.95 - 0.45 * at)) {
                    pixmap.fill_path(&path, &paint, FillRule::Winding, pose, None);
                }
            }
        }
    }

    /// A green disc that pops up at the corner of the outline, with a tick written on it.
    fn tick(&self, pixmap: &mut Pixmap, age: f32) {
        let u = self.unit;
        let t = ((age - 30.) / 150.).clamp(0., 1.);
        let size = DISC * u * (1. + 2.6 * (t - 1.).powi(3) + 1.6 * (t - 1.).powi(2)).max(0.);
        let (x, y) = self.disc();
        let (x, y) = (x - self.area.0 as f32, y - self.area.1 as f32);
        let mut paint = Paint::default();
        paint.anti_alias = true;
        for (radius, color) in [(size + 2. * u, (255, 255, 255)), (size, DONE)] {
            if size > 1. && let Some(disc) = PathBuilder::from_circle(x, y, radius) {
                paint.set_color_rgba8(color.0, color.1, color.2, 255);
                pixmap.fill_path(&disc, &paint, FillRule::Winding, Transform::identity(), None);
            }
        }
        let written = ease((age - 110.) / 160.);
        if let Some(path) = stroke::check(x, y, 11.5 * u).and_then(|s| s.ink(written, 2.8 * u)) {
            paint.set_color_rgba8(255, 255, 255, 255);
            pixmap.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
}

fn around(inks: &[Ink]) -> Area {
    let points = inks.iter().flat_map(|i| i.stroke.points());
    points.fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |a, p| (a.0.min(p.0), a.1.min(p.1), a.2.max(p.0), a.3.max(p.1)))
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let part = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
    (part(a.0, b.0), part(a.1, b.1), part(a.2, b.2))
}

/// Draws a stroke as far as the pen got: a soft glow, an edge if it needs one, and the ink.
fn lay(pixmap: &mut Pixmap, ink: &Ink, progress: f32, look: Look, done: bool, unit: f32, at: (i32, i32)) {
    let color = if done { look.ink } else { ink.color.unwrap_or(look.ink) };
    let pose = Transform::from_translate(-at.0 as f32, -at.1 as f32);
    let Some(wide) = ink.stroke.ink(progress, ink.width + 3. * unit) else { return };
    halo(pixmap, &wide, pose, 6. * unit, color, 0.42);
    let mut paint = Paint::default();
    paint.anti_alias = true;
    if let Some((r, g, b)) = look.edge {
        paint.set_color_rgba8(r, g, b, 228);
        pixmap.fill_path(&wide, &paint, FillRule::Winding, pose, None);
    }
    if let Some(path) = ink.stroke.ink(progress, ink.width) {
        paint.set_color_rgba8(color.0, color.1, color.2, 255);
        pixmap.fill_path(&path, &paint, FillRule::Winding, pose, None);
    }
}

/// Puts several pictures into one.
pub fn join(pictures: &[(&Picture, f32)]) -> Option<Picture> {
    let far = |p: &Picture| (p.x + p.pixmap.width() as i32, p.y + p.pixmap.height() as i32);
    let (x, y) = (pictures.iter().map(|p| p.0.x).min()?, pictures.iter().map(|p| p.0.y).min()?);
    let (r, b) = (pictures.iter().map(|p| far(p.0).0).max()?, pictures.iter().map(|p| far(p.0).1).max()?);
    let mut pixmap = Pixmap::new((r - x).clamp(1, 7680) as u32, (b - y).clamp(1, 4320) as u32)?;
    for (picture, opacity) in pictures {
        let paint = PixmapPaint { opacity: *opacity, ..PixmapPaint::default() };
        pixmap.draw_pixmap(picture.x - x, picture.y - y, picture.pixmap.as_ref(), &paint, Transform::identity(), None);
    }
    Some(Picture { x, y, pixmap })
}
