//! Exercise the production mic loop using local synthetic audio, without touching the desktop.
use super::*;
use crate::{SpokenLanguage, WindowsVoices};
use kuhu_core::{AppCommand, VoiceFeedbackMode};

/// What came of a recording.
#[derive(Debug, Default, Clone, PartialEq)]
pub(super) struct Outcome {
    /// The microphone is on for requests afterwards.
    pub awake: bool,
    pub request: Option<String>,
    pub commands: Vec<AppCommand>,
    /// KuHu still reads its reply aloud.
    pub reading: bool,
}

impl Outcome {
    fn wake(request: &str) -> Self {
        Self { awake: true, request: (!request.is_empty()).then(|| request.into()), ..Self::default() }
    }
}

/// Someone says `phrase`, with a moment of silence around it.
fn audio(phrase: &str) -> Result<Vec<f32>> {
    let language = if kuhu_core::thai::has_thai(phrase) { SpokenLanguage::Thai } else { SpokenLanguage::English };
    let said = WindowsVoices::installed()?.read(phrase, language)?;
    let mut samples = vec![0.; 16_384];
    samples.extend(said.iter().map(|s| f32::from(*s) / 32768.));
    samples.resize(samples.len() + 32_000, 0.);
    Ok(samples)
}

/// Plays `pcm` into the mic loop, in standby or with the microphone on, while KuHu may read `reply` aloud.
pub(super) fn replay(stt: &mut TranscribeEngine, vad: &mut VadEngine, pcm: &[f32], standby: bool, reply: Option<&str>) -> Result<Outcome> {
    replay_with(stt, vad, pcm, standby, reply, &mpsc::channel().1, &ContextSpeechCorrector::new())
}

fn replay_with(
    stt: &mut TranscribeEngine, vad: &mut VadEngine, pcm: &[f32], standby: bool, reply: Option<&str>, orders: &mpsc::Receiver<VoiceCmd>,
    names: &ContextSpeechCorrector,
) -> Result<Outcome> {
    let (tx, rx) = mpsc::channel();
    for block in pcm.chunks(512) {
        tx.send(block.to_vec())?;
    }
    drop(tx);
    let hub = SteeringHub::new();
    let mut events = hub.subscribe();
    let mut app_commands = hub.subscribe_app_commands();
    let active = Arc::new(AtomicBool::new(!standby));
    let feedback = SpeechFeedbackGuard::new(VoiceFeedbackMode::Conversational);
    if let Some(reply) = reply {
        feedback.begin_utterance(reply, 2000);
    }
    stt.reset();
    vad.reset();
    run_continuous_listening(
        stt,
        &mut IncrementalWordSteerer::new(3),
        vad,
        &hub,
        &Arc::new(RwLock::new(VoiceUiState::default())),
        &active,
        &Arc::new(AtomicBool::new(false)),
        &Arc::new(RwLock::new(String::new())),
        orders,
        &mut None,
        true,
        &rx,
        true,
        names,
        &SpeakerVerifier::new(false, 0.7, None),
        &feedback,
    )?;
    let mut request = None;
    while let Ok(event) = events.try_recv() {
        if event.is_user_intent() && event.is_final { request = Some(event.text); }
    }
    Ok(Outcome {
        awake: active.load(Ordering::SeqCst),
        request,
        commands: std::iter::from_fn(|| app_commands.try_recv().ok()).collect(),
        reading: feedback.is_speaking(),
    })
}

/// KUHU_VOICE_SETTINGS may be a JSON file with other voice settings, such as another speech model.
fn load() -> Result<(TranscribeEngine, VadEngine)> {
    let cfg: VoiceConfig = match std::env::var_os("KUHU_VOICE_SETTINGS") {
        Some(file) => serde_json::from_slice(&std::fs::read(file)?)?,
        None => VoiceConfig::default(),
    };
    Ok((TranscribeEngine::load_for_voice(&cfg)?, VadEngine::load_or_fallback(Path::new(&cfg.vad_model_path), cfg.vad_silence_ms, 32)))
}

fn check(cases: &[(&str, bool, Option<&str>, Outcome)]) -> Result<()> {
    let (mut stt, mut vad) = load()?;
    let mut wrong = 0;
    for (phrase, standby, reply, want) in cases {
        let got = replay(&mut stt, &mut vad, &audio(phrase)?, *standby, *reply)?;
        let plain = |o: &Outcome| Outcome { request: o.request.as_ref().map(|r| r.to_lowercase().replace([' ', '.', '?', '!', ','], "")), ..o.clone() };
        let right = plain(&got) == plain(want);
        wrong += usize::from(!right);
        println!("{} {phrase:?} (standby={standby}, reading={}): {got:?}", if right { "ok   " } else { "WRONG" }, reply.is_some());
    }
    anyhow::ensure!(wrong == 0, "{wrong} of {} went wrong", cases.len());
    Ok(())
}

#[test]
#[ignore = "Requires installed local STT and an English Windows voice. No mic, speakers or network."]
fn spoken_controls_loopback() -> Result<()> {
    let (none, answer) = (Outcome::default(), Some("Example answer."));
    let reading = Outcome { reading: true, ..none.clone() };
    let hide = |o: &Outcome| Outcome { commands: vec![AppCommand::HideOutput], ..o.clone() };
    check(&[
        ("Hey KuHu!", true, None, Outcome::wake("")),
        ("Hey KuHu, what does this mean?", true, None, Outcome::wake("what does this mean")),
        ("Open the app.", true, None, none.clone()),
        ("Hide the output.", true, None, hide(&none)),
        ("Quiet.", true, answer, none.clone()),
        ("Stop.", true, answer, none.clone()),
        ("Josh.", true, answer, reading.clone()),
        ("Hey KuHu, what does this mean?", true, answer, reading),
    ])
}

#[test]
#[ignore = "Requires the Typhoon speech model and a Thai Windows voice. No mic, speakers or network."]
fn thai_controls_loopback() -> Result<()> {
    let (none, answer) = (Outcome::default(), Some("ปุ่มนี้ใช้บันทึกไฟล์ที่กำลังแก้ไขอยู่"));
    let on = Outcome { awake: true, ..none.clone() };
    let reading = Outcome { reading: true, ..none.clone() };
    let command = |o: &Outcome, c| Outcome { commands: vec![c], ..o.clone() };
    check(&[
        ("คู่หู", true, None, Outcome::wake("")),
        ("เฮ้ คู่หู", true, None, Outcome::wake("")),
        ("เฮ้ คู่หู อันนี้คืออะไร", true, None, Outcome::wake("อันนี้คืออะไร")),
        ("คู่หู ช่วยอธิบายตรงนี้หน่อย", true, None, Outcome::wake("ช่วยอธิบายตรงนี้หน่อย")),
        ("คู่หูของผมไปไหนแล้ว", true, None, none.clone()),
        ("วันนี้อากาศดีมากเลยนะ", true, None, none.clone()),
        ("ซ่อนคำตอบ", true, None, command(&none, AppCommand::HideOutput)),
        ("หยุดฟัง", false, None, command(&on, AppCommand::StopListening)),
        ("ปุ่มนี้ทำอะไร", false, None, Outcome::wake("ปุ่มนี้ทำอะไร")),
        ("เงียบหน่อย", true, answer, none.clone()),
        ("พอแล้ว", true, answer, none.clone()),
        ("หยุดพูด", false, answer, on.clone()),
        ("เฮ้ คู่หู อันนี้คืออะไร", true, answer, reading.clone()),
        ("ปุ่มนี้ใช้บันทึกไฟล์", true, answer, reading),
    ])
}

/// On a slow computer the last words wait behind the decode of the first ones when the key is let go.
#[test]
#[ignore = "Requires the Typhoon speech model and a Thai Windows voice. No mic, speakers or network."]
fn letting_the_key_go_keeps_the_last_words() -> Result<()> {
    let (mut stt, mut vad) = load()?;
    for phrase in ["อันนี้คืออะไร", "เปิดเครื่องคิดเลข"] {
        let (tx, orders) = mpsc::channel();
        tx.send(VoiceCmd::FinishListening(Instant::now() + Duration::from_secs(60)))?;
        let got = replay_with(&mut stt, &mut vad, &audio(phrase)?, false, None, &orders, &ContextSpeechCorrector::new())?;
        println!("{phrase:?}: {got:?}");
        assert_eq!(got.request.as_deref(), Some(phrase));
        assert!(!got.awake);
    }
    Ok(())
}

/// The English names in a Thai sentence come out the way the screen spells them.
#[test]
#[ignore = "Requires the Typhoon speech model and a Thai Windows voice. No mic, speakers or network."]
fn thai_sentences_get_the_names_on_the_screen() -> Result<()> {
    let (mut stt, mut vad) = load()?;
    let names = ContextSpeechCorrector::new();
    names.set_visible_labels("Sunflower - MaliStudio", ["Claude Code", "Audacity", "Discord", "New session"].map(String::from).to_vec());
    for (said, name) in [("ช่วยเปิดคล็อดโค้ดให้หน่อย", "Claude Code"), ("ไปที่มะลิสตูดิโอหน่อย", "MaliStudio"), ("ช่วยเปิดออดาซิตี้ให้หน่อย", "Audacity")] {
        let got = replay_with(&mut stt, &mut vad, &audio(said)?, false, None, &mpsc::channel().1, &names)?;
        println!("{said:?}: {got:?}");
        assert!(got.request.is_some_and(|r| r.contains(name)), "{name}");
    }
    let plain = "เลื่อนลงไปข้างล่างหน่อย";
    assert_eq!(replay_with(&mut stt, &mut vad, &audio(plain)?, false, None, &mpsc::channel().1, &names)?.request.as_deref(), Some(plain));
    Ok(())
}
