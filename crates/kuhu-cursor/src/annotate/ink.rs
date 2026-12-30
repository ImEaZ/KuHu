//! One clock drives both the pen tip and the ink it leaves.
use super::Rgb;
use super::stroke::{Point, Stroke};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A stroke that is drawn between two moments.
#[derive(Clone)]
pub struct Ink {
    pub(crate) start: Instant,
    duration: Duration,
    pub(super) stroke: Arc<Stroke>,
    /// Pen width in pixels.
    pub(super) width: f32,
    /// A colour of its own, instead of the one of its mark.
    pub(super) color: Option<Rgb>,
}

impl Ink {
    pub(super) fn new(stroke: Stroke, width: f32, start: Instant, ms: f32) -> Self {
        Self { start, duration: Duration::from_secs_f32(ms.max(1.) / 1000.), stroke: Arc::new(stroke), width, color: None }
    }

    pub fn end(&self) -> Instant {
        self.start + self.duration
    }

    /// How much is drawn, from 0 to 1. A hand starts quickly and slows down at the end.
    pub fn progress(&self, now: Instant) -> f32 {
        let t = (now.saturating_duration_since(self.start).as_secs_f32() / self.duration.as_secs_f32()).min(1.);
        0.5 * t * t * (3. - 2. * t) + 0.5 * t * (2. - t)
    }

    /// Where the pen is.
    pub(crate) fn tip(&self, now: Instant) -> Point {
        self.stroke.at(self.progress(now))
    }
}

#[test]
fn the_pen_starts_at_once_and_ends_on_time() {
    let now = Instant::now();
    let at = |ms| now + Duration::from_millis(ms);
    let ink = Ink::new(Stroke::new([(0., 0.), (300., 0.)]).unwrap(), 4., at(100), 300.);
    assert_eq!((ink.progress(now), ink.progress(at(100)), ink.progress(at(400))), (0., 0., 1.));
    assert!(ink.tip(at(120)).0 > 15., "ink is visible within 20 ms: {:?}", ink.tip(at(120)));
    let steps: Vec<f32> = (100..=400).step_by(5).map(|ms| ink.progress(at(ms))).collect();
    assert!(steps.windows(2).all(|s| s[1] > s[0] && s[1] - s[0] < 0.045), "{steps:?}");
}
