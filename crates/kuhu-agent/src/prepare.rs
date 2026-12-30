//! Concurrent session preparation (DIVE2.md §1 / Skydive-Neo).
//!
//! Overlaps foreground UIA snapshot capture, scoped provider readiness verification, and
//! lightweight network health checking the moment activation or filler speech begins —
//! skipping work that is already fresh and cancelling cleanly on Stop.

use kuhu_core::{AppConfig, NetworkSnapshot, SteeringHub};
use kuhu_providers::ProviderEngine;
use kuhu_uia::{UiSnapshot, UiaEngine};
use parking_lot::Mutex;
use std::sync::Arc;
use std::time::{Duration, Instant};

const SNAPSHOT_FRESH_MS: u64 = 350;

#[derive(Debug, Clone)]
pub struct PreparedContext {
    pub snapshot: Option<UiSnapshot>,
    pub readiness: Result<(u64, bool), String>,
    pub network: NetworkSnapshot,
    pub prepared_ms: u64,
    pub captured_at: Instant,
}

#[derive(Clone, Default)]
pub struct SessionPreparer {
    cached_snapshot: Arc<Mutex<Option<(Instant, UiSnapshot)>>>,
    /// Held while the window is being read, so that whoever needs it waits instead of reading it again.
    reading: Arc<tokio::sync::Mutex<()>>,
}

impl SessionPreparer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns a cached foreground snapshot if younger than `max_age`, avoiding redundant UIA walks.
    pub fn fresh_snapshot(&self, max_age: Duration) -> Option<UiSnapshot> {
        let guard = self.cached_snapshot.lock();
        guard
            .as_ref()
            .filter(|(t, _)| t.elapsed() <= max_age)
            .map(|(_, s)| s.clone())
    }

    pub fn store_snapshot(&self, snap: UiSnapshot) {
        *self.cached_snapshot.lock() = Some((Instant::now(), snap));
    }

    pub fn invalidate_snapshot(&self) {
        *self.cached_snapshot.lock() = None;
    }

    /// Reads the window in front every now and then for about a second, until a request takes it over.
    pub async fn look_ahead(&self, uia: &UiaEngine, is_taken: impl Fn() -> bool, seen: impl Fn(&UiSnapshot)) {
        for _ in 0..4 {
            {
                let _reading = self.reading.lock().await;
                // Reading it once more would give the ids that the request knows to other elements.
                if is_taken() {
                    return;
                }
                if let Ok(snap) = uia.snapshot_foreground(90).await {
                    seen(&snap);
                    self.store_snapshot(snap);
                }
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }

    /// The window in front, as it was read a moment ago if somebody looked ahead.
    pub async fn take_foreground(&self, uia: &UiaEngine) -> Option<UiSnapshot> {
        let _reading = self.reading.lock().await;
        let seen = self.fresh_snapshot(Duration::from_millis(SNAPSHOT_FRESH_MS));
        self.invalidate_snapshot();
        match seen {
            Some(snap) => Some(snap),
            None => uia.snapshot_foreground(90).await.ok(),
        }
    }

    /// Runs foreground UIA capture, coalesced provider readiness check, and network probe
    /// concurrently, cancelling immediately if `hub` fires Stop.
    pub async fn prepare_concurrent<F>(
        &self,
        uia: &UiaEngine,
        providers: &ProviderEngine,
        cfg: &AppConfig,
        hub: &SteeringHub,
        skip_snapshot: bool,
        validate_reply: F,
    ) -> PreparedContext
    where
        F: Fn(&str) -> bool + Send + Sync,
    {
        let started = Instant::now();
        let ttl = Duration::from_secs(cfg.readiness_ttl_secs.max(15));
        let fresh_snap = if skip_snapshot {
            None
        } else {
            self.fresh_snapshot(Duration::from_millis(SNAPSHOT_FRESH_MS))
        };

        let snap_fut = async {
            if skip_snapshot {
                return None;
            }
            if let Some(cached) = fresh_snap {
                return Some(cached);
            }
            let _reading = self.reading.lock().await;
            let snap = uia.snapshot_foreground(90).await.ok();
            if let Some(ref s) = snap {
                self.store_snapshot(s.clone());
            }
            snap
        };

        let ready_fut = async {
            if cfg.saves_model_requests() {
                return Ok((0, false));
            }
            providers
                .ensure_ready(
                    &cfg.provider,
                    cfg.api(),
                    &cfg.model,
                    cfg.reasoning_effort,
                    cfg.codex_fast_enabled(),
                    ttl,
                    validate_reply,
                )
                .await
        };

        let net_fut = async {
            if cfg.network_health_monitoring {
                providers.network_monitor().probe(false).await
            } else {
                providers.network_monitor().snapshot()
            }
        };

        tokio::select! {
            biased;
            _ = hub.cancelled() => PreparedContext {
                snapshot: None,
                readiness: Err("Cancelled by user.".into()),
                network: providers.network_monitor().snapshot(),
                prepared_ms: started.elapsed().as_millis() as u64,
                captured_at: Instant::now(),
            },
            (snapshot, readiness, network) = async {
                tokio::join!(snap_fut, ready_fut, net_fut)
            } => PreparedContext {
                snapshot,
                readiness,
                network,
                prepared_ms: started.elapsed().as_millis() as u64,
                captured_at: Instant::now(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuhu_uia::WindowInfo;

    #[test]
    fn reuses_fresh_snapshot_and_drops_stale_or_invalidated_ones() {
        let prep = SessionPreparer::new();
        assert!(prep.fresh_snapshot(Duration::from_millis(350)).is_none());

        let snap = UiSnapshot {
            window: WindowInfo {
                hwnd: 12,
                title: "Calculator".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        prep.store_snapshot(snap);
        assert_eq!(
            prep.fresh_snapshot(Duration::from_secs(2))
                .unwrap()
                .window
                .title,
            "Calculator"
        );
        prep.invalidate_snapshot();
        assert!(prep.fresh_snapshot(Duration::from_secs(2)).is_none());
    }

    #[cfg(windows)]
    #[tokio::test]
    #[ignore = "reads the window in front"]
    async fn a_request_after_a_pause_finds_the_window_already_read() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let (prep, uia) = (SessionPreparer::new(), UiaEngine::start().unwrap());
        let taken = Arc::new(AtomicBool::new(false));
        let mut times = [Vec::new(), Vec::new()];
        for round in 0..20u64 {
            taken.store(false, Ordering::SeqCst);
            let started = Instant::now();
            assert!(prep.take_foreground(&uia).await.is_some());
            times[0].push(started.elapsed().as_millis());
            let looks = tokio::spawn({
                let (prep, uia, taken) = (prep.clone(), uia.clone(), taken.clone());
                async move { prep.look_ahead(&uia, || taken.load(Ordering::SeqCst), |_| ()).await }
            });
            // The last words are understood 200 to 770 ms after the pause was noticed.
            tokio::time::sleep(Duration::from_millis(200 + 30 * round)).await;
            taken.store(true, Ordering::SeqCst);
            let started = Instant::now();
            assert!(prep.take_foreground(&uia).await.is_some());
            times[1].push(started.elapsed().as_millis());
            looks.await.unwrap();
            assert!(prep.fresh_snapshot(Duration::from_secs(9)).is_none(), "nobody reads it after the request has begun");
        }
        times.iter_mut().for_each(|t| t.sort());
        println!("without a look ahead {:?} ms, with one {:?} ms", times[0], times[1]);
    }
}
