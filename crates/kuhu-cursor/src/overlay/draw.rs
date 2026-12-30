//! How the pointer, the trail behind it and the place it clicks look.
use crate::annotate::soft::halo;
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, Shader, SpreadMode, Stroke, Transform,
};

pub type Point = (f32, f32);
type Rgba = (u8, u8, u8, u8);

/// The outline below is drawn this many times larger, in points.
const SIZE: f32 = 1.9;
/// Fits the pointer around its tip in any pose, with its shadow.
pub const ROOM: f32 = 66.;
/// The longest trail, in points.
const TRAIL: f32 = 420.;
/// Half the width of the trail where it meets the pointer.
const TRAIL_WIDTH: f32 = 7.;
/// From the tip to the middle of the body, where the trail begins.
const BODY: Point = (18., 18.);
/// Fits the widest ring of a click around its middle.
const CLICK_ROOM: f32 = 62.;

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn faded((r, g, b, a): Rgba, by: f32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(r, g, b, (f32::from(a) * by.clamp(0., 1.)) as u8);
    paint
}

/// The pointer with its tip in the middle of the picture.
pub fn pointer(press: f32, velocity: Point, unit: f32) -> Option<Pixmap> {
    let half = (ROOM * unit).ceil();
    let mut frame = Pixmap::new(half as u32 * 2, half as u32 * 2)?;
    draw_body(&mut frame, (half, half), press, velocity, unit)?;
    Some(frame)
}

/// The trail of a pointer whose tip is at `at`, with the left and top of the picture. `past` holds
/// where it was before, newest first, each with its age from 0 to 1.
pub fn trail(at: Point, past: &[(Point, f32)], unit: f32) -> Option<(i32, i32, Pixmap)> {
    let line = trail_line(at, past, unit);
    let wide = (TRAIL_WIDTH + 2.) * unit;
    let first = line.first()?.0;
    let (mut left, mut top, mut right, mut bottom) = (first.0, first.1, first.0, first.1);
    for &((x, y), _) in &line {
        (left, top) = (left.min(x), top.min(y));
        (right, bottom) = (right.max(x), bottom.max(y));
    }
    if line.len() < 3 || (right - left).hypot(bottom - top) < 6. * unit {
        return None;
    }
    let (left, top) = ((left - wide).floor(), (top - wide).floor());
    // Steps, so that the window behind it keeps its size for several frames.
    let size = |length: f32| (((length + wide) / 96.).ceil() * 96.) as u32;
    let mut frame = Pixmap::new(size(right - left), size(bottom - top))?;
    draw_trail(&mut frame, &line, (left, top), unit);
    Some((left as i32, top as i32, frame))
}

/// The middle of the trail with what is left of its width at each place, from 1 to 0.
fn trail_line(at: Point, trail: &[(Point, f32)], unit: f32) -> Vec<(Point, f32)> {
    let mut line: Vec<(Point, f32)> = Vec::with_capacity(trail.len() + 1);
    let body = |p: Point| (p.0 + BODY.0 * unit, p.1 + BODY.1 * unit);
    line.push((body(at), 1.));
    let mut length = 0.;
    for &(p, age) in trail {
        let (p, before) = (body(p), line[line.len() - 1].0);
        let step = (p.0 - before.0).hypot(p.1 - before.1);
        if step < 2. * unit {
            continue;
        }
        let whole = TRAIL * unit;
        if length + step >= whole {
            let t = (whole - length) / step;
            line.push(((mix(before.0, p.0, t), mix(before.1, p.1, t)), 0.));
            break;
        }
        length += step;
        line.push((p, (1. - age).min(1. - length / whole).max(0.)));
    }
    line
}

fn draw_trail(frame: &mut Pixmap, line: &[(Point, f32)], origin: Point, unit: f32) {
    let (Some(first), Some(last)) = (line.first(), line.last()) else { return };
    let gone = |p: Point| (p.0 - origin.0, p.1 - origin.1);
    let (head, tail) = (gone(first.0), gone(last.0));
    for (width, colour) in [(TRAIL_WIDTH, (44, 98, 255, 205)), (TRAIL_WIDTH * 0.4, (190, 220, 255, 235))] {
        let edge = |i: usize, side: f32| {
            let (a, b) = (line[i.saturating_sub(1)].0, line[(i + 1).min(line.len() - 1)].0);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let reach = side * width * unit * line[i].1 / dx.hypot(dy).max(0.001);
            let p = gone(line[i].0);
            (p.0 - dy * reach, p.1 + dx * reach)
        };
        let mut shape = PathBuilder::new();
        let start = edge(0, 1.);
        shape.move_to(start.0, start.1);
        let there = (1..line.len()).map(|i| edge(i, 1.));
        for (x, y) in there.chain((0..line.len()).rev().map(|i| edge(i, -1.))) {
            shape.line_to(x, y);
        }
        shape.close();
        let (r, g, b, a) = colour;
        let stops = [(0., a), (0.45, a / 2), (1., 0)];
        let shader = gradient(head, tail, stops.map(|(at, a)| (at, (r, g, b, a))));
        if let (Some(path), Some(shader)) = (shape.finish(), shader) {
            let paint = Paint { shader, ..Default::default() };
            frame.fill_path(&path, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }
}

fn gradient<const N: usize>(from: Point, to: Point, stops: [(f32, Rgba); N]) -> Option<Shader<'static>> {
    let stops = stops.map(|(at, (r, g, b, a))| GradientStop::new(at, Color::from_rgba8(r, g, b, a))).to_vec();
    LinearGradient::new(from.into(), to.into(), stops, SpreadMode::Pad, Transform::identity())
}

/// A plain arrow with its tip at the origin, the same on both sides of its diagonal.
fn arrow() -> Option<Path> {
    // Each corner with how much of it is rounded off.
    const CORNERS: [(Point, f32); 4] = [((0., 0.), 1.6), ((22.4, 8.3), 2.6), ((12.1, 12.1), 1.8), ((8.3, 22.4), 2.6)];
    let mut path = PathBuilder::new();
    for (i, &(corner, round)) in CORNERS.iter().enumerate() {
        let toward = |other: Point| {
            let (dx, dy) = (other.0 - corner.0, other.1 - corner.1);
            let part = round / dx.hypot(dy);
            (corner.0 + dx * part, corner.1 + dy * part)
        };
        let (from, to) = (toward(CORNERS[(i + 3) % 4].0), toward(CORNERS[(i + 1) % 4].0));
        if i == 0 { path.move_to(from.0, from.1) } else { path.line_to(from.0, from.1) }
        path.quad_to(corner.0, corner.1, to.0, to.1);
    }
    path.close();
    path.finish()
}

/// The tip stays in place during a press or a turn.
fn draw_body(frame: &mut Pixmap, (x, y): Point, press: f32, velocity: Point, unit: f32) -> Option<()> {
    let path = arrow()?;
    let scale = SIZE * unit * (1. - 0.2 * press);
    // Tilted slightly into the direction of travel.
    let (s, c) = (velocity.0 * 0.03).clamp(-0.18, 0.18).sin_cos();
    let pose = Transform::from_row(scale * c, scale * s, -scale * s, scale * c, x, y);
    halo(frame, &path, pose.post_translate(0., 3. * unit), 9. * unit, (0, 0, 0), 0.42);
    // A white edge with a fine dark one around it shows on any screen.
    let round = |width: f32| Stroke { width, line_join: tiny_skia::LineJoin::Round, ..Default::default() };
    frame.stroke_path(&path, &faded((10, 22, 60, 130), 1.), &round(4.2), pose, None);
    frame.stroke_path(&path, &faded((255, 255, 255, 255), 1.), &round(2.9), pose, None);
    let shader = gradient(
        (1., 1.),
        (16., 16.),
        [(0., (96, 168, 255, 255)), (0.5, (52, 116, 255, 255)), (1., (38, 78, 240, 255))],
    )?;
    frame.fill_path(&path, &Paint { shader, ..Default::default() }, FillRule::Winding, pose, None);
    Some(())
}

/// Marks the place of a click, in the middle of the picture. `aim` runs from 0 to 1 while the
/// pointer is on its way, and `pulse` from 0 to 1 once it has clicked.
pub fn click(aim: f32, pulse: f32, unit: f32) -> Option<Pixmap> {
    let half = (CLICK_ROOM * unit).ceil();
    let mut frame = Pixmap::new(half as u32 * 2, half as u32 * 2)?;
    let mut ring = |radius: f32, width: f32, alpha: f32| {
        let Some(circle) = PathBuilder::from_circle(half, half, radius * unit) else { return };
        for (wider, colour) in [(3., (12, 32, 110, 120)), (0., (92, 158, 255, 255))] {
            let stroke = Stroke { width: (width + wider) * unit, ..Default::default() };
            frame.stroke_path(&circle, &faded(colour, alpha), &stroke, Transform::identity(), None);
        }
    };
    if pulse <= 0. {
        // Closes in on the place that is about to be clicked.
        let near = 1. - (1. - aim).powi(2);
        ring(mix(46., 14., near), 3., (aim * 4.).min(1.));
        return Some(frame);
    }
    let out = |t: f32| 1. - (1. - t.clamp(0., 1.)).powi(3);
    for (late, from, to) in [(0.16, 8., 56.), (0., 14., 40.)] {
        let t = ((pulse - late) / (1. - late)).clamp(0., 1.);
        if t > 0. {
            ring(mix(from, to, out(t)), mix(4.5, 1.5, t), (1. - t).powf(1.3));
        }
    }
    let flash = PathBuilder::from_circle(half, half, mix(12., 26., out(pulse * 2.)) * unit)?;
    frame.fill_path(&flash, &faded((92, 158, 255, 170), 1. - pulse * 1.8), FillRule::Winding, Transform::identity(), None);
    Some(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trail_is_short_and_ends_in_a_point() {
        let past: Vec<(Point, f32)> = (1..40).map(|i| ((1000. - 60. * i as f32, 300.), i as f32 / 40.)).collect();
        let line = trail_line((1000., 300.), &past, 1.);
        let (first, last) = (line[0], line[line.len() - 1]);
        assert!((first.0.0 - last.0.0 - TRAIL).abs() < 1. && last.1 == 0.);
        assert!(line.windows(2).all(|w| w[1].1 < w[0].1));
        let (left, top, picture) = trail((1000., 300.), &past, 1.).unwrap();
        assert!(left >= 1000 - TRAIL as i32 - 30 && picture.width() < 620 && picture.height() < 200);
        let solid = |x: i32| picture.pixel((x - left) as u32, (318 - top) as u32).unwrap().alpha();
        assert!(solid(960) > solid(800) && solid(800) > 10);
        assert!(trail((10., 10.), &past[..0], 1.).is_none(), "a pointer that stands still leaves none");
    }

    #[test]
    fn a_click_closes_in_and_then_spreads() {
        let reach = |picture: Pixmap| {
            let half = picture.width() / 2;
            (0..half).rev().find(|d| picture.pixel(half + d, half).unwrap().alpha() > 12).unwrap_or(0)
        };
        let aim = [0.1, 0.5, 1.].map(|t| reach(click(t, 0., 1.).unwrap()));
        assert!(aim[0] > aim[1] && aim[1] > aim[2], "{aim:?}");
        let pulse = [0.05, 0.3, 0.8].map(|t| reach(click(1., t, 1.).unwrap()));
        assert!(pulse[0] < pulse[1] && pulse[1] < pulse[2], "{pulse:?}");
        assert!(pulse[2] * 2 > click(1., 0.5, 1.5).unwrap().width() / 2, "it grows with the display");
    }
}
