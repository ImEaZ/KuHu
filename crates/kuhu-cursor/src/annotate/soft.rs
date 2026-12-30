//! Soft light and shadow around a shape.
use super::Rgb;
use tiny_skia::{FillRule, IntSize, Mask, Path, Pixmap, Transform};

/// Blurs the filled `path` over about `reach` pixels and paints it in one colour, below whatever
/// is drawn next. Works on a small copy, so its cost hardly grows with the reach.
pub fn halo(pixmap: &mut Pixmap, path: &Path, pose: Transform, reach: f32, (r, g, b): Rgb, alpha: f32) {
    let step = (reach / 3.).round().clamp(2., 6.);
    let Some(bounds) = path.bounds().transform(pose) else { return };
    // Whole steps from the corner of the picture, so a growing shape keeps its samples.
    let left = ((bounds.left() - reach * 1.3) / step).floor().max(-1.) as i32;
    let top = ((bounds.top() - reach * 1.3) / step).floor().max(-1.) as i32;
    let right = ((bounds.right() + reach * 1.3).min(pixmap.width() as f32) / step).ceil() as i32 + 2;
    let bottom = ((bounds.bottom() + reach * 1.3).min(pixmap.height() as f32) / step).ceil() as i32 + 2;
    let (cols, rows) = (right - left, bottom - top);
    if cols < 3 || rows < 3 || alpha <= 0. {
        return;
    }
    let Some(mut mask) = IntSize::from_wh(cols as u32, rows as u32).and_then(|s| Mask::new(s.width(), s.height())) else { return };
    let small = pose.post_scale(1. / step, 1. / step).post_translate(-left as f32, -top as f32);
    mask.fill_path(path, FillRule::Winding, true, small);
    let (cols, rows) = (cols as usize, rows as usize);
    let mut soft: Vec<f32> = mask.data().iter().map(|v| f32::from(*v)).collect();
    let radius = reach / step / 1.8;
    for _ in 0..2 {
        blur(&mut soft, cols, rows, radius);
    }
    let (w, h) = (pixmap.width() as i32, pixmap.height() as i32);
    let data = pixmap.data_mut();
    let step_px = step as i32;
    let color = [f32::from(r) / 255., f32::from(g) / 255., f32::from(b) / 255., 1.];
    for row in 0..rows - 1 {
        for col in 0..cols - 1 {
            let at = row * cols + col;
            let (a, b, c, d) = (soft[at], soft[at + 1], soft[at + cols], soft[at + cols + 1]);
            if a + b + c + d < 0.5 {
                continue;
            }
            // Samples are in the middle of their cell.
            let x0 = (col as i32 + left) * step_px + step_px / 2;
            let y0 = (row as i32 + top) * step_px + step_px / 2;
            for y in y0.max(0)..(y0 + step_px).min(h) {
                let v = (y - y0) as f32 / step;
                let (from, to) = (a + (c - a) * v, b + (d - b) * v);
                for x in x0.max(0)..(x0 + step_px).min(w) {
                    let u = (x - x0) as f32 / step;
                    let cover = (from + (to - from) * u) * alpha;
                    let keep = 1. - cover / 255.;
                    let pixel = &mut data[((y * w + x) * 4) as usize..][..4];
                    // Neighbouring pixels round differently, which hides the steps between shades.
                    let dither = ((x * 7 + y * 13) & 15) as f32 / 16.;
                    let mut out = [0u8; 4];
                    for i in 0..4 { out[i] = (cover * color[i] + f32::from(pixel[i]) * keep + dither) as u8; }
                    for i in 0..3 { out[i] = out[i].min(out[3]); }
                    pixel.copy_from_slice(&out);
                }
            }
        }
    }
}

/// A box blur in both directions. Its ends count partly, so any radius works.
fn blur(values: &mut [f32], cols: usize, rows: usize, radius: f32) {
    let whole = radius as usize;
    let part = radius - whole as f32;
    let scale = 1. / (2. * radius + 1.);
    let mut line = vec![0f32; cols.max(rows)];
    let mut pass = |start: usize, stride: usize, count: usize| {
        for i in 0..count { line[i] = values[start + i * stride]; }
        let at = |i: isize| if i < 0 || i >= count as isize { 0. } else { line[i as usize] };
        let mut sum: f32 = (0..=whole as isize).map(at).sum();
        for i in 0..count {
            let i = i as isize;
            let edges = at(i - whole as isize - 1) + at(i + whole as isize + 1);
            values[start + i as usize * stride] = (sum + edges * part) * scale;
            sum += at(i + whole as isize + 1) - at(i - whole as isize);
        }
    };
    for row in 0..rows { pass(row * cols, 1, cols); }
    for col in 0..cols { pass(col, cols, rows); }
}

#[test]
fn a_halo_fades_evenly_and_stays_near_its_shape() {
    let mut pixmap = Pixmap::new(200, 120).unwrap();
    let path = tiny_skia::PathBuilder::from_rect(tiny_skia::Rect::from_ltrb(60., 40., 140., 80.).unwrap());
    halo(&mut pixmap, &path, Transform::identity(), 12., (0, 0, 0), 0.5);
    let alpha = |x: u32| i32::from(pixmap.pixel(x, 60).unwrap().alpha());
    assert!(alpha(100) > 115 && alpha(20) == 0 && alpha(180) == 0, "{} {}", alpha(100), alpha(20));
    let edge: Vec<i32> = (38..100).map(alpha).collect();
    assert!(edge.windows(2).all(|p| p[1] >= p[0] - 1 && p[1] - p[0] < 14), "{edge:?}");
    // The same on both sides.
    assert!((alpha(52) - alpha(147)).abs() <= 6, "{} {}", alpha(52), alpha(147));
}
