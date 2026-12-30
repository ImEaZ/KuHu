//! What the model is told about a request that was spoken in Thai.
use kuhu_core::{SteerEvent, SteerSource, sounds, thai};
use kuhu_uia::UiSnapshot;

/// Names of the windows, tabs and controls on the screen, the ones a user is likely to say first.
pub(crate) fn screen_labels(snap: &UiSnapshot) -> Vec<String> {
    let mut labels = Vec::with_capacity(128);
    for window in snap.open_windows.iter().take(10) {
        labels.push(window.title.clone());
        let process = &window.process_name;
        labels.push(process.strip_suffix(".exe").or_else(|| process.strip_suffix(".EXE")).unwrap_or(process).to_string());
    }
    labels.extend(snap.browser_tabs.iter().take(12).map(|tab| tab.title.clone()));
    labels.extend(snap.nodes.iter().map(|node| node.name.clone()));
    labels.retain(|label| !label.trim().is_empty());
    labels
}

/// English words come out of Thai speech recognition spelled by ear, or as Thai words that sound
/// alike. The model needs to know that, and which names on the screen they may stand for.
pub(crate) fn note(input: &SteerEvent, snap: Option<&UiSnapshot>) -> String {
    let is_spoken = matches!(input.source, SteerSource::VoicePartial | SteerSource::VoiceFinal);
    let heard = input.raw_transcript.as_deref().filter(|raw| thai::has_thai(raw)).unwrap_or(&input.text);
    if !is_spoken || !thai::has_thai(heard) {
        return String::new();
    }
    let mut note = String::from("[THAI SPEECH] The goal comes from speech recognition. English words in it may be spelled by ear in Thai letters or replaced by Thai words that sound alike, such as \"คอร์สโค้ด\" for Claude Code. Read odd words aloud and compare them with the names on the screen before you act.");
    if heard.trim() != input.text.trim() {
        note.push_str(&format!(" Heard before names were filled in: \"{}\".", heard.trim()));
    }
    let mut names = snap.map_or_else(Vec::new, |s| {
        let labels = screen_labels(s);
        sounds::names(std::iter::once(s.window.title.as_str()).chain(labels.iter().map(String::as_str)), 100)
    });
    names.extend(sounds::COMMON.iter().map(|name| name.to_string()));
    let guesses: Vec<String> = sounds::sound_alikes(heard, names.iter().map(String::as_str), sounds::is_possible).into_iter().take(5)
        .map(|guess| format!("\"{}\" = {}{}", &heard[guess.range], guess.name, guess.rival.map_or(String::new(), |r| format!(" or {r}"))))
        .collect();
    if !guesses.is_empty() {
        note.push_str(&format!(" Guesses by sound, possibly wrong: {}.", guesses.join(", ")));
    }
    note.push('\n');
    note
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explains_misheard_names_only_for_thai_speech() {
        let said = note(&SteerEvent::voice_final("ช่วยไปที่เซอร์ชั่นใหม่", 1), None);
        assert!(said.starts_with("[THAI SPEECH]") && said.contains("\"เซอร์ชั่น\" = session") && said.ends_with('\n'), "{said}");
        assert_eq!(note(&SteerEvent::voice_final("open the new session", 1), None), "");
        assert_eq!(note(&SteerEvent::text_final("ช่วยไปที่เซสชั่นใหม่", 1), None), "", "typed text is spelled the way they want it");
    }

    #[test]
    fn mentions_what_was_heard_when_a_name_was_filled_in() {
        let filled = SteerEvent::voice_final("เปิด Claude Code ให้หน่อย", 1).with_raw_transcript("เปิดคอร์สโค้ดให้หน่อย");
        assert!(note(&filled, None).contains("Heard before names were filled in: \"เปิดคอร์สโค้ดให้หน่อย\""));
    }
}
