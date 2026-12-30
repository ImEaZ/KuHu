use kuhu_core::VoiceFeedbackMode;
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
struct FeedbackState {
    mode: VoiceFeedbackMode,
    speaking: bool,
    last_spoken_text: String,
    echo_suppress_until: Option<Instant>,
    cancel_count: u64,
}

/// How loud KuHu's own voice comes back through the microphone, to notice when someone speaks over it.
/// Given both, the speech model follows the reply and mostly leaves out what was said in between.
#[derive(Default)]
pub(crate) struct OwnVoice {
    /// The last six seconds, in decibels.
    levels: VecDeque<f32>,
    louder: u8,
}

impl OwnVoice {
    /// Whether the next 32 ms, with this level, are someone speaking over the reading. One loud syllable
    /// of the reading itself isn't enough.
    pub fn is_topped(&mut self, rms: f32) -> bool {
        let level = 20. * rms.max(1e-5).log10();
        let mut usual: Vec<f32> = self.levels.iter().copied().collect();
        usual.sort_by(f32::total_cmp);
        let louder = usual.len() >= 20 && level > usual[usual.len() * 4 / 5] + 4.;
        self.louder = if louder { (self.louder + 1).min(6) } else { self.louder.saturating_sub(1) };
        if self.levels.len() == 190 {
            self.levels.pop_front();
        }
        self.levels.push_back(level);
        louder && self.louder >= 3
    }

    pub fn forget(&mut self) {
        self.levels.clear();
        self.louder = 0;
    }
}

/// An isolated "shush" is sometimes transcribed as a name. Only consider
/// these near misses while playing speech, and require sustained noisy consonants
/// on both sides of a voiced vowel. A transcript alone is insufficient.
pub(crate) fn sounds_like_shush(text: &str, pcm: &[f32]) -> bool {
    let clean = text
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_ascii_lowercase();
    if !matches!(clean.as_str(), "josh" | "jush" | "shash" | "شاش") {
        return false;
    }

    // 8 ms frames at 16 kHz. Compare first-difference energy with signal
    // energy to distinguish high-frequency friction from the vowel.
    let power = |frame: &[f32]| frame.iter().map(|x| x * x).sum::<f32>();
    let peak = pcm.chunks_exact(128).map(power).fold(0.0, f32::max);
    let mut onset = 0;
    let mut onset_energy = 0.;
    let mut vowel = 0;
    let mut vowel_energy = 0.;
    let mut tail = 0;
    for frame in pcm.chunks_exact(128) {
        let energy = power(frame);
        if energy <= peak * 0.003 {
            if vowel > 0 {
                break;
            }
            onset = 0;
            onset_energy = 0.;
            continue;
        }
        let noise: f32 = frame.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
        if noise > energy {
            if vowel == 0 {
                onset += 1;
                onset_energy += energy;
            } else if vowel >= 5 {
                tail += 1;
                // An initial "j" can also have brief friction. Require a
                // substantial initial "sh" relative to the vowel, at any gain.
                if tail >= 7 {
                    return onset_energy >= 0.03 * vowel_energy;
                }
            }
        } else if noise < energy * 0.5 {
            if onset < 6 || tail > 0 || vowel >= 50 {
                return false;
            }
            vowel += 1;
            vowel_energy += energy;
        }
    }
    false
}

#[test]
fn ambiguous_shush_needs_both_sibilants_and_a_vowel() {
    let hiss: Vec<f32> = [0.08, -0.08].repeat(64 * 10);
    let vowel = vec![0.2; 128 * 15];
    let sample = [hiss.as_slice(), &vowel, &hiss].concat();
    assert!(sounds_like_shush("Josh.", &sample));
    assert!(!sounds_like_shush("Josh.", &sample[128 * 5..]));
    assert!(!sounds_like_shush("Josh.", &sample[..128 * 27]));
    let soft: Vec<_> = sample.iter().map(|x| x * 0.02).collect();
    assert!(sounds_like_shush("Josh.", &soft));
    let mut weak_onset = sample.clone();
    for x in &mut weak_onset[..hiss.len()] {
        *x *= 0.3;
    }
    assert!(!sounds_like_shush("Josh.", &weak_onset));
    assert!(!sounds_like_shush("call Josh", &sample));
    assert!(!sounds_like_shush("Josh", &[]));
}

/// Controls optional spoken feedback (DIVE2.md §Voice / AmphionLive).
///
/// Defaults strictly to `Silent`. When `Brief` or `Conversational` is explicitly enabled,
/// tracks an echo-suppression window to prevent self-triggering and immediately cancels
/// speech output on user barge-in without delaying desktop execution or listening.
#[derive(Clone)]
pub struct SpeechFeedbackGuard {
    state: Arc<Mutex<FeedbackState>>,
}

impl Default for SpeechFeedbackGuard {
    fn default() -> Self {
        Self::new(VoiceFeedbackMode::Silent)
    }
}

impl SpeechFeedbackGuard {
    pub fn new(mode: VoiceFeedbackMode) -> Self {
        Self {
            state: Arc::new(Mutex::new(FeedbackState {
                mode,
                speaking: false,
                last_spoken_text: String::new(),
                echo_suppress_until: None,
                cancel_count: 0,
            })),
        }
    }

    pub fn mode(&self) -> VoiceFeedbackMode {
        self.state.lock().mode
    }

    pub fn set_mode(&self, mode: VoiceFeedbackMode) {
        let mut g = self.state.lock();
        g.mode = mode;
        if mode == VoiceFeedbackMode::Silent {
            if g.speaking {
                g.echo_suppress_until = Some(Instant::now() + Duration::from_millis(260));
            }
            g.speaking = false;
            g.last_spoken_text.clear();
        }
    }

    /// Formats a status/reply according to the active feedback mode (`None` when Silent).
    pub fn begin_utterance(&self, text: &str, estimated_duration_ms: u64) -> Option<String> {
        let mut g = self.state.lock();
        let clean = text.trim();
        if clean.is_empty() || g.mode == VoiceFeedbackMode::Silent {
            return None;
        }
        let spoken = match g.mode {
            VoiceFeedbackMode::Silent => return None,
            VoiceFeedbackMode::Brief => clean.chars().take(90).collect::<String>(),
            VoiceFeedbackMode::Conversational => clean.to_owned(),
        };
        g.speaking = true;
        g.last_spoken_text = spoken.clone();
        // Hold a short 350ms post-playback echo tail so room reverb never self-triggers commands
        g.echo_suppress_until = Some(
            Instant::now() + Duration::from_millis(estimated_duration_ms.clamp(200, 12_000) + 350),
        );
        Some(spoken)
    }

    pub fn finish_utterance(&self) {
        let mut g = self.state.lock();
        // Someone who stopped it has settled that already.
        if std::mem::take(&mut g.speaking) {
            g.echo_suppress_until = Some(Instant::now() + Duration::from_millis(260));
        }
    }

    /// Immediately cancels spoken output when the user interrupts / barges in.
    pub fn cancel_on_barge_in(&self) -> bool {
        let mut g = self.state.lock();
        let was_speaking = g.speaking;
        if was_speaking {
            g.speaking = false;
            g.last_spoken_text.clear();
            // Cancelling audio does not purge sound already buffered by the device.
            g.echo_suppress_until = Some(Instant::now() + Duration::from_millis(260));
            g.cancel_count += 1;
        }
        was_speaking
    }

    /// Stops the reading because the user has pressed the key to talk. What they say next is for KuHu,
    /// also when it comes at once.
    pub fn make_way(&self) {
        self.cancel_on_barge_in();
        self.state.lock().echo_suppress_until = None;
    }

    /// Whether someone says to stop reading. Words of the reply that is being read don't count.
    pub fn is_told_to_stop(&self, heard: &str) -> bool {
        let g = self.state.lock();
        g.speaking && kuhu_core::app_command::hushes(heard, &g.last_spoken_text)
    }

    /// Gate the entire mic utterance, including audio already in the capture buffer.
    pub fn suppress_commands(&self) -> bool {
        let g = self.state.lock();
        g.speaking
            || g.echo_suppress_until
                .is_some_and(|until| Instant::now() <= until)
    }

    pub fn is_speaking(&self) -> bool {
        self.state.lock().speaking
    }

    /// Returns true if a heard transcript is likely echo of our own just-spoken output
    /// (never suppresses Stop / Cancel commands!).
    pub fn is_likely_self_echo(&self, heard: &str, is_stop_command: bool) -> bool {
        if is_stop_command {
            return false;
        }
        let g = self.state.lock();
        let active_window = g.speaking
            || g.echo_suppress_until
                .is_some_and(|until| Instant::now() <= until);
        if !active_window || g.last_spoken_text.is_empty() {
            return false;
        }
        let h = heard.trim().to_ascii_lowercase();
        let s = g.last_spoken_text.trim().to_ascii_lowercase();
        if h.len() < 4 {
            return false;
        }
        s.contains(&h) || h.contains(&s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn someone_louder_than_the_reading_is_heard_over_it() {
        // Syllables of KuHu's own voice between 0.004 and 0.01, or a quiet room with headphones on.
        let reading = |i: usize| 0.004 + 0.006 * (i as f32 * 0.9).sin().abs();
        for usual in [&reading as &dyn Fn(usize) -> f32, &|_| 0.0003] {
            let mut own = OwnVoice::default();
            assert!((0..300).all(|i| !own.is_topped(usual(i))));
            assert!(!own.is_topped(0.03), "one loud syllable");
            assert!((0..20).all(|i| !own.is_topped(usual(i))));
            let heard = (0..10).filter(|_| own.is_topped(0.03)).count();
            assert_eq!(heard, 8, "from the third frame on");
            own.forget();
            assert!((0..19).all(|_| !own.is_topped(0.03)), "nothing to compare it with yet");
        }
    }

    #[test]
    fn full_replies_are_preserved_and_echo_is_gated_past_playback() {
        let guard = SpeechFeedbackGuard::new(VoiceFeedbackMode::Conversational);
        let text = "Please explain this. ".repeat(100);
        assert_eq!(
            guard.begin_utterance(&text, 200).as_deref(),
            Some(text.trim())
        );
        assert!(guard.suppress_commands());
        guard.finish_utterance();
        assert!(!guard.is_speaking() && guard.suppress_commands());
    }

    #[test]
    fn a_stop_word_counts_only_while_reading_and_when_it_is_not_read_aloud_itself() {
        let guard = SpeechFeedbackGuard::new(VoiceFeedbackMode::Conversational);
        assert!(!guard.is_told_to_stop("หยุด"), "nothing is being read");
        guard.begin_utterance("ปุ่มนี้ใช้บันทึกไฟล์ที่กำลังแก้ไขอยู่", 0);
        for heard in ["หยุด", "เงียบหน่อย", "พอแล้ว", "Stop."] {
            assert!(guard.is_told_to_stop(heard), "{heard}");
        }
        assert!(!guard.is_told_to_stop("ปุ่มนี้ใช้บันทึกไฟล์"));
        guard.cancel_on_barge_in();
        guard.begin_utterance("กดปุ่ม **หยุด** เพื่อพักวิดีโอ", 0);
        assert!(!guard.is_told_to_stop("กดปุ่มหยุด"));
        assert!(guard.is_told_to_stop("เงียบ"));
    }

    #[test]
    fn pressing_the_key_to_talk_ends_the_reading_and_its_echo_guard() {
        let guard = SpeechFeedbackGuard::new(VoiceFeedbackMode::Conversational);
        guard.begin_utterance("A long answer", 2000);
        guard.make_way();
        guard.finish_utterance();
        assert!(!guard.is_speaking() && !guard.suppress_commands());
    }

    #[test]
    fn defaults_to_silent_suppresses_self_echo_and_cancels_on_barge_in() {
        let guard = SpeechFeedbackGuard::default();
        assert_eq!(guard.mode(), VoiceFeedbackMode::Silent);
        assert!(guard.begin_utterance("Draft ready", 800).is_none());

        guard.set_mode(VoiceFeedbackMode::Brief);
        assert_eq!(
            guard
                .begin_utterance("Opened YouTube and found Popular", 800)
                .as_deref(),
            Some("Opened YouTube and found Popular")
        );
        assert!(guard.is_speaking());
        assert!(guard.is_likely_self_echo("opened youtube", false));
        // Stop is NEVER suppressed as self-echo!
        assert!(!guard.is_likely_self_echo("stop", true));

        assert!(guard.cancel_on_barge_in());
        assert!(!guard.is_speaking());
        assert!(guard.suppress_commands());
        assert!(!guard.cancel_on_barge_in());
        assert!(guard.suppress_commands());
        assert!(!guard.is_likely_self_echo("opened youtube", false));
    }
}
