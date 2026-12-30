use crate::annotate::Ink;
use crate::panel::{escape_down, next_frame, pump_messages, Panel};
use anyhow::Result;
use kuhu_core::SteeringHub;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};
const TIP: i32 = 40;

#[derive(Debug, Clone)]
pub struct CursorState {
    pub x: i32,
    pub y: i32,
    pub label: String,
    pub visible: bool,
}

enum CursorCmd {
    GlideTo {
        x: i32,
        y: i32,
        duration_ms: u64,
        ripple: bool,
    },
    Follow(i32, i32),
    Trace(Vec<Ink>),
    Hide,
    Shutdown,
}

/// Click-through agent pointer. Status text belongs in the notch.
#[derive(Clone)]
pub struct CursorAnimator {
    tx: mpsc::Sender<CursorCmd>,
    hub: SteeringHub,
}

impl CursorAnimator {
    pub fn start(hub: SteeringHub, human_override: bool) -> Result<Self> {
        let (tx, rx) = mpsc::channel::<CursorCmd>();

        let worker = hub.clone();
        std::thread::Builder::new()
            .name("kuhu-cursor-overlay".into())
            .spawn(move || {
                if let Err(e) = run_overlay_loop(rx, worker, human_override) {
                    tracing::warn!("Cursor overlay thread ended: {e:#}");
                }
            })?;

        Ok(Self { tx, hub })
    }

    /// Presentation runs independently. Never put animation on the input path.
    pub fn glide_to(
        &self,
        x: i32,
        y: i32,
        duration_ms: u64,
        _label: impl Into<String>,
        ripple: bool,
    ) -> bool {
        if self.hub.is_cancelled() || is_escape_pressed() {
            self.hub.request_cancel();
            return false;
        }
        let _ = self.tx.send(CursorCmd::GlideTo {
            x,
            y,
            duration_ms,
            ripple,
        });
        true
    }

    /// Track submitted gesture samples. The renderer coalesces them at frame rate.
    pub fn follow(&self, x: i32, y: i32) {
        let _ = self.tx.send(CursorCmd::Follow(x, y));
    }

    pub(crate) fn trace(&self, ink: Vec<Ink>) {
        let _ = self.tx.send(CursorCmd::Trace(ink));
    }

    pub fn hide(&self) {
        let _ = self.tx.send(CursorCmd::Hide);
    }

    pub fn shutdown(&self) {
        let _ = self.tx.send(CursorCmd::Shutdown);
    }
}

type Point = (f32, f32);

struct Motion {
    start: Instant,
    from: Point,
    to: Point,
    velocity: Point,
    duration: f32,
    ripple: bool,
    tracking: bool,
    initial_alpha: f32,
}

struct Sample {
    pos: Point,
    velocity: Point,
    pulse: f32,
    alpha: f32,
}

impl Motion {
    fn sample(&self, now: Instant) -> Sample {
        let ms = now.saturating_duration_since(self.start).as_secs_f32() * 1000.;
        let t = (ms / self.duration).min(1.);
        let (dx, dy) = (self.to.0 - self.from.0, self.to.1 - self.from.1);
        // Cubic Hermite interpolation carries momentum through a change of target.
        // The perpendicular offset and its slope both vanish at each end.
        let u = t * t * (3. - 2. * t);
        let du = 6. * t * (1. - t) / self.duration;
        let carry = t * (1. - t).powi(2) * self.duration;
        let dc = (1. - t) * (1. - 3. * t);
        let arc = if self.tracking {
            0.
        } else {
            16. * 0.07f32.min(42. / dx.hypot(dy).max(1.))
        };
        let bend = arc * t * t * (1. - t).powi(2);
        let db = 2. * arc * t * (1. - t) * (1. - 2. * t) / self.duration;
        let (vx, vy) = self.velocity;
        let arrival = ms - self.duration;
        let fade_in = self.initial_alpha + (1. - self.initial_alpha) * (ms / 65.).min(1.);
        Sample {
            pos: (
                self.from.0 + dx * u + vx * carry - dy * bend,
                self.from.1 + dy * u + vy * carry + dx * bend,
            ),
            velocity: (dx * du + vx * dc - dy * db, dy * du + vy * dc + dx * db),
            pulse: if self.ripple {
                (arrival / 310.).clamp(0., 1.)
            } else {
                0.
            },
            alpha: fade_in * ((630. - arrival) / 175.).clamp(0., 1.),
        }
    }
}

/// Follows the tip of the pen while marks are drawn.
struct Trace {
    inks: Vec<Ink>,
    /// The pointer flies in from here while the pen is already moving.
    from: Point,
    velocity: Point,
    since: Instant,
    ms: f32,
    initial_alpha: f32,
}

impl Trace {
    fn pen(&self, now: Instant) -> Point {
        let next = self.inks.partition_point(|ink| now >= ink.start);
        let Some(ink) = next.checked_sub(1).map(|i| &self.inks[i]) else { return self.inks[0].tip(now) };
        let tip = ink.tip(now);
        // The pen is lifted and goes on to the next mark.
        let Some(after) = self.inks.get(next).filter(|_| now > ink.end()) else { return tip };
        let (gone, whole) = ((now - ink.end()).as_secs_f32(), after.start.saturating_duration_since(ink.end()).as_secs_f32());
        between(tip, after.tip(after.start), (gone / whole.max(0.001)).min(1.))
    }

    fn position(&self, now: Instant) -> Point {
        let t = (now.saturating_duration_since(self.since).as_secs_f32() * 1000. / self.ms).min(1.);
        let (x, y) = between(self.from, self.pen(now), t);
        let carry = t * (1. - t).powi(2) * self.ms;
        (x + self.velocity.0 * carry, y + self.velocity.1 * carry)
    }

    fn sample(&self, now: Instant) -> Sample {
        const BACK: Duration = Duration::from_millis(5);
        let pos = self.position(now);
        let before = now.checked_sub(BACK).map_or(pos, |then| self.position(then.max(self.since)));
        let rested = self.inks.last().map_or(0., |ink| now.saturating_duration_since(ink.end()).as_secs_f32());
        let age = now.saturating_duration_since(self.since).as_secs_f32() * 1000.;
        let fade_in = self.initial_alpha + (1. - self.initial_alpha) * (age / 65.).min(1.);
        Sample {
            pos,
            velocity: ((pos.0 - before.0) / 5., (pos.1 - before.1) / 5.),
            pulse: 0.,
            alpha: fade_in * ((0.43 - rested) / 0.18).clamp(0., 1.),
        }
    }
}

/// The speed that a pointer keeps on its way to a new target. Limits the overshoot when an abrupt
/// reversal is very close to the old one.
fn kept(speed: Option<Point>, distance: f32, ms: f32) -> Point {
    let (vx, vy) = speed.unwrap_or_default();
    let gain = (distance * 1.6 / (ms * vx.hypot(vy)).max(0.001)).min(1.);
    (vx * gain, vy * gain)
}

fn between(a: Point, b: Point, t: f32) -> Point {
    let t = t * t * (3. - 2. * t);
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

/// How long the place where the pointer was last seen still means something to the user.
const KNOWN: Duration = Duration::from_secs(5);

/// Time-based presentation used by the live overlay and deterministic captures.
#[derive(Default)]
pub struct PointerMotion {
    motion: Option<Motion>,
    trace: Option<Trace>,
    last: Option<(Point, Instant)>,
}

impl PointerMotion {
    pub fn target(&mut self, now: Instant, x: i32, y: i32, ms: u64, ripple: bool) {
        self.retarget(now, (x as f32, y as f32), ms, ripple, false);
    }

    /// A pointer that nobody has seen for a while comes out of the user's own.
    fn come_from(&mut self, now: Instant, mouse: Option<(i32, i32)>) {
        let is_known = self.active() || self.last.is_some_and(|(_, at)| now.saturating_duration_since(at) < KNOWN);
        if let Some((x, y)) = mouse.filter(|_| !is_known) {
            self.last = Some(((x as f32, y as f32), now));
        }
    }

    /// Where the pointer is, or was a moment ago, and how visible it is.
    fn origin(&self, now: Instant, current: Option<&Sample>) -> (Option<Point>, f32) {
        let seen = current.filter(|s| s.alpha > 0.);
        let before = self.last.filter(|(_, at)| now.saturating_duration_since(*at) < KNOWN);
        (seen.map(|s| s.pos).or(before.map(|b| b.0)), seen.map_or(0., |s| s.alpha))
    }

    fn retarget(&mut self, now: Instant, to: Point, ms: u64, ripple: bool, tracking: bool) {
        let current = self.sample(now);
        self.trace = None;
        let (from, initial_alpha) = self.origin(now, current.as_ref());
        let from = from.unwrap_or(to);
        let distance = (to.0 - from.0).hypot(to.1 - from.1);
        let duration = if distance < 1. {
            1.
        } else if tracking {
            29.
        } else {
            let base = ms.clamp(75, 340) as f32;
            (base * (0.54 + distance.sqrt() / 47.).min(1.32)).clamp(62., 360.)
        };
        self.motion = Some(Motion {
            start: now,
            from,
            to,
            duration,
            ripple,
            tracking,
            velocity: kept(current.map(|s| s.velocity), distance, duration),
            initial_alpha,
        });
    }

    /// Joins a pen that is already drawing, wherever the pointer is now.
    pub fn trace(&mut self, now: Instant, inks: Vec<Ink>) {
        let Some(first) = inks.first() else { return };
        let to = first.tip(now);
        let current = self.sample(now);
        let (from, initial_alpha) = self.origin(now, current.as_ref());
        let from = from.unwrap_or(to);
        let distance = (to.0 - from.0).hypot(to.1 - from.1);
        let ms = (4. * distance.sqrt()).clamp(1., 190.);
        let velocity = kept(current.map(|s| s.velocity), distance, ms);
        self.motion = None;
        self.trace = Some(Trace { inks, from, velocity, since: now, ms, initial_alpha });
    }

    fn sample(&self, now: Instant) -> Option<Sample> {
        match &self.trace {
            Some(trace) => Some(trace.sample(now)),
            None => self.motion.as_ref().map(|m| m.sample(now)),
        }
    }

    fn active(&self) -> bool {
        self.motion.is_some() || self.trace.is_some()
    }

    pub fn hide(&mut self) {
        self.motion = None;
        self.trace = None;
    }

    pub fn frame(&mut self, now: Instant) -> Option<(i32, i32, Pixmap, f32)> {
        let since = self.trace.as_ref().map(|t| t.since).or(self.motion.as_ref().map(|m| m.start))?;
        let sample = self.sample(now)?;
        if sample.alpha == 0. && now > since {
            self.hide();
            return None;
        }
        self.last = Some((sample.pos, now));
        let frame = pointer_frame(sample.pulse, sample.velocity)?;
        Some((
            sample.pos.0.round() as i32 - TIP,
            sample.pos.1.round() as i32 - TIP,
            frame,
            sample.alpha,
        ))
    }
}

fn run_overlay_loop(
    rx: mpsc::Receiver<CursorCmd>,
    hub: SteeringHub,
    _human_override: bool,
) -> Result<()> {
    let panel = Panel::new("KuHuCursorOverlayClass", "KuHu Cursor")?;
    let mut pointer = PointerMotion::default();
    let mut visible = false;
    let mut pending = None;
    loop {
        pump_messages();
        let moving = pointer.active() || pending.is_some();
        let first = if moving {
            rx.try_recv().map_err(|e| e == mpsc::TryRecvError::Disconnected)
        } else {
            rx.recv_timeout(Duration::from_millis(100)).map_err(|e| e == mpsc::RecvTimeoutError::Disconnected)
        };
        if first.as_ref().is_err_and(|closed| *closed) {
            break;
        }
        let now = Instant::now();
        for cmd in first.into_iter().chain(rx.try_iter().take(256)) {
            match cmd {
                CursorCmd::Shutdown => return Ok(()),
                CursorCmd::Hide => {
                    pointer.hide();
                    pending = None;
                }
                CursorCmd::GlideTo { x, y, duration_ms, ripple } => {
                    pointer.come_from(now, crate::input::cursor_pos());
                    pointer.target(now, x, y, duration_ms, ripple);
                    pending = None;
                }
                CursorCmd::Trace(inks) => {
                    pointer.come_from(now, crate::input::cursor_pos());
                    pointer.trace(now, inks);
                    pending = None;
                }
                CursorCmd::Follow(x, y) => pending = Some((x as f32, y as f32)),
            }
        }
        if visible && is_escape_pressed() {
            hub.request_cancel();
        }
        if hub.is_cancelled() {
            pointer = PointerMotion::default();
            pending = None;
        }
        if let Some(target) = pending.take() {
            pointer.retarget(now, target, 0, false, true);
        }
        if let Some((x, y, frame, alpha)) = pointer.frame(now) {
            panel.present(x, y, &frame, alpha);
            if !visible {
                panel.raise();
                panel.set_visible(true);
                visible = true;
            }
            next_frame();
        } else if visible {
            panel.set_visible(false);
            visible = false;
        }
    }
    Ok(())
}

#[test]
fn glide_reaches_target_before_pulse_and_fades_even_without_hide() {
    let start = Instant::now();
    let m = Motion {
        start,
        from: (10., 20.),
        to: (-600., 90.),
        duration: 180.,
        ripple: true,
        tracking: false,
        velocity: (0., 0.),
        initial_alpha: 1.,
    };
    assert_eq!(m.sample(start).pos, m.from);
    assert_eq!(m.sample(start + Duration::from_millis(180)).pos, m.to);
    assert!(m.sample(start + Duration::from_millis(250)).pulse > 0.);
    assert_eq!(m.sample(start + Duration::from_millis(1100)).alpha, 0.);
}

/// The hot spot stays at the center of the overlay even during a press or a turn.
fn pointer_frame(pulse: f32, velocity: (f32, f32)) -> Option<Pixmap> {
    let mut frame = Pixmap::new((TIP * 2) as u32, (TIP * 2) as u32)?;
    let (x, y) = (TIP as f32, TIP as f32);
    let mut paint = Paint::default();
    if pulse > 0. && pulse < 1. {
        let radius = 5. + 29. * (1. - (1. - pulse).powi(2));
        let circle = PathBuilder::from_circle(x, y, radius)?;
        let fade = (1. - pulse).powi(2);
        paint.set_color_rgba8(70, 130, 255, (75. * fade) as u8);
        frame.fill_path(
            &circle,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        for (width, color) in [(4., (40, 90, 220, 125.)), (1.9, (176, 215, 255, 255.))] {
            paint.set_color_rgba8(color.0, color.1, color.2, (color.3 * fade) as u8);
            frame.stroke_path(
                &circle,
                &paint,
                &Stroke {
                    width,
                    ..Default::default()
                },
                Transform::identity(),
                None,
            );
        }
    }

    // Rounded KuHu silhouette, tilted very slightly into the direction of travel.
    let mut body = PathBuilder::new();
    body.move_to(0., 0.);
    body.cubic_to(-1.8, -1.2, -3., -0.3, -5., 1.4);
    body.line_to(-21., 15.4);
    body.cubic_to(-23.1, 17.3, -22., 19.7, -19., 19.5);
    body.line_to(-11.8, 19.);
    body.quad_to(-10.4, 18.9, -9.7, 20.2);
    body.line_to(-6., 27.2);
    body.cubic_to(-4.8, 29.7, -2., 29.3, -1.6, 26.4);
    body.line_to(0.9, 3.);
    body.quad_to(1.1, 0.8, 0., 0.);
    let path = body.finish()?;
    let press = (pulse * 2.6).min(1.) * std::f32::consts::PI;
    let scale = 1. - 0.13 * press.sin();
    let angle = (velocity.0 * 0.035).clamp(-0.16, 0.16);
    let (s, c) = angle.sin_cos();
    let pose = Transform::from_row(scale * c, scale * s, -scale * s, scale * c, x, y);
    // The fill covers the inner half of the stroke, leaving a fine edge on light surfaces.
    paint.set_color_rgba8(0, 0, 0, 144);
    frame.stroke_path(
        &path,
        &paint,
        &Stroke {
            width: 1.5,
            ..Default::default()
        },
        pose,
        None,
    );
    paint.shader = tiny_skia::LinearGradient::new(
        tiny_skia::Point::from_xy(-4., 0.),
        tiny_skia::Point::from_xy(-8., 28.),
        vec![
            tiny_skia::GradientStop::new(0., Color::from_rgba8(159, 202, 255, 255)),
            tiny_skia::GradientStop::new(0.55, Color::from_rgba8(70, 132, 255, 255)),
            tiny_skia::GradientStop::new(1., Color::from_rgba8(52, 91, 244, 255)),
        ],
        tiny_skia::SpreadMode::Pad,
        Transform::identity(),
    )?;
    frame.fill_path(&path, &paint, FillRule::Winding, pose, None);
    paint.set_color_rgba8(9, 18, 40, 250);
    for x in [-7.1, -3.55] {
        let mut eye = PathBuilder::new();
        eye.move_to(x, 8.4);
        eye.line_to(x, 10.8);
        let stroke = Stroke {
            width: 2.15,
            line_cap: tiny_skia::LineCap::Round,
            ..Default::default()
        };
        frame.stroke_path(&eye.finish()?, &paint, &stroke, pose, None);
    }
    Some(frame)
}

fn is_escape_pressed() -> bool {
    !crate::input::is_synthetic_escape_active() && escape_down()
}

#[test]
fn pointer_preserves_position_and_momentum_when_redirected() {
    let mut p = PointerMotion::default();
    let start = Instant::now();
    p.target(start, 50, 80, 180, true);
    assert_eq!(p.motion.as_ref().unwrap().from, (50., 80.));
    let at = |ms| start + Duration::from_millis(ms);
    p.target(at(100), 320, 200, 180, false);
    let before = p.motion.as_ref().unwrap().sample(at(155));
    p.target(at(155), -730, 400, 180, true);
    let after = p.motion.as_ref().unwrap().sample(at(155));
    assert_eq!(before.pos, after.pos);
    assert_eq!(before.velocity, after.velocity);
    assert!(p.frame(at(540)).is_some());
    assert!(p.frame(at(1500)).is_none());
    p.target(at(1700), 240, 200, 100, false);
    assert_eq!(p.motion.as_ref().unwrap().from, (-730., 400.));
    p.hide();
    assert!(p.frame(at(1800)).is_none());
    p.target(at(9000), 80, 40, 0, false);
    assert_eq!(p.motion.as_ref().unwrap().from, (80., 40.));
}

#[test]
fn a_pointer_not_seen_for_a_while_comes_out_of_the_mouse() {
    let mut p = PointerMotion::default();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    p.come_from(start, Some((900, 700)));
    p.target(start, 200, 100, 180, false);
    assert_eq!(p.motion.as_ref().unwrap().from, (900., 700.));
    assert!(p.frame(at(100)).is_some());
    // It is still there, and a moment later the user remembers where it was.
    for ms in [150, 3000] {
        p.come_from(at(ms), Some((5, 5)));
        assert_ne!(p.last.unwrap().0, (5., 5.));
        p.frame(at(ms));
    }
    p.come_from(at(9000), Some((5, 5)));
    assert_eq!(p.last.unwrap().0, (5., 5.));
}

#[test]
fn the_pointer_joins_the_pen_and_goes_on_to_the_next_mark() {
    use crate::annotate::{AnnotationItem, Scene};
    let line = |x| AnnotationItem::Line { points: vec![(x, 50), (x + 100, 50)], color: None, width: None };
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let mut scene = Scene::new(Pixmap::new(900, 300).unwrap());
    let mut inks = scene.add(line(0).into(), start);
    let (ended, second) = (inks[0].end(), inks[0].end() + Duration::from_millis(80));
    inks.extend(scene.add(line(500).into(), second));
    let end = inks[1].end();
    let mut pointer = PointerMotion::default();
    pointer.target(at(0), 300, 200, 100, false);
    assert!(pointer.frame(at(1)).is_some());
    pointer.trace(at(1), inks);
    let position = |now| pointer.sample(now).unwrap().pos;
    assert!((position(at(1)).0 - 300.).abs() < 2., "it starts where it was");
    assert_eq!(position(ended), (100., 50.), "then it is on the pen");
    let between = position(ended + Duration::from_millis(40));
    assert!(between.0 > 100. && between.0 < 500.);
    assert_eq!(position(end), (600., 50.));
    // Between marks only the pointer moves. No line joins them.
    let (x, _, picture) = scene.frame(ended + Duration::from_millis(40)).unwrap();
    let gap = (300 - x) as u32;
    assert!((0..picture.height()).all(|y| picture.pixel(gap, y).unwrap().alpha() == 0));
    pointer.hide();
    assert!(pointer.frame(end).is_none());
}

#[test]
fn a_pointer_in_flight_joins_the_pen_without_slowing_down_first() {
    use crate::annotate::{AnnotationItem, Scene};
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let line = AnnotationItem::Line { points: vec![(760, 80), (860, 80)], color: None, width: None };
    let mut pointer = PointerMotion::default();
    pointer.come_from(start, Some((0, 700)));
    pointer.target(start, 800, 100, 180, false);
    let speed = |s: Sample| s.velocity.0.hypot(s.velocity.1);
    let before = speed(pointer.sample(at(110)).unwrap());
    let inks = Scene::new(Pixmap::new(900, 300).unwrap()).add(line.into(), at(110));
    pointer.trace(at(110), inks);
    let after = speed(pointer.sample(at(116)).unwrap());
    assert!(before > 3. && (after / before - 1.).abs() < 0.2, "{before} px/ms, then {after}");
    // It gets there without going past the pen by more than a little.
    assert!((110..400).all(|ms| pointer.sample(at(ms)).is_none_or(|s| s.pos.0 < 880.)));
}
