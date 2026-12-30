use super::super::*;

pub(super) fn voice_settings(s: &CompanionState, k: &Kit, stack: bool, overlays: &mut Vec<El>) -> El {
    let line = || if stack { col().w_full().gap(8.) } else { row().w_full().items_center().justify_between().gap(12.) };
    let label_column = || if stack { col().w_full() } else { col().grow(1.).shrink().min_w(0.) };
    let devices = std::iter::once(SelectOption::new("", "System default"))
        .chain(s.input_devices.iter().map(|name| SelectOption::new(name, name)));
    let current = s.cfg_snapshot.voice.input_device.as_deref().unwrap_or_default().trim();
    let microphone = Select::options("microphone-picker", devices)
        .current(Some(current)).placeholder("Device unavailable").label("Input device")
        .appearance(SelectAppearance::Field).fill().match_trigger_width().control_size(ControlSize::Large)
        .open_state(&s.microphone_picker, |s: &mut CompanionState| &mut s.microphone_picker)
        .on_choose(|s: &mut CompanionState, name, _| {
            s.select_microphone((!name.is_empty()).then(|| name.to_owned()));
        }).build(k, overlays);
    let meter_width = if stack { 60. } else { 136. };
    let listening = s.voice_ui.listening;
    let mic_status = if listening { "Listening" }
        else if !s.voice_ui.monitoring { "Muted" }
        else if s.cfg_snapshot.voice.wake_on_name { "Wake standby" }
        else { "Voice controls" };
    let level = if listening { (s.voice_ui.rms_level * 1800.).clamp(0., meter_width) } else { 0. };
    let name = if s.voice_ui.mic_name.is_empty() { "Waiting for microphone…" } else { &s.voice_ui.mic_name };
    let input = section_card("Microphone", col().w_full().gap(14.)
        .child(row().w_full().gap(12.).items_center()
            .child(col().grow(1.).shrink().min_w(0.).child(microphone))
            .child(Button::new("Refresh").variant(ButtonVariant::GhostMuted)
                .on_press(|s: &mut CompanionState| s.refresh_microphones())
                .build(k).key("btn-refresh-mics")))
        .child(row().w_full().gap(10.).items_center()
            .child(pill_badge(mic_status,
                if listening { success_color() } else { text_muted() }))
            .child(text(name.to_owned()).grow(1.).min_w(0.).shrink().truncate()
                .font(inter_style(13., 440.)).color(text_muted()))
            .child(row().w(meter_width).h(5.).radius(3.).fill(bg_hover())
                .child(el().w(level).h_full().radius(3.).fill(success_color()))))
            .children(cfg!(target_os = "macos").then(|| {
                row()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(10.0)
                    .child(
                        text("Sound from this Mac is left out. To leave out other people and noise, start listening and choose Voice Isolation.")
                            .font(inter_style(12.0, 400.0).lh(15.0))
                            .color(text_muted()),
                    )
                    .child(
                        Button::new("Voice Isolation")
                            .variant(ButtonVariant::GhostMuted)
                            .control_size(ControlSize::Small)
                            .on_press(|_: &mut CompanionState| {
                                #[cfg(target_os = "macos")]
                                kuhu_voice::show_microphone_modes();
                            })
                            .build(k)
                            .key("btn-mic-modes"),
                    )
            }))
    );
    let legacy_speech = Select::options(
        "legacy-speech-picker",
        SpeechModel::LEGACY
            .iter()
            .map(|m| SelectOption::new(m.file_name(), format!("{} · Retired", m.display_name()))),
    )
    .label("Legacy models")
    .placeholder("Legacy models (Moonshine Medium · Retired)")
    .current(s.speech_model.is_legacy().then(|| s.speech_model.file_name()))
    .appearance(SelectAppearance::Field)
    .fill()
    .match_trigger_width()
    .control_size(ControlSize::Regular)
    .open_state(&s.legacy_speech_picker, |s: &mut CompanionState| {
        &mut s.legacy_speech_picker
    })
    .on_choose(|s: &mut CompanionState, file, _| {
        let picked = SpeechModel::from_path(file);
        s.choose_speech_model(picked);
    })
    .build(k, overlays);
    let voice_card = section_card("Speech recognition", col().w_full().gap(12.)
            .child(field_label("Cohere Transcribe 2 Nano is the main model. Speech is transcribed locally on this computer."))
            .child(super::super::welcome::speech_options(s, k, "seg-speech-model", stack))
            .child(legacy_speech)
            .children((s.speech_model == SpeechModel::ParakeetUltra).then(|| {
                toggle_row(
                    "Romanian speech (Română)",
                    "Write what you say with Romanian letters. Turn off for languages other than Romanian and English.",
                    s.cfg_snapshot.voice.romanian_speech,
                    "sw-romanian-speech",
                    |s: &mut CompanionState| {
                        s.cfg_snapshot.voice.romanian_speech = !s.cfg_snapshot.voice.romanian_speech;
                        s.commit_config(true);
                        if let Some(ref deps) = s.deps {
                            deps.voice.reload(s.cfg_snapshot.voice.clone());
                        }
                    },
                    k,
                )
            }))
            .children((s.speech_model == SpeechModel::Cohere2Nano).then(|| {
                toggle_row(
                    "Vietnamese speech (Tiếng Việt)",
                    "Use Vietnamese for speech recognition. Turn off to detect the language automatically.",
                    s.cfg_snapshot.voice.cohere_vietnamese,
                    "sw-cohere-vietnamese",
                    |s: &mut CompanionState| {
                        s.cfg_snapshot.voice.cohere_vietnamese = !s.cfg_snapshot.voice.cohere_vietnamese;
                        s.commit_config(true);
                        if let Some(ref deps) = s.deps {
                            deps.voice.reload(s.cfg_snapshot.voice.clone());
                        }
                    },
                    k,
                )
            }))
            .children(cfg!(windows).then(|| {
                toggle_row(
                    "Use the graphics card",
                    "Understand speech sooner. This takes about 1 GB of graphics memory.",
                    s.cfg_snapshot.voice.use_vulkan,
                    "sw-speech-graphics-card",
                    |s: &mut CompanionState| {
                        s.cfg_snapshot.voice.use_vulkan = !s.cfg_snapshot.voice.use_vulkan;
                        s.commit_config(true);
                        if let Some(ref deps) = s.deps {
                            deps.voice.reload(s.cfg_snapshot.voice.clone());
                        }
                    },
                    k,
                )
            }))
            .child(toggle_row(
                "Listen on startup",
                "The shortcut toggles listening. Stop cancels the task.",
                s.cfg_snapshot.voice.always_listening,
                "sw-always-listen",
                |s: &mut CompanionState| {
                    s.cfg_snapshot.voice.always_listening = !s.cfg_snapshot.voice.always_listening;
                    if s.cfg_snapshot.voice.always_listening {
                        if s.cfg_snapshot.voice.wake_on_name {
                            s.cfg_snapshot.voice.wake_on_name = false;
                            if let Some(deps) = &s.deps {
                                deps.voice.reload(s.cfg_snapshot.voice.clone());
                            }
                        }
                        if let Some(ref deps) = s.deps {
                            deps.voice.start_listening();
                        }
                    } else if let Some(ref deps) = s.deps {
                        deps.voice.stop_listening();
                    }
                    if let Some(ref deps) = s.deps {
                        s.voice_ui = deps.companion_voice();
                    }
                    s.commit_config(true);
                },
                k,
            ))
            .child(
                line()
                    .child(
                        label_column()
                            .gap(2.0)
                            .child(
                                text("Unload speech model when idle")
                                    .font(inter_style(13.0, 500.0).lh(16.0))
                                    .color(text_primary()),
                            )
                            .child(
                                text("Free memory after a pause. The shortcut reloads the model.")
                                    .font(inter_style(11.5, 400.0).lh(15.0))
                                    .color(text_dim())
                                    .wrap(),
                            ),
                    )
                    .child({
                        const IDLE_SECS: [u64; 5] = [0, 60, 300, 900, 1800];
                        let idle_idx = IDLE_SECS
                            .iter()
                            .position(|&v| v == s.cfg_snapshot.voice.idle_unload_secs)
                            .unwrap_or(2);
                        SegmentedControl::new(&["Never", "1m", "5m", "15m", "30m"], Some(idle_idx))
                            .key("seg-voice-idle-unload")
                            .fit()
                            .on_pick(|s: &mut CompanionState, idx: usize, _| {
                                s.cfg_snapshot.voice.idle_unload_secs = IDLE_SECS[idx];
                                s.commit_config(true);
                                if let Some(ref deps) = s.deps {
                                    deps.voice.reload(s.cfg_snapshot.voice.clone());
                                }
                            })
                            .build(k)
                    }),
            ),
    );

    #[cfg(target_os = "linux")]
    let voice_card = voice_card.child(toggle_row(
        "Filter side conversations with Jev",
        &format!(
            "When the intended listener is unclear, KuHu sends the final transcript to TypeSafe. Usage charges may apply. {}",
            if s.deps.is_some() && kuhu_providers::jev::is_configured() {
                "Manage the key under Providers."
            } else {
                "Unavailable until you add a key under Providers or set TYPESAFE_API_KEY."
            }
        ),
        s.cfg_snapshot.jev_voice_filter,
        "sw-jev-voice-filter",
        |s: &mut CompanionState| {
            s.cfg_snapshot.jev_voice_filter = !s.cfg_snapshot.jev_voice_filter;
            s.commit_config(true);
        },
        k,
    ));
    let name = s.speech_model.wake_word();
    let (pointing, called) = if s.speech_model == SpeechModel::TyphoonThai {
        ("อันนี้คืออะไร", "คู่หู อันนี้คืออะไร")
    } else {
        ("What does this mean?", "Hey KuHu, what does this mean?")
    };
    let controls = col().w_full().gap(10.)
            .child(toggle_row(
                "Use my pointer for questions",
                &format!("The position and accessible label of a control help the model answer. Point at one and ask “{pointing}”"),
                s.cfg_snapshot.pointer_context,
                "sw-pointer-context",
                |s: &mut CompanionState| {
                    s.cfg_snapshot.pointer_context = !s.cfg_snapshot.pointer_context;
                    s.commit_config(true);
                },
                k,
            ))
            .child(toggle_row(
                &format!("Wake with “{name}”"),
                &format!("Keeps the mic and local speech model on in standby. Stop returns to standby. Say “{name}” alone or before a task, as in “{called}”"),
                s.cfg_snapshot.voice.wake_on_name,
                "sw-wake",
                |s: &mut CompanionState| {
                    let voice = &mut s.cfg_snapshot.voice;
                    voice.wake_on_name = !voice.wake_on_name;
                    if voice.wake_on_name { voice.always_listening = false; }
                    if let Some(deps) = &s.deps {
                        deps.voice.stop_listening();
                        deps.voice.reload(voice.clone());
                    }
                    s.commit_config(true);
                },
                k,
            ));
    #[cfg(all(windows, target_arch = "x86_64"))]
    let controls = controls.child(spoken_replies(s, k, stack));
    col().w_full().gap(16.).child(input)
        .child(section_card("Voice and pointer", controls)).child(voice_card)
}

#[cfg(all(windows, target_arch = "x86_64"))]
fn spoken_replies(s: &CompanionState, k: &Kit, stack: bool) -> El {
    let on = s.cfg_snapshot.voice.feedback_mode != kuhu_core::VoiceFeedbackMode::Silent;
    let stop = s.speech_model.stop_word();
    let about = match &*crate::tts::VOICES {
        [Some(thai), Some(english)] => format!("Thai with the Windows voice {thai}, and English words with {english}. Say “{stop}” to stop. The mic listens for that while KuHu reads."),
        [None, Some(english)] => format!("English with the Windows voice {english}. To hear Thai as well, add a Thai voice in the Windows settings under Time & language, Speech. Say “{stop}” to stop."),
        _ => "Add voices in the Windows settings under Time & language, Speech.".into(),
    };
    let block = col().w_full().gap(4.).child(toggle_row(
        "Read replies aloud", &about, on, "sw-read-replies", move |s: &mut CompanionState| s.read_replies(!on), k,
    ));
    let failed = matches!(s.speech_pack, SpeechPack::Failed(_));
    let status = match &s.speech_pack {
        SpeechPack::Ready => return block,
        SpeechPack::Installing(percent) => field_label(&format!("Installing {percent}%")),
        _ => Button::new(if failed { "Retry" } else { "Install" })
            .variant(ButtonVariant::Contrast).control_size(ControlSize::Small)
            .on_press(|s: &mut CompanionState| s.install_speech_pack()).build(k).key("install-piper"),
    };
    let line = if stack { col().w_full() } else { row().w_full().items_center().justify_between() };
    let block = block.child(line.gap(14.).py(6.).child(col().min_w(0.).shrink().grow(1.).gap(4.)
        .child(text("Another English voice").font(inter_style(14., 510.)).color(text_primary()))
        .child(text("Piper · Lessac, 86 MB, for replies in English alone.")
            .w_full().wrap().font(inter_style(12.5, 420.).lh(18.)).color(text_dim()))).child(status));
    match &s.speech_pack {
        SpeechPack::Failed(message) => block.child(field_label(&format!("Could not install the voice. {message}"))),
        _ => block,
    }
}
