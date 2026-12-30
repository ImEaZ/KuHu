//! Reads the screen around a mark, to pick ink that stands out and a free place for its words.
use super::stroke::Point;
use super::{INK, Rgb, contrast, luminance};
use crate::panel::monitor_at;
use crate::placement::{Area as Cells, ScreenMap, notch_room};

/// Left, top, right and bottom.
pub type Area = (f32, f32, f32, f32);

/// Where the words of a mark belong.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    /// Near the outline, joined to it by an arrow.
    Around,
    /// Behind the tail of an arrow that comes from the first point.
    Tail(Point, Point),
    At(Point),
    /// With their middle there.
    Middle(Point),
}

pub struct Ask {
    pub id: u64,
    /// Everything drawn around the target.
    pub bounds: Area,
    pub outline: Vec<Point>,
    pub label: Option<(f32, f32)>,
    pub place: Place,
    pub unit: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    pub x: i32,
    pub y: i32,
    /// A light shape, for a dark part of the screen.
    pub light: bool,
    pub arrow: Option<(Point, Point)>,
}

/// Ink, and an edge around it where the ink alone would be hard to see.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub ink: Rgb,
    pub edge: Option<Rgb>,
}

/// Used in this order when the screen already has a similar colour there.
const INKS: [Rgb; 4] = [INK, (38, 126, 255), (18, 178, 104), (184, 92, 255)];

/// Our own overlays are left out.
fn capture(area: Area, step: i32) -> Option<(Vec<u8>, usize, usize)> {
    let (x, y) = (area.0 as i32, area.1 as i32);
    let (w, h) = (area.2 as i32 - x, area.3 as i32 - y);
    let (cols, rows) = (w / step, h / step);
    if cols < 4 || rows < 4 {
        return None;
    }
    let shot = crate::screenshot::capture_without(Some(super::TITLE), (x, y, w, h), cols, rows);
    Some((shot.ok()?, cols as usize, rows as usize))
}

fn within(area: Area, screen: Area) -> Area {
    (area.0.max(screen.0), area.1.max(screen.1), area.2.min(screen.2), area.3.min(screen.3))
}

pub fn screen_at(area: Area) -> Option<Area> {
    let (l, t, r, b) = monitor_at(((area.0 + area.2) * 0.5) as i32, ((area.1 + area.3) * 0.5) as i32)?;
    Some((l as f32, t as f32, r as f32, b as f32))
}

/// Ink for a mark that covers `bounds`.
pub fn ink(bounds: Area, asked: Option<Rgb>) -> Look {
    let plain = Look { ink: asked.unwrap_or(INK), edge: None };
    let grown = (bounds.0 - 4., bounds.1 - 4., bounds.2 + 4., bounds.3 + 4.);
    let Some(area) = screen_at(bounds).map(|s| within(grown, s)) else { return plain };
    let step = (((area.2 - area.0) * (area.3 - area.1) / 6000.).sqrt().ceil() as i32).max(1);
    let Some((bgra, ..)) = capture(area, step) else { return plain };
    pick_ink(bgra.chunks_exact(4).map(|p| (p[2], p[1], p[0])), asked)
}

fn pick_ink(pixels: impl Iterator<Item = Rgb>, asked: Option<Rgb>) -> Look {
    let pixels: Vec<Rgb> = pixels.collect();
    let gap = |a: Rgb, b: Rgb| {
        let d = |a: u8, b: u8| (f32::from(a) - f32::from(b)).powi(2);
        (d(a.0, b.0) + d(a.1, b.1) + d(a.2, b.2)).sqrt()
    };
    let share = |test: &dyn Fn(Rgb) -> bool| pixels.iter().filter(|p| test(**p)).count() as f32 / pixels.len().max(1) as f32;
    let ink = asked.unwrap_or_else(|| {
        let alike = INKS.map(|ink| share(&|p| gap(p, ink) < 100.));
        let least = alike.iter().copied().fold(f32::MAX, f32::min);
        INKS[alike.iter().position(|&s| s < 0.1 || s == least).unwrap_or(0)]
    });
    let faint = share(&|p| gap(p, ink) < 175. && contrast(p, ink) < 1.8);
    let light = pixels.iter().map(|p| luminance(*p)).sum::<f32>() / pixels.len().max(1) as f32;
    let edge = if light < 0.42 { (255, 255, 255) } else { (24, 24, 28) };
    Look { ink, edge: (faint > 0.25).then_some(edge) }
}

/// A part of the screen, looked at once for all the marks on it.
struct View {
    map: ScreenMap,
    left: f32,
    top: f32,
    step: f32,
}

impl View {
    fn new(area: Area) -> Option<Self> {
        let step = if (area.2 - area.0) * (area.3 - area.1) > 1_300_000. { 3 } else { 2 };
        let (bgra, cols, rows) = capture(area, step)?;
        Some(Self { map: ScreenMap::new(&bgra, cols, rows)?, left: area.0, top: area.1, step: step as f32 })
    }

    fn cells(&self, (l, t, r, b): Area) -> Option<(Cells, usize, usize)> {
        let at = |v: f32, from: f32| ((v - from) / self.step).max(0.) as usize;
        let (w, h) = (((r - l) / self.step) as usize, ((b - t) / self.step) as usize);
        Some((self.map.at(at(l, self.left), at(t, self.top), w, h)?, w, h))
    }

    /// How much there is to see in an area, as pixels of extra distance worth walking to avoid it.
    fn busy(&self, area: Area) -> f32 {
        let Some((cells, ..)) = self.cells(area) else { return 60. };
        if cells.is_blank() { 0. } else { cells.covered as f32 * self.step * self.step / 160. }
    }

    fn is_dark(&self, area: Area) -> bool {
        self.cells(area).is_none_or(|(cells, w, h)| self.map.brightness(cells, w, h) <= 140)
    }
}

/// Room to look for a place, beyond the size of the words.
const REACH: f32 = 240.;

/// Finds a place for the words of each mark. None covers a mark or other words in `taken`.
pub fn seats(asks: &[Ask], mut taken: Vec<Area>) -> Vec<(u64, Seat)> {
    let screens: Vec<Option<Area>> = asks.iter().map(|a| screen_at(a.bounds)).collect();
    let mut views: Vec<(Area, Option<View>)> = Vec::new();
    for screen in screens.iter().flatten() {
        if views.iter().any(|v| v.0 == *screen) {
            continue;
        }
        let near = asks.iter().zip(&screens).filter(|(a, s)| a.label.is_some() && s.as_ref() == Some(screen)).map(|(a, _)| {
            let ((w, h), reach) = (a.label.unwrap_or_default(), REACH * a.unit);
            (a.bounds.0 - w - reach, a.bounds.1 - h - reach, a.bounds.2 + w + reach, a.bounds.3 + h + reach)
        });
        let Some(area) = near.reduce(|a, b| (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))) else { continue };
        views.push((*screen, View::new(within(area, *screen))));
    }
    taken.extend(asks.iter().map(|a| a.bounds));
    let mut found = Vec::new();
    for (ask, screen) in asks.iter().zip(&screens) {
        let (Some(size), Some(screen)) = (ask.label, screen) else { continue };
        let view = views.iter().find(|v| v.0 == *screen).and_then(|v| v.1.as_ref());
        let seat = sit(ask, size, *screen, view, &taken);
        taken.push((seat.x as f32, seat.y as f32, seat.x as f32 + size.0, seat.y as f32 + size.1));
        found.push((ask.id, seat));
    }
    found
}

/// Like `seats`, for one mark on a picture of a screen.
pub fn seat_on(ask: &Ask, screen: &tiny_skia::Pixmap, taken: &[Area]) -> Option<Seat> {
    let taken: Vec<Area> = taken.iter().copied().chain([ask.bounds]).collect();
    let bgra: Vec<u8> = screen.data().chunks_exact(4).flat_map(|p| [p[2], p[1], p[0], p[3]]).collect();
    let map = ScreenMap::new(&bgra, screen.width() as usize, screen.height() as usize)?;
    let view = View { map, left: 0., top: 0., step: 1. };
    Some(sit(ask, ask.label?, (0., 0., screen.width() as f32, screen.height() as f32), Some(&view), &taken))
}

fn sit(ask: &Ask, (w, h): (f32, f32), screen: Area, view: Option<&View>, taken: &[Area]) -> Seat {
    let u = ask.unit;
    let edge = 10. * u;
    let clamp = |x: f32, y: f32| {
        (x.clamp(screen.0 + edge, (screen.2 - w - edge).max(screen.0 + edge)), y.clamp(screen.1 + edge, (screen.3 - h - edge).max(screen.1 + edge)))
    };
    let seat = |(x, y): Point, arrow| {
        let (x, y) = (x.round(), y.round());
        let light = view.is_none_or(|v| v.is_dark((x, y, x + w, y + h)));
        Seat { x: x as i32, y: y as i32, light, arrow }
    };
    match ask.place {
        Place::At((x, y)) => return seat(clamp(x, y), None),
        Place::Middle((x, y)) => return seat(clamp(x - w * 0.5, y - h * 0.5), None),
        Place::Tail(from, to) => {
            let (dx, dy) = (from.0 - to.0, from.1 - to.1);
            let gap = 9. * u;
            let at = if dx.abs() > dy.abs() * 0.7 {
                (if dx > 0. { from.0 + gap } else { from.0 - gap - w }, from.1 - h * 0.5)
            } else {
                (from.0 - w * 0.5, if dy > 0. { from.1 + gap } else { from.1 - gap - h })
            };
            return seat(clamp(at.0, at.1), None);
        }
        Place::Around => {}
    }
    let (l, t, r, b) = ask.bounds;
    // The notch opens over the middle of the main display, at its top or its bottom.
    let notch = (screen.0 <= 0. && screen.1 <= 0. && screen.2 > 0. && screen.3 > 0.).then(|| {
        let middle = (screen.0 + screen.2) * 0.5;
        let (top, bottom) = match notch_room() {
            (above, 0) => (screen.1, screen.1 + above as f32 * u),
            (_, below) => (screen.3 - below as f32 * u, screen.3),
        };
        (middle - 240. * u, top, middle + 240. * u, bottom)
    });
    let meets = |a: Area, b: Area, room: f32| a.0 < b.2 + room && b.0 < a.2 + room && a.1 < b.3 + room && b.1 < a.3 + room;
    let mut best: Option<(f32, Point, f32)> = None;
    for gap in [54., 70., 92., 122., 164., 220.] {
        for side in 0..4 {
            for slide in 0..=10 {
                let (s, gap) = (slide as f32 / 10., gap * u);
                let across = (l - w * 0.75) + (r - l + w * 0.5) * s;
                let down = (t - h * 0.8 - 26. * u) + (b - t + h * 0.6 + 52. * u) * s;
                let (x, y) = match side { 0 => (r + gap, down), 1 => (across, b + gap), 2 => (across, t - gap - h), _ => (l - gap - w, down) };
                let area = (x, y, x + w, y + h);
                if x < screen.0 + edge || y < screen.1 + edge || area.2 > screen.2 - edge || area.3 > screen.3 - edge
                    || taken.iter().any(|t| meets(area, *t, 12. * u)) {
                    continue;
                }
                let cost = view.map_or(0., |v| v.busy(area)) + gap / u * 0.7 + ((s - 0.5).abs() - 0.2).abs() * 14. + side as f32 * 2.
                    + if notch.is_some_and(|n| meets(area, n, 0.)) { 150. } else { 0. };
                if best.is_none_or(|b| cost < b.0) {
                    best = Some((cost, (x, y), gap));
                }
            }
        }
    }
    if let Some((_, at, _)) = best {
        return seat(at, arrow_to(ask, (at.0, at.1, at.0 + w, at.1 + h)));
    }
    // No room beside it: right below or above, or over a target as large as the screen.
    let gap = 12. * u;
    let y = if b + gap + h + edge <= screen.3 { b + gap } else if t - gap - h >= screen.1 + edge { t - gap - h } else { t + 24. * u };
    seat(clamp((l + r - w) * 0.5, y), None)
}

/// From the nearest edge of the words to the nearest part of the outline.
fn arrow_to(ask: &Ask, (l, t, r, b): Area) -> Option<(Point, Point)> {
    let u = ask.unit;
    let (cx, cy) = ((ask.bounds.0 + ask.bounds.2) * 0.5, (ask.bounds.1 + ask.bounds.3) * 0.5);
    let inset = (22. * u).min((r - l) * 0.5);
    let gap = 7. * u;
    let from = if ask.bounds.1 > b { (cx.clamp(l + inset, r - inset), b + gap) }
        else if ask.bounds.3 < t { (cx.clamp(l + inset, r - inset), t - gap) }
        else if ask.bounds.0 > r { (r + gap, cy.clamp(t + 8. * u, b - 8. * u)) }
        else { (l - gap, cy.clamp(t + 8. * u, b - 8. * u)) };
    let away = |p: &Point| (p.0 - from.0).hypot(p.1 - from.1);
    // A point facing the words, but not at the very edge of a long side.
    let near = ask.outline.iter().min_by(|a, b| (away(a) + (a.0 - cx).hypot(a.1 - cy) * 0.35).total_cmp(&(away(b) + (b.0 - cx).hypot(b.1 - cy) * 0.35)))?;
    let far = away(near);
    let stop = 9. * u;
    (far > 34. * u).then(|| (from, (near.0 + (from.0 - near.0) / far * stop, near.1 + (from.1 - near.1) / far * stop)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = (0., 0., 1600., 1000.);

    /// A screen with text-like marks wherever `text` is true.
    fn view(base: u8, ink: u8, text: impl Fn(i32, i32) -> bool) -> View {
        let (cols, rows) = (800usize, 500usize);
        let mut bgra = vec![base; cols * rows * 4];
        for y in 0..rows {
            for x in 0..cols {
                if x % 3 == 0 && y % 8 < 4 && text(x as i32 * 2, y as i32 * 2) { bgra[(y * cols + x) * 4..][..3].fill(ink); }
            }
        }
        View { map: ScreenMap::new(&bgra, cols, rows).unwrap(), left: 0., top: 0., step: 2. }
    }

    fn ask(l: f32, t: f32, r: f32, b: f32) -> Ask {
        let outline = (0..40).map(|i| {
            let (s, c) = (i as f32 * 0.157).sin_cos();
            ((l + r) * 0.5 + (r - l) * 0.5 * c, (t + b) * 0.5 + (b - t) * 0.5 * s)
        }).collect();
        Ask { id: 1, bounds: (l, t, r, b), outline, label: Some((220., 60.)), place: Place::Around, unit: 1. }
    }

    #[test]
    fn words_go_where_nothing_is_covered_and_the_arrow_ends_at_the_mark() {
        // Text fills the page except for a band on the right.
        let page = view(255, 40, |x, _| x < 900);
        let ask = ask(700., 480., 860., 530.);
        let seat = sit(&ask, (220., 60.), SCREEN, Some(&page), &[ask.bounds]);
        assert!(seat.x >= 900 && !seat.light, "{seat:?}");
        let (from, to) = seat.arrow.unwrap();
        assert!(from.0 < seat.x as f32 && to.0 > 860. && to.0 < from.0, "{seat:?}");
        assert!((to.1 - 505.).abs() < 40., "{seat:?}");
    }

    #[test]
    fn words_stay_on_the_screen_and_off_every_mark() {
        let empty = view(20, 20, |_, _| false);
        for (x, y) in [(20., 20.), (1450., 20.), (20., 930.), (1450., 930.), (700., 20.), (740., 500.)] {
            let first = ask(x, y, x + 130., y + 50.);
            let second = ask(x, (y + 90.).min(940.), x + 130., (y + 130.).min(980.));
            let taken = [first.bounds, second.bounds];
            let a = sit(&first, (220., 60.), SCREEN, Some(&empty), &taken);
            let area = (a.x as f32, a.y as f32, a.x as f32 + 220., a.y as f32 + 60.);
            assert!(area.0 >= 10. && area.1 >= 10. && area.2 <= 1590. && area.3 <= 990., "{a:?}");
            assert!(taken.iter().all(|t| area.0 >= t.2 || area.2 <= t.0 || area.1 >= t.3 || area.3 <= t.1), "{a:?} covers a mark");
            assert!(a.light && a.arrow.is_some(), "{a:?}");
        }
        // A target as large as the screen still gets its words.
        let all = ask(5., 5., 1595., 995.);
        let seat = sit(&all, (220., 60.), SCREEN, Some(&empty), &[all.bounds]);
        assert!(seat.arrow.is_none() && seat.y > 0 && seat.y < 100, "{seat:?}");
    }

    #[test]
    fn ink_stands_out_from_what_is_already_there() {
        let screen = |of: Rgb| std::iter::repeat_n(of, 900);
        assert_eq!(pick_ink(screen((255, 255, 255)), None), Look { ink: INK, edge: None });
        assert_eq!(pick_ink(screen((18, 18, 20)), None), Look { ink: INK, edge: None });
        // On a red button the ink changes, and a greyish middle tone needs an edge.
        assert_ne!(pick_ink(screen((230, 70, 50)), None).ink, INK);
        assert!(pick_ink(screen((140, 130, 150)), None).edge.is_some());
        // A colour someone asked for is kept, with an edge if it would vanish.
        let green = pick_ink(screen((40, 190, 90)), Some((34, 197, 94)));
        assert!(green.ink == (34, 197, 94) && green.edge.is_some());
    }
}
