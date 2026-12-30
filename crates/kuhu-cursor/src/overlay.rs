mod draw;

use crate::annotate::Ink;
use crate::panel::{Panel, escape_down, next_frame, pump_messages, scale_at};
use anyhow::Result;
use kuhu_core::SteeringHub;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use tokio::sync::watch;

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
        flight: u64,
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
    /// Number of the newest flight that was asked for.
    asked: Arc<AtomicU64>,
    /// Number of the newest flight that is over.
    over: watch::Receiver<u64>,
}

impl CursorAnimator {
    pub fn start(hub: SteeringHub, human_override: bool) -> Result<Self> {
        let (tx, rx) = mpsc::channel::<CursorCmd>();
        let (landed, over) = watch::channel(0);

        let worker = hub.clone();
        std::thread::Builder::new()
            .name("kuhu-cursor-overlay".into())
            .spawn(move || {
                if let Err(e) = run_overlay_loop(rx, worker, landed, human_override) {
                    tracing::warn!("Cursor overlay thread ended: {e:#}");
                }
            })?;

        Ok(Self { tx, hub, asked: Arc::default(), over })
    }

    /// Starts a flight and returns at once. Input that should look as if the pointer made it can
    /// wait in `landed`. `ripple` marks the place as clicked when the pointer gets there.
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
            flight: self.asked.fetch_add(1, Ordering::Relaxed) + 1,
        });
        true
    }

    /// Waits until the pointer has reached its newest target, but no longer than `limit`.
    /// Returns whether to go on, which is not the case once the user has cancelled.
    pub async fn landed(&self, limit: Duration) -> bool {
        let flight = self.asked.load(Ordering::Relaxed);
        let mut over = self.over.clone();
        let _ = tokio::time::timeout(limit, over.wait_for(|n| *n >= flight)).await;
        !self.hub.is_cancelled()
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

type Point = draw::Point;

/// How long the pointer stays where it has clicked, and anywhere else, in milliseconds.
const STAY: (f32, f32) = (1300., 630.);
/// How long the rings of a click spread, in milliseconds.
const CLICK: f32 = 640.;
/// How long the pointer is pressed down.
const PRESS: f32 = 190.;
/// How far back in time the trail reaches, in seconds.
const TRAIL: f32 = 0.19;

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
    /// How far the pointer is pressed down, from 0 to 1.
    press: f32,
    alpha: f32,
}

/// Marks a place that the pointer is about to click or has just clicked.
struct Click {
    at: Point,
    from: Instant,
    /// When the pointer gets there.
    lands: Instant,
    unit: f32,
}

impl Click {
    fn frame(&self, now: Instant) -> Option<(i32, i32, Pixmap, f32)> {
        let whole = (self.lands - self.from).as_secs_f32().max(0.001);
        let aim = (now.saturating_duration_since(self.from).as_secs_f32() / whole).min(1.);
        let pulse = now.saturating_duration_since(self.lands).as_secs_f32() * 1000. / CLICK;
        let picture = draw::click(aim, pulse, self.unit)?;
        let corner = |v: f32| v.round() as i32 - picture.width() as i32 / 2;
        Some((corner(self.at.0), corner(self.at.1), picture, 1.))
    }

    fn is_over(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.lands).as_secs_f32() * 1000. >= CLICK
    }
}

impl Motion {
    fn lands(&self) -> Instant {
        self.start + Duration::from_secs_f32(self.duration / 1000.)
    }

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
            press: if self.ripple {
                ((arrival / PRESS).clamp(0., 1.) * std::f32::consts::PI).sin()
            } else {
                0.
            },
            alpha: fade_in * ((if self.ripple { STAY.0 } else { STAY.1 } - arrival) / 200.).clamp(0., 1.),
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
            press: 0.,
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
    /// Where the pointer was in the last moments, newest first.
    past: VecDeque<(Point, Instant)>,
    clicks: Vec<Click>,
    /// Screen units in a point, or 0 before that is known.
    unit: f32,
}

impl PointerMotion {
    pub fn target(&mut self, now: Instant, x: i32, y: i32, ms: u64, ripple: bool) {
        self.retarget(now, (x as f32, y as f32), ms, ripple, false);
    }

    fn unit(&self) -> f32 {
        if self.unit > 0. { self.unit } else { 1. }
    }

    /// Whether the newest flight has reached its target, or was given up.
    fn has_landed(&self, now: Instant) -> bool {
        self.motion.as_ref().is_none_or(|m| now >= m.lands())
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
        let unit = self.unit();
        // The input itself doesn't wait for a pointer that is late, so an earlier place has been
        // clicked by now even if the pointer turns away before it gets there.
        for click in self.clicks.iter_mut().filter(|c| c.lands > now) {
            click.lands = now;
        }
        // A flight that already goes there only has to end with a click.
        if let Some(motion) = self.motion.as_mut().filter(|m| m.to == to && !m.tracking && !tracking && now < m.lands()) {
            motion.ripple |= ripple;
            if ripple {
                self.clicks.push(Click { at: to, from: now, lands: motion.lands(), unit });
            }
            return;
        }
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
            // Long enough to follow with the eyes, even when the caller is in a hurry.
            let brisk = 115. + 5. * (distance / unit).sqrt();
            (brisk * (1. + ms.min(400) as f32 / 700.)).clamp(130., 460.)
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
        if ripple {
            let lands = now + Duration::from_secs_f32(duration / 1000.);
            self.clicks.push(Click { at: to, from: now, lands, unit });
        }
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
        self.past.clear();
        self.clicks.clear();
    }

    pub fn frame(&mut self, now: Instant) -> Option<(i32, i32, Pixmap, f32)> {
        let since = self.trace.as_ref().map(|t| t.since).or(self.motion.as_ref().map(|m| m.start))?;
        let sample = self.sample(now)?;
        if sample.alpha == 0. && now > since {
            self.motion = None;
            self.trace = None;
            self.past.clear();
            return None;
        }
        self.last = Some((sample.pos, now));
        self.past.push_front((sample.pos, now));
        self.past.retain(|(_, at)| now.saturating_duration_since(*at).as_secs_f32() < TRAIL);
        let frame = draw::pointer(sample.press, sample.velocity, self.unit())?;
        let corner = |v: f32| v.round() as i32 - frame.width() as i32 / 2;
        Some((corner(sample.pos.0), corner(sample.pos.1), frame, sample.alpha))
    }

    /// The trail behind the pointer of the last frame. A pen leaves its own.
    pub fn trail(&self, now: Instant) -> Option<(i32, i32, Pixmap, f32)> {
        let sample = self.sample(now).filter(|_| self.trace.is_none())?;
        let age = |at: Instant| now.saturating_duration_since(at).as_secs_f32() / TRAIL;
        let past: Vec<_> = self.past.iter().skip(1).map(|(p, at)| (*p, age(*at))).collect();
        let (x, y, picture) = draw::trail(sample.pos, &past, self.unit())?;
        Some((x, y, picture, sample.alpha))
    }

    /// Rings around the places it clicks, oldest first. They belong below the pointer.
    pub fn clicks(&mut self, now: Instant) -> Vec<(i32, i32, Pixmap, f32)> {
        self.clicks.retain(|c| !c.is_over(now));
        self.clicks.iter().filter_map(|c| c.frame(now)).collect()
    }
}

/// A panel that is only on the screen while it has a picture.
struct Layer {
    panel: Panel,
    visible: bool,
}

impl Layer {
    fn new(class: &str, title: &str) -> Result<Self> {
        Ok(Self { panel: Panel::new(class, title)?, visible: false })
    }

    /// Returns whether it has just appeared.
    fn show(&mut self, picture: Option<(i32, i32, Pixmap, f32)>) -> bool {
        let before = self.visible;
        self.visible = picture.is_some();
        if let Some((x, y, frame, alpha)) = picture {
            self.panel.present(x, y, &frame, alpha);
        }
        if self.visible != before {
            if self.visible { self.panel.raise(); }
            self.panel.set_visible(self.visible);
        }
        self.visible && !before
    }
}

/// How many clicks can be marked at the same time.
const MARKS: usize = 4;

fn run_overlay_loop(
    rx: mpsc::Receiver<CursorCmd>,
    hub: SteeringHub,
    landed: watch::Sender<u64>,
    _human_override: bool,
) -> Result<()> {
    let marks = (0..MARKS).map(|_| Layer::new("KuHuClickMarkClass", "KuHu Click"));
    let mut marks = marks.collect::<Result<Vec<_>>>()?;
    let mut tail = Layer::new("KuHuCursorTrailClass", "KuHu Cursor Trail")?;
    let mut tip = Layer::new("KuHuCursorOverlayClass", "KuHu Cursor")?;
    let mut pointer = PointerMotion::default();
    let mut pending = None;
    let mut flight = 0;
    loop {
        pump_messages();
        let moving = pointer.active() || !pointer.clicks.is_empty() || pending.is_some();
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
                CursorCmd::GlideTo { x, y, duration_ms, ripple, flight: number } => {
                    pointer.come_from(now, crate::input::cursor_pos());
                    pointer.unit = scale_at(x, y);
                    pointer.target(now, x, y, duration_ms, ripple);
                    pending = None;
                    flight = number;
                }
                CursorCmd::Trace(inks) => {
                    pointer.come_from(now, crate::input::cursor_pos());
                    pointer.trace(now, inks);
                    pending = None;
                }
                CursorCmd::Follow(x, y) => pending = Some((x as f32, y as f32)),
            }
        }
        if tip.visible && is_escape_pressed() {
            hub.request_cancel();
        }
        if hub.is_cancelled() {
            pointer = PointerMotion::default();
            pending = None;
        }
        if let Some(target) = pending.take() {
            pointer.retarget(now, target, 0, false, true);
        }
        let picture = pointer.frame(now);
        let is_visible = picture.is_some();
        let mut under = tail.show(pointer.trail(now));
        let clicks = pointer.clicks(now);
        let mut newest = clicks.into_iter().rev();
        for mark in &mut marks {
            under |= mark.show(newest.next());
        }
        let appeared = tip.show(picture);
        if under && is_visible && !appeared {
            tip.panel.raise();
        }
        if *landed.borrow() < flight && pointer.has_landed(now) {
            landed.send_replace(flight);
        }
        if is_visible || !pointer.clicks.is_empty() {
            next_frame();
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
    assert!(m.sample(start + Duration::from_millis(250)).press > 0.);
    assert_eq!(m.sample(start + Duration::from_millis(1100)).alpha, 1., "it stays where it clicked");
    assert_eq!(m.sample(start + Duration::from_millis(1500)).alpha, 0.);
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
    assert!(p.frame(at(2100)).is_none());
    p.target(at(2300), 240, 200, 100, false);
    assert_eq!(p.motion.as_ref().unwrap().from, (-730., 400.));
    p.hide();
    assert!(p.frame(at(2400)).is_none());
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
    assert!(before > 3. && (after / before - 1.).abs() < 0.25, "{before} px/ms, then {after}");
    // It gets there without going past the pen by more than a little.
    assert!((110..400).all(|ms| pointer.sample(at(ms)).is_none_or(|s| s.pos.0 < 880.)));
}

#[test]
fn every_clicked_place_is_marked_even_when_the_next_one_comes_first() {
    let mut p = PointerMotion::default();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    p.come_from(start, Some((0, 0)));
    p.target(start, 900, 0, 0, true);
    assert!(!p.has_landed(at(120)) && p.has_landed(at(400)), "the flight can be seen, but not for long");
    p.target(at(60), 300, 500, 0, true);
    p.target(at(120), 100, 100, 0, true);
    let middles = |frames: Vec<(i32, i32, Pixmap, f32)>| -> Vec<(i32, i32)> {
        frames.iter().map(|(x, y, p, _)| (x + p.width() as i32 / 2, y + p.height() as i32 / 2)).collect()
    };
    assert_eq!(middles(p.clicks(at(130))), [(900, 0), (300, 500), (100, 100)]);
    assert_eq!(middles(p.clicks(at(800))), [(100, 100)]);
    assert!(p.clicks(at(1300)).is_empty());
}

#[test]
fn a_click_joins_a_flight_that_already_goes_there() {
    let mut p = PointerMotion::default();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    p.come_from(start, Some((0, 0)));
    p.target(start, 900, 0, 0, false);
    let lands = p.motion.as_ref().unwrap().lands();
    p.target(at(100), 900, 0, 0, true);
    let motion = p.motion.as_ref().unwrap();
    assert!(motion.lands() == lands && motion.ripple && p.clicks[0].lands == lands);
    // Once it is there, the click comes at once.
    p.target(at(600), 900, 0, 0, true);
    assert!(p.has_landed(at(605)));
}

#[test]
fn a_trail_follows_the_pointer_and_ends_when_it_stands_still() {
    let mut p = PointerMotion::default();
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    p.come_from(start, Some((0, 0)));
    p.target(start, 1200, 300, 0, true);
    let mut longest = 0;
    for ms in (0..900).step_by(8) {
        assert!(p.frame(at(ms)).is_some());
        longest = longest.max(p.trail(at(ms)).map_or(0, |t| t.2.width()));
    }
    assert!((300..700).contains(&longest), "{longest}");
    assert!(p.trail(at(896)).is_none());
}
