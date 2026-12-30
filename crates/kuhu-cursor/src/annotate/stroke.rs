//! Hand-drawn pen strokes: where the pen goes, and the outline of the ink it leaves.
use tiny_skia::{Path, PathBuilder};

pub type Point = (f32, f32);

/// A pen movement at an even speed. Points are close together, so curves stay smooth while drawn.
#[derive(Clone, Debug)]
pub struct Stroke {
    points: Vec<Point>,
    /// Distance from the start to each point.
    lengths: Vec<f32>,
}

/// Distance between points after resampling.
const STEP: f32 = 3.;

impl Stroke {
    /// `None` when the points are all in one place.
    pub fn new(path: impl IntoIterator<Item = Point>) -> Option<Self> {
        let mut path = path.into_iter().filter(|p| p.0.is_finite() && p.1.is_finite());
        let mut last = path.next()?;
        let (mut points, mut lengths) = (vec![last], vec![0.]);
        let (mut along, mut due) = (0., STEP);
        for next in path {
            let gap = (next.0 - last.0).hypot(next.1 - last.1);
            while due <= along + gap {
                let t = (due - along) / gap;
                points.push((last.0 + (next.0 - last.0) * t, last.1 + (next.1 - last.1) * t));
                lengths.push(due);
                due += STEP;
            }
            (along, last) = (along + gap, next);
        }
        if along - lengths[lengths.len() - 1] > 0.01 {
            points.push(last);
            lengths.push(along);
        }
        (points.len() > 1).then_some(Self { points, lengths })
    }

    pub fn points(&self) -> &[Point] {
        &self.points
    }

    pub fn length(&self) -> f32 {
        self.lengths[self.lengths.len() - 1]
    }

    /// Where the pen is after `progress`, from 0 to 1.
    pub fn at(&self, progress: f32) -> Point {
        let d = self.length() * progress.clamp(0., 1.);
        let i = self.lengths.partition_point(|&l| l < d).clamp(1, self.points.len() - 1);
        let t = (d - self.lengths[i - 1]) / (self.lengths[i] - self.lengths[i - 1]).max(f32::EPSILON);
        let (a, b) = (self.points[i - 1], self.points[i]);
        (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
    }

    /// The ink left after `progress`: about `width` wide, and thinner where the pen touches down
    /// and lifts off.
    pub fn ink(&self, progress: f32, width: f32) -> Option<Path> {
        let drawn = self.length() * progress.clamp(0., 1.);
        if drawn < 0.5 {
            return None;
        }
        let tip = self.at(progress);
        let count = self.lengths.partition_point(|&l| l < drawn - 0.1);
        let mut line: Vec<(Point, f32)> = self.points[..count].iter().copied().zip(self.lengths.iter().copied()).collect();
        line.push((tip, drawn));
        if line.len() < 2 {
            line.insert(0, (self.points[0], 0.));
        }
        let taper = (width * 9.).min(drawn * 0.5);
        let half = |at: f32| {
            let ease = |d: f32| { let t = (d / taper).clamp(0., 1.); t * (2. - t) };
            // A slow swell, as a real pen is never pressed evenly.
            let swell = 1. + 0.09 * (at * 0.021 + 0.8).sin();
            width * 0.5 * swell * (0.34 + 0.66 * ease(at)) * (0.5 + 0.5 * ease(drawn - at))
        };
        let last = line.len() - 1;
        // Direction of travel at a point, and half the width there.
        let pose = |i: usize| {
            let (a, b) = (line[i.saturating_sub(1)].0, line[(i + 1).min(last)].0);
            ((b.1 - a.1).atan2(b.0 - a.0), half(line[i].1))
        };
        let side = |i: usize, turn: f32| {
            let ((angle, w), p) = (pose(i), line[i].0);
            let (s, c) = (angle + turn).sin_cos();
            (p.0 + c * w, p.1 + s * w)
        };
        // Down one side, round the tip, back up the other side, and round the start.
        use std::f32::consts::{FRAC_PI_2, PI};
        let cap = |i: usize, from: f32| (1..6).map(move |k| (i, from - PI * k as f32 / 6.));
        let outline = (0..=last).map(|i| (i, FRAC_PI_2)).chain(cap(last, FRAC_PI_2))
            .chain((0..=last).rev().map(|i| (i, -FRAC_PI_2))).chain(cap(0, -FRAC_PI_2));
        let mut path = PathBuilder::new();
        for (k, (x, y)) in outline.map(|(i, turn)| side(i, turn)).enumerate() {
            if k == 0 { path.move_to(x, y) } else { path.line_to(x, y) }
        }
        path.close();
        path.finish()
    }
}

/// Small steady differences between marks, the same each time a mark is drawn at one place.
fn variation(x: f32, y: f32, n: u32) -> f32 {
    let v = (x * 12.9898 + y * 78.233 + n as f32 * 37.719).sin() * 43758.547;
    (v - v.floor()) * 2. - 1.
}

/// Clear space kept between a loop and what it circles, so the ink doesn't touch it.
const CLEAR: f32 = 3.;

/// A quick loop around a rectangle, closed by running a little past its start. It never touches
/// the rectangle: wide targets get a flatter loop instead of a much larger ellipse.
pub fn loop_around(left: f32, top: f32, right: f32, bottom: f32, pad: f32) -> Option<Stroke> {
    let (cx, cy) = ((left + right) * 0.5, (top + bottom) * 0.5);
    let (w, h) = (((right - left) * 0.5).max(4.), ((bottom - top) * 0.5).max(4.));
    let clear = CLEAR.min(pad * 0.3);
    let touches = |(x, y): Point| (x - cx).abs() < w + clear && (y - cy).abs() < h + clear;
    let path = |n: f32| by_hand((cx, cy), (w + pad, h + pad * 0.86), pad, n);
    let mut n = 2.;
    while n < 40. && path(n).any(touches) {
        n *= 1.08;
    }
    Stroke::new(path(n))
}

/// A loop with a given width and height, for a place that isn't a control.
pub fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<Stroke> {
    Stroke::new(by_hand((cx, cy), (rx, ry), rx.min(ry).min(10.), 2.))
}

/// The way of a hand drawing a loop with half its width and height in `size`. `n` is 2 for an
/// ellipse, and higher the closer it is to a rounded rectangle.
fn by_hand((cx, cy): Point, (a, b): Point, pad: f32, n: f32) -> impl Iterator<Item = Point> {
    const STEPS: usize = 260;
    let tilt = (0.026f32).min(pad * 0.2 / a) * if variation(cx, cy, 1) > 0. { 1. } else { -1. };
    let (sin, cos) = tilt.sin_cos();
    let phase = variation(cx, cy, 2) * 3.;
    let start = -2.05 + variation(cx, cy, 3) * 0.12;
    let sweep = std::f32::consts::TAU + (30. / (a + b)).clamp(0.12, 0.55);
    (0..=STEPS).map(move |i| {
        let t = i as f32 / STEPS as f32;
        let angle = start + sweep * t;
        let (s, c) = angle.sin_cos();
        let flat = |v: f32| v.signum() * v.abs().powf(2. / n);
        // The end runs outside the start, as it does when circling something by hand.
        let out = pad * (0.1 * (angle * 2. + phase).sin() + 0.3 * t * t * t - 0.08);
        let (x, y) = (flat(c) * (a + out), flat(s) * (b + out * 0.8));
        (cx + x * cos - y * sin, cy + x * sin + y * cos)
    })
}

/// A rounded rectangle around a larger area, drawn from its top left corner.
pub fn frame(left: f32, top: f32, right: f32, bottom: f32, radius: f32) -> Option<Stroke> {
    let r = radius.min((right - left) * 0.5).min((bottom - top) * 0.5).max(0.);
    let mut path = vec![(left + r + 14f32.min((right - left) * 0.2), top)];
    for (cx, cy, from) in [(right - r, top + r, -90f32), (right - r, bottom - r, 0.), (left + r, bottom - r, 90.), (left + r, top + r, 180.)] {
        path.extend((0..=12).map(|i| {
            let (s, c) = (from + 7.5 * i as f32).to_radians().sin_cos();
            (cx + r * c, cy + r * s)
        }));
    }
    // Past the start, so the thin ends overlap.
    path.push((left + r + 40f32.min((right - left) * 0.5), top - 0.6));
    Stroke::new(path)
}

/// One line under a word or a row of text.
pub fn underline(left: f32, right: f32, y: f32) -> Option<Stroke> {
    let width = right - left;
    let sag = (width * 0.008).clamp(0.6, 3.) * if variation(left, y, 4) > 0. { 1. } else { -1. };
    Stroke::new((0..=24).map(|i| {
        let t = i as f32 / 24.;
        (left + width * t, y + sag * (t * 5.1).sin() - t * 1.2)
    }))
}

/// A bent shaft and its head. The head is one stroke across the tip.
pub fn arrow(from: Point, to: Point, head: f32) -> Option<[Stroke; 2]> {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dx.hypot(dy);
    if length < 4. {
        return None;
    }
    // Bend upwards, so the shaft arrives from above like a hand would draw it.
    let side = if dx >= 0. { 1. } else { -1. };
    let bend = (length * 0.24).min(60.) * side;
    let middle = (from.0 + dx * 0.5 + dy / length * bend, from.1 + dy * 0.5 - dx / length * bend);
    let curve = |t: f32| {
        let u = 1. - t;
        (u * u * from.0 + 2. * u * t * middle.0 + t * t * to.0, u * u * from.1 + 2. * u * t * middle.1 + t * t * to.1)
    };
    let shaft = Stroke::new((0..=48).map(|i| curve(i as f32 / 48.)))?;
    let head = head.min(length * 0.5);
    let back = curve(1. - (head / length).min(0.5));
    let along = (back.1 - to.1).atan2(back.0 - to.0);
    let barb = |turn: f32| (to.0 + head * (along + turn).cos(), to.1 + head * (along + turn).sin());
    Some([shaft, Stroke::new([barb(0.52), to, barb(-0.52)])?])
}

pub fn check(cx: f32, cy: f32, size: f32) -> Option<Stroke> {
    let at = |x: f32, y: f32| (cx + x * size, cy + y * size);
    let bend = |t: f32| 0.05 * (t * std::f32::consts::PI).sin();
    let down = (0..=8).map(|i| { let t = i as f32 / 8.; at(-0.5 + 0.33 * t, 0.02 + 0.4 * t + bend(t)) });
    let up = (1..=16).map(|i| { let t = i as f32 / 16.; at(-0.17 + 0.69 * t - bend(t), 0.42 - 0.9 * t) });
    Stroke::new(down.chain(up).collect::<Vec<_>>())
}

pub fn cross(cx: f32, cy: f32, size: f32) -> Option<[Stroke; 2]> {
    let line = |x: f32| Stroke::new((0..=12).map(move |i| {
        let t = i as f32 / 12.;
        (cx + x * size * (1. - 2. * t) + size * 0.04 * (t * 3.1).sin(), cy + size * (-0.42 + 0.86 * t))
    }));
    Some([line(-0.42)?, line(0.42)?])
}

/// Rounds the corners of a line given by a few points.
pub fn smooth(points: &[(i32, i32)]) -> Option<Stroke> {
    let mut line: Vec<Point> = points.iter().map(|p| (p.0 as f32, p.1 as f32)).collect();
    if line.len() > 2 && line.len() < 2048 {
        for _ in 0..2 {
            let mut next = vec![line[0]];
            for pair in line.windows(2) {
                let mix = |t: f32| (pair[0].0 + (pair[1].0 - pair[0].0) * t, pair[0].1 + (pair[1].1 - pair[0].1) * t);
                next.extend([mix(0.25), mix(0.75)]);
            }
            next.push(line[line.len() - 1]);
            line = next;
        }
    }
    Stroke::new(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pen_moves_evenly_and_ends_exactly_at_the_end() {
        let line = Stroke::new([(-50., 20.), (-50., 20.), (-49., 20.), (50., 20.)]).unwrap();
        assert_eq!(line.at(0.), (-50., 20.));
        assert!(line.at(0.5).0.abs() < 0.01);
        assert_eq!(line.at(1.), (50., 20.));
        assert!(Stroke::new([(5., 5.), (5., 5.)]).is_none() && Stroke::new([]).is_none());
        assert!(line.ink(0., 4.).is_none());
        let half = line.ink(0.5, 4.).unwrap().bounds();
        assert!(half.right() > -2. && half.right() < 3., "{half:?}");
    }

    #[test]
    fn a_loop_never_touches_what_it_circles_and_stays_close() {
        for (w, h) in [(18., 18.), (32., 32.), (120., 30.), (420., 24.), (900., 40.), (60., 300.), (700., 420.), (6., 6.)] {
            for x in [0., 137., 911.] {
                let pad = 11.;
                let stroke = loop_around(x, 200., x + w, 200. + h, pad).unwrap();
                for &(px, py) in &stroke.points {
                    let inside = px > x - 2. && px < x + w + 2. && py > 198. && py < 202. + h;
                    assert!(!inside, "{w}x{h} at {x}: ({px}, {py})");
                    let near = px > x - pad * 2. && px < x + w + pad * 2. && py > 200. - pad * 2. && py < 200. + h + pad * 2.;
                    assert!(near, "{w}x{h} at {x}: ({px}, {py})");
                }
            }
        }
    }

    #[test]
    fn an_arrow_points_exactly_at_its_target() {
        for to in [(300., 40.), (-80., 500.), (12., 9.)] {
            let [shaft, head] = arrow((0., 0.), to, 16.).unwrap();
            assert_eq!(shaft.at(1.), to);
            assert!(head.points.iter().any(|p| (p.0 - to.0).hypot(p.1 - to.1) < STEP));
        }
        assert!(arrow((5., 5.), (6., 5.), 16.).is_none());
    }
}
