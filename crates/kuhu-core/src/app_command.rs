//! Spoken or typed commands that control KuHu itself, in English, Thai, Indonesian, Romanian and French.
//!
//! Only an utterance made up entirely of known commands and polite filler matches, so "stop
//! listening to music" and "hide the notch and open YouTube" still go to the model.
use crate::name::SPOKEN_NAMES;
use crate::thai;
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppCommand {
    StopListening,
    HideOutput,
    StopSpeaking,
    HideNotch,
    ShowNotch,
    OpenWindow,
}
use AppCommand::*;

impl AppCommand {
    /// Name used by the model's `app_control` tool.
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "stop_listening" => Some(StopListening),
            "hide_notch" => Some(HideNotch),
            "show_notch" => Some(ShowNotch),
            "open_window" => Some(OpenWindow),
            _ => None,
        }
    }
}

static PHRASES: LazyLock<Vec<(String, AppCommand)>> = LazyLock::new(|| {
    let mut out = Vec::new();
    let mut add = |command, verbs: &[&str], objects: &[&str], after: &str| {
        for verb in verbs {
            for object in objects {
                out.push((format!("{verb} {object}{after}"), command));
            }
        }
    };

    // "my mic" is left out because it usually means the one in a call.
    let mic = ["mic", "the mic", "your mic", "microphone", "the microphone", "your microphone"];
    let hush = ["stop", "quit", "pause", "no more", "dont", "do not"];
    add(StopListening, &hush[..4], &["listening", "listening to me"], "");
    add(StopListening, &hush[4..], &["listen", "listen to me"], "");
    add(StopListening, &["mute", "turn off", "switch off", "disable"], &mic, "");
    add(StopListening, &["turn", "switch"], &mic, " off");
    add(StopListening, &["mute"], &["yourself"], "");
    add(StopListening, &["turn off", "stop", "exit"], &["voice mode"], "");
    add(StopListening,
        &["berhenti", "stop", "jangan"],
        &["mendengarkan", "mendengar", "dengarkan", "dengerin", "dengar",
          "mendengarkan saya", "mendengarkan aku", "dengarkan saya", "dengarkan aku", "dengerin aku"], "");
    add(StopListening, &["matikan", "matiin", "nonaktifkan"],
        &["mic", "mik", "mikrofon", "microphone", "micnya", "miknya", "mikrofonnya", "mic nya", "mode suara"], "");

    // Spellings the speech models really produce for "notch".
    let notch: Vec<String> = ["notch", "noch", "nutch", "knotch"].iter()
        .flat_map(|n| ["", "the ", "your ", "this ", "that "].map(|the| format!("{the}{n}"))).collect();
    let notch: Vec<&str> = notch.iter().map(String::as_str).collect();
    add(HideNotch, &["hide", "close", "dismiss", "remove", "get rid of", "put away", "turn off"], &notch, "");
    add(HideNotch, &["put", "take"], &notch, " away");
    add(HideNotch, &["turn"], &notch, " off");
    add(HideNotch, &["hide"], &["yourself"], "");
    add(ShowNotch, &["show", "show me", "unhide", "bring back", "restore", "display", "open", "turn on"], &notch, "");
    add(ShowNotch, &["bring"], &notch, " back");
    add(ShowNotch, &["turn"], &notch, " on");

    // Qwen3-ASR writes "note" or "not" for an Indonesian "notch". "Tutup note" and "buka note"
    // are real requests, so those verbs need the exact word.
    let suffixed = |names: &[&str]| -> Vec<String> {
        names.iter().flat_map(|n| ["", "nya", " nya", " ini", " itu"].map(|s| format!("{n}{s}"))).collect()
    };
    let exact = suffixed(&["notch", "noch", "noc"]);
    let heard = suffixed(&["notch", "noch", "noc", "note", "not"]);
    let exact: Vec<&str> = exact.iter().map(String::as_str).collect();
    let heard: Vec<&str> = heard.iter().map(String::as_str).collect();
    add(HideNotch, &["sembunyikan", "sembunyiin", "umpetin", "hilangkan", "hilangin"], &heard, "");
    add(HideNotch, &["tutup", "matikan", "matiin"], &exact, "");
    add(ShowNotch, &["tampilkan", "tampilin", "munculkan", "munculin", "perlihatkan"], &heard, "");
    add(ShowNotch, &["buka"], &exact, "");

    add(OpenWindow, &["open", "show", "show me", "buka", "tampilkan", "deschide", "arata", "ouvre", "montre", "affiche"], SPOKEN_NAMES, "");
    add(OpenWindow, &["open", "show", "show me"],
        &["your window", "your settings", "the app window", "kuhu settings"], "");
    add(OpenWindow, &["buka", "tampilkan"],
        &["aplikasi kuhu", "jendela kuhu", "jendela aplikasi", "pengaturan kuhu"], "");

    // Romanian, without diacritics. "notch-ul" arrives here as "notch ul".
    let notch_ro: Vec<String> = ["notch", "noch", "nutch"].iter()
        .flat_map(|n| ["", "ul", " ul", " ul asta"].map(|s| format!("{n}{s}"))).collect();
    let notch_ro: Vec<&str> = notch_ro.iter().map(String::as_str).collect();
    add(StopListening, &["nu mai", "nu ma mai"], &["asculta"], "");
    add(StopListening, &["opreste", "opreste te din"], &["ascultarea", "ascultat"], "");
    add(StopListening, &["opreste", "inchide", "dezactiveaza"], &["microfonul", "microfon", "modul vocal"], "");
    add(HideNotch, &["ascunde", "inchide"], &notch_ro, "");
    add(ShowNotch, &["arata", "arata mi", "afiseaza"], &notch_ro, "");
    add(OpenWindow, &["deschide", "arata"],
        &["aplicatia kuhu", "fereastra kuhu", "setarile kuhu"], "");

    // French, without accents or apostrophes: "arrête d'écouter" arrives here as "arrete decouter".
    // "Coupe le micro" often means the one in a call, so that verb needs "ton".
    let notch_fr: Vec<String> = ["notch", "noch", "encoche"].iter()
        .flat_map(|n| ["", "le ", "la ", "l", "ton ", "cette "].map(|the| format!("{the}{n}"))).collect();
    let notch_fr: Vec<&str> = notch_fr.iter().map(String::as_str).collect();
    add(StopListening, &["arrete", "arreter", "arretes", "arretez"], &["decouter", "de mecouter", "lecoute"], "");
    add(StopListening, &["necoute", "ne mecoute"], &["plus", "pas"], "");
    add(StopListening, &["coupe", "couper", "coupes", "desactive", "desactiver", "eteins", "eteindre", "ferme"],
        &["ton micro", "ton microphone"], "");
    add(StopListening, &["desactive", "desactiver", "eteins", "eteindre"], &["le micro", "le microphone", "le mode vocal"], "");
    add(HideNotch, &["cache", "cacher", "masque", "masquer", "enleve", "enlever", "ferme", "fermer"], &notch_fr, "");
    add(ShowNotch, &["montre", "montrer", "affiche", "afficher", "remets", "remettre"], &notch_fr, "");
    add(OpenWindow, &["ouvre", "ouvrir", "montre", "affiche", "afficher"],
        &["ta fenetre", "tes parametres", "tes reglages", "la fenetre de kuhu"], "");
    add(HideOutput, &["hide", "dismiss", "close"], &[
        "output", "the output", "the notch output", "notch output", "the reply", "reply", "the answer",
    ], "");
    for phrase in ["done reading", "im done reading", "finished reading"] {
        out.push((phrase.into(), HideOutput));
    }
    for phrase in ["shush", "quiet", "be quiet", "stop speaking", "stop reading aloud"] {
        out.push((phrase.into(), StopSpeaking));
    }
    out
});

const LEADING: &[&str] = &[
    "hey", "ok", "okay", "oh", "alright", "so", "now", "please", "just", "also", "and", "then",
    "can you", "could you", "would you", "will you", "you can", "you could", "go ahead and",
    "i want you to", "i need you to", "id like you to", "i would like you to", "i want the app to",
    "ask the app to", "tell the app to", "have the app", "make the app",
    "oke", "eh", "tolong", "ayo", "coba", "dan", "lalu", "terus", "kemudian", "sekalian", "sekarang",
    "bisa", "bisakah", "kamu", "bisa kamu", "bisakah kamu", "kamu bisa", "saya mau kamu", "aku mau kamu",
    "minta aplikasinya", "suruh aplikasinya", "minta aplikasi", "suruh aplikasi",
    "te rog", "va rog", "poti sa", "hai", "si", "apoi", "acum",
    "tu peux", "peux tu", "est ce que tu peux", "sil te plait", "stp", "svp", "et", "puis", "ensuite", "maintenant", "bon", "alors",
    "faut", "il faut", "essaie de",
];
const TRAILING: &[&str] = &[
    "please", "now", "right now", "for now", "for me", "for a while", "for a bit", "anymore",
    "any more", "again", "too", "as well", "thanks", "thank you", "ok", "okay", "oke",
    "dong", "deh", "ya", "dulu", "sekarang", "lagi", "sebentar", "saja", "aja", "juga", "tolong",
    "makasih", "terima kasih",
    "te rog", "va rog", "acum", "un pic", "putin", "din nou", "mersi", "multumesc",
    "sil te plait", "sil vous plait", "stp", "svp", "maintenant", "un peu", "pour linstant", "encore", "merci",
];

/// Thai commands. "เลือกอ่าน", "ส่วนคำตอบ", "ส้นคำตอบ" and "ปิดใหม่" are what the speech models often write for the
/// words before them.
const THAI: &[(AppCommand, &[&str])] = &[
    (StopSpeaking, &["เงียบ", "หยุดพูด", "เลิกพูด", "อย่าพูด", "หยุดอ่าน", "เลิกอ่าน", "เลือกอ่านได้แล้ว", "ไม่ต้องอ่านออกเสียง", "ไม่ต้องอ่านให้ฟัง"]),
    (HideOutput, &["ซ่อนคำตอบ", "ส่วนคำตอบ", "ส้นคำตอบ", "ปิดคำตอบ", "เอาคำตอบออก", "ซ่อนข้อความ", "ส่วนข้อความ", "อ่านจบแล้ว", "อ่านเสร็จแล้ว"]),
    (StopListening, &["หยุดฟัง", "เลิกฟัง", "ไม่ต้องฟัง", "ปิดไมค์", "ปิดใหม่", "ปิดไมโครโฟน"]),
    (OpenWindow, &["เปิดคู่หู", "เปิดหน้าต่างคู่หู", "เปิดตั้งค่าคู่หู", "เปิดการตั้งค่าคู่หู"]),
];
const THAI_AFTER: &[&str] = &["ไปก่อน", "ก่อน", "ได้แล้ว", "แล้วก็", "แล้ว", "และ", "เดี๋ยวนี้", "ตอนนี้", "สักครู่", "สักพัก", "แป๊บนึง", "แป๊บหนึ่ง", "ไปเลย"];

/// Words that only end the reading while a reply is read aloud. At any other time they stop the task.
/// "เลื่อนอ่าน" and "เลือกอ่าน" are what the speech model writes for "เลิกอ่าน".
const HUSHES: &[&str] = &["เงียบ", "หยุด", "พอแล้ว", "พอได้แล้ว", "พอก่อน", "เลิกอ่าน", "เลื่อนอ่าน", "เลือกอ่าน", "เลิกพูด", "ไม่ต้องอ่าน", "ไม่ต้องหา", "ไม่ต้องพูด", "อย่าพูด", "stop", "quiet", "shush", "enough"];
const HUSH_BEFORE: &[&str] = &["ต้อง", "okay", "ok", "please", "that's", "be"];
const HUSH_AFTER: &[&str] = &["อ่าน", "พูด", "ออกเสียง", "ให้ฟัง", "ได้", "ซะ", "เถอะ", "reading", "talking", "speaking", "it", "that", "now", "please", "thanks", "thank you"];

/// Whether `heard` is someone who wants KuHu to stop reading `spoken` aloud. That is all they say, up to a
/// few letters of KuHu's own voice behind it. In a longer sentence the word has another meaning, as in
/// "หยุดพักผ่อน" (a holiday), and a word that KuHu reads itself doesn't count.
pub fn hushes(heard: &str, spoken: &str) -> bool {
    fn after<'a>(text: &'a str, words: &[&str]) -> Option<&'a str> {
        words.iter().find_map(|w| crate::name::spoken_after(text, w)).map(thai::trim)
    }
    let hushes: Vec<&str> = HUSHES.iter().copied().filter(|w| !thai::has(spoken, w)).collect();
    let mut rest = thai::trim(crate::name::after_name(heard).map_or(heard, |(rest, _)| rest));
    let mut told = false;
    while !rest.is_empty() {
        rest = if let Some(next) = after(rest, &hushes) {
            told = true;
            next
        } else if let Some(next) = after(rest, if told { HUSH_AFTER } else { HUSH_BEFORE })
            .or_else(|| after(rest, if told { THAI_AFTER } else { &[] }))
            .or_else(|| thai::after_politeness(rest).map(thai::trim))
        {
            next
        } else {
            return told && rest.chars().filter(|c| c.is_alphabetic()).count() <= 4;
        };
    }
    told
}

/// The commands of a Thai sentence and what is left of it when the known words are used up.
fn scan_thai(raw: &str) -> (Vec<AppCommand>, &str) {
    let (mut rest, mut commands) = (thai::trim(raw), Vec::new());
    loop {
        let phrase = THAI.iter().flat_map(|(command, all)| all.iter().map(move |p| (*command, p)))
            .filter_map(|(command, p)| Some((command, thai::after(rest, p)?))).min_by_key(|(_, after)| after.len());
        rest = thai::trim(if let Some((command, after)) = phrase {
            commands.push(command);
            after
        } else if let Some(after) = thai::after_politeness(rest).or_else(|| {
            THAI_AFTER.iter().filter(|_| !commands.is_empty()).find_map(|w| thai::after(rest, w))
        }) {
            after
        } else {
            return (commands, rest);
        });
        if rest.is_empty() { return (commands, rest); }
    }
}

struct Scan {
    commands: Vec<AppCommand>,
    /// Whatever is left once the known words are used up.
    rest: String,
    /// Ends in "and" or similar, so more is probably coming.
    dangling: bool,
}

/// Longest entry that `text` starts with, up to a word boundary.
fn longest<'a>(text: &str, entries: impl Iterator<Item = &'a str>) -> Option<usize> {
    entries
        .filter(|e| text.strip_prefix(*e).is_some_and(|rest| rest.is_empty() || rest.starts_with(' ')))
        .map(str::len)
        .max()
}

fn scan(raw: &str) -> Scan {
    let text = crate::french::fold(&crate::romanian::fold(raw)).replace(['\'', '’'], "");
    let words: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let mut rest = words.join(" ");
    let mut commands = Vec::new();
    let mut after_command = false;
    let mut dangling = false;
    loop {
        // On its own this can be a real note. After another app command it is a misheard notch.
        if after_command && longest(&rest, ["hide the note"].into_iter()).is_some() {
            rest = rest.replacen("note", "notch", 1);
        }
        let phrase = longest(&rest, PHRASES.iter().map(|(p, _)| p.as_str()));
        let used = if let Some(len) = phrase {
            commands.extend(PHRASES.iter().find(|(p, _)| p == &rest[..len]).map(|(_, c)| *c));
            dangling = false;
            len
        } else {
            let trailing = if after_command { TRAILING } else { &[] };
            match longest(&rest, trailing.iter().chain(LEADING).chain(SPOKEN_NAMES).copied()) {
                Some(len) => {
                    dangling = !trailing.contains(&&rest[..len]);
                    len
                }
                None => return Scan { commands, rest, dangling },
            }
        };
        after_command |= phrase.is_some();
        rest = rest[used..].trim_start().to_string();
    }
}

/// The app commands in a complete utterance, in order, or `None` if it asks for anything else.
pub fn parse(raw: &str) -> Option<Vec<AppCommand>> {
    if thai::has_thai(raw) {
        let (commands, rest) = scan_thai(raw);
        return (rest.is_empty() && !commands.is_empty()).then_some(commands);
    }
    let scan = scan(raw);
    (scan.rest.is_empty() && !scan.dangling && !scan.commands.is_empty()).then_some(scan.commands)
}

/// Whether unfinished speech could still turn out to be only app commands. Until that is settled
/// it must not start a task, and "stop listening" must not act before "... to music" is heard.
pub fn may_become(raw: &str) -> bool {
    if thai::has_thai(raw) {
        let (_, rest) = scan_thai(raw);
        return rest.is_empty() || THAI.iter().flat_map(|(_, all)| *all).any(|p| thai::after(p, rest).is_some());
    }
    let scan = scan(raw);
    if scan.rest.is_empty() {
        return raw.chars().any(char::is_alphanumeric);
    }
    let trailing = if scan.commands.is_empty() { &[] } else { TRAILING };
    PHRASES.iter().map(|(p, _)| p.as_str())
        .chain(LEADING.iter().chain(SPOKEN_NAMES).chain(trailing).copied())
        .any(|entry| entry.starts_with(&scan.rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_variations_map_to_app_commands() {
        for (text, want) in [
            ("Hide the output, please.", vec![HideOutput]),
            ("Done reading.", vec![HideOutput]),
            ("Quiet!", vec![StopSpeaking]),
            ("Shush and hide the reply.", vec![StopSpeaking, HideOutput]),
            ("Stop listening.", vec![StopListening]),
            ("You can stop listening now.", vec![StopListening]),
            ("Don't listen any more.", vec![StopListening]),
            ("Turn the mic off, please", vec![StopListening]),
            ("Mute yourself", vec![StopListening]),
            ("Hide the notch.", vec![HideNotch]),
            ("Can you please hide the notch for now?", vec![HideNotch]),
            ("Please get rid of the notch.", vec![HideNotch]),
            ("Unhide the nutch.", vec![ShowNotch]),
            ("Bring the notch back", vec![ShowNotch]),
            ("Show the notch again.", vec![ShowNotch]),
            ("Open KuHu.", vec![OpenWindow]),
            ("Could you ask the app to stop listening and hide the notch?", vec![StopListening, HideNotch]),
            ("Stop listening and hide the note.", vec![StopListening, HideNotch]),
            ("Hide the notch, then stop listening", vec![HideNotch, StopListening]),
            ("Berhenti mendengarkan.", vec![StopListening]),
            ("Bisa tolong berhenti mendengarkan sekarang.", vec![StopListening]),
            ("Jangan dengarkan lagi.", vec![StopListening]),
            ("Matiin mic dulu ya", vec![StopListening]),
            ("Tolong sembunyikan notchnya ya", vec![HideNotch]),
            ("tolong sembunyikan note dulu", vec![HideNotch]),
            ("Berhenti dengerin dan sembunyikan note", vec![StopListening, HideNotch]),
            ("Munculkan notnya lagi.", vec![ShowNotch]),
            ("Buka jendela aplikasi.", vec![OpenWindow]),
            ("Nu mai asculta.", vec![StopListening]),
            ("Te rog oprește microfonul", vec![StopListening]),
            ("Ascunde notch-ul, te rog.", vec![HideNotch]),
            ("Nu mai asculta și ascunde notch-ul", vec![StopListening, HideNotch]),
            ("Arată notch-ul din nou", vec![ShowNotch]),
            ("Deschide KuHu", vec![OpenWindow]),
            ("Arrête d'écouter.", vec![StopListening]),
            ("Arrête de m’écouter, s'il te plaît", vec![StopListening]),
            ("N'écoute plus", vec![StopListening]),
            ("Tu peux couper ton micro ?", vec![StopListening]),
            ("Cache le notch", vec![HideNotch]),
            ("Affiche l'encoche", vec![ShowNotch]),
            ("เงียบหน่อยครับ", vec![StopSpeaking]),
            ("เงียบๆ", vec![StopSpeaking]),
            ("หยุดพูดก่อน", vec![StopSpeaking]),
            ("คู่หู หยุดอ่านได้แล้ว", vec![StopSpeaking]),
            ("เลือกอ่านได้แล้ว", vec![StopSpeaking]),
            ("ซ่อนคำตอบให้หน่อย", vec![HideOutput]),
            ("ส้นคำตอบ", vec![HideOutput]),
            ("อ่านจบแล้วครับ", vec![HideOutput]),
            ("หยุดอ่านแล้วซ่อนคำตอบด้วย", vec![StopSpeaking, HideOutput]),
            ("หยุดฟังแป๊บนึง", vec![StopListening]),
            ("ไม่ต้องฟังแล้วครับ", vec![StopListening]),
            ("ช่วยปิดไมค์ให้หน่อย", vec![StopListening]),
            ("เปิดคู่หู", vec![OpenWindow]),
            ("Ouvre tes paramètres", vec![OpenWindow]),
        ] {
            assert_eq!(parse(text), Some(want), "{text}");
            assert!(may_become(text), "{text}");
        }
    }

    #[test]
    fn requests_about_anything_else_are_left_to_the_model() {
        for text in [
            "",
            "Okay",
            "Can you",
            "Stop",
            "Berhenti",
            "Stop listening to music",
            "Berhenti mendengarkan musik",
            "Don't stop listening",
            "Jangan berhenti mendengarkan",
            "Don't hide the notch",
            "How do I hide the notch",
            "Mute my mic",
            "Mute the video",
            "Hide the note",
            "Stop listening and hide the notes",
            "Hide the taskbar",
            "Tutup note",
            "Nu mai asculta muzica",
            "Oprește",
            "Ascunde bara de activități",
            "Ascunde notch-ul și deschide YouTube",
            "Arrête d'écouter la musique",
            "Coupe le micro",
            "Écoute",
            "Cache la barre des tâches",
            "Cache le notch et ouvre YouTube",
            "Ouvre les paramètres",
            "Open settings",
            "Hide the notch and open YouTube",
            "Stop listening and",
            "หยุด",
            "หยุดฟังเพลง",
            "หยุดอ่านข่าวแล้วเปิดเพลง",
            "อย่าเพิ่งหยุดฟัง",
            "เงียบจัง",
            "ปิดเสียง",
            "ปิดคำตอบแล้วเปิด YouTube",
            "คำตอบคืออะไร",
            "ซ่อนแถบงาน",
            "เปิดคู่มือ",
            "ครับ",
        ] {
            assert_eq!(parse(text), None, "{text}");
        }
    }

    #[test]
    fn unfinished_app_commands_are_recognised_without_holding_back_other_requests() {
        for text in ["Hide", "Hide the no", "Could you ask the app", "Stop listening and hide the", "Hide the notch for", "Berhenti dengerin dan", "ช่วยซ่อน", "หยุด", "เปิดคู่"] {
            assert!(may_become(text), "{text}");
        }
        for text in ["", "Open YouTube", "Open calculator", "Close the tab", "Scroll down", "Show me the weather",
            "Stop listening to music", "Hide the notch and open YouTube", "Buka YouTube", "Can you find",
            "Deschide YouTube", "Oprește muzica", "Arată-mi vremea", "เปิดยูทูป", "เปิดเครื่องคิดเลข", "ปิดแท็บ", "หยุดเพลง"] {
            assert!(!may_become(text), "{text}");
        }
    }

    #[test]
    fn a_stop_word_ends_the_reading_when_it_is_all_that_someone_says() {
        let spoken = "ปุ่มนี้ใช้บันทึกไฟล์ที่กำลังแก้ไขอยู่";
        for heard in [
            "หยุด", "เงียบ", "เงียบหน่อย", "เงียบก่อน", "พอแล้วครับ", "ไม่ต้องอ่านแล้ว", "ไม่ต้องหาแล้ว", "เลื่อนอ่านได้แล้ว", "เลิกอ่านได้แล้ว", "หยุดพูดแล้วก็หยุดอ่าน", "เฮ้ คู่หู หยุดอ่านก่อน", "โอเค พอแล้ว ขอบ",
            "หยุดอ่านออกเสียงได้แล้ว", "เงียบเลย", "Stop.", "stop please", "Okay, stop reading now", "That's enough",
        ] {
            assert!(hushes(heard, spoken), "{heard}");
        }
        for heard in [
            "", "ปุ่มนี้ใช้บันทึกไฟล์", "ที่กำลังแก้ไขอยู่", "หยุดพักผ่อนนะ", "แผนวันหยุดพักผ่อน", "วันหยุดนี้ไปไหน", "สามารถหยุดอย่างสมบูรณ์", "ไม่หยุด", "nonstop", "stopwatch", "stop the car over there",
        ] {
            assert!(!hushes(heard, spoken), "{heard}");
        }
        assert!(!hushes("หยุด", "กดปุ่ม **หยุด** เพื่อพักวิดีโอ"), "KuHu reads that word itself");
        assert!(hushes("เงียบ", "กดปุ่ม **หยุด** เพื่อพักวิดีโอ"));
    }

    #[test]
    fn tool_names_are_known() {
        assert_eq!(AppCommand::from_id("hide_notch"), Some(HideNotch));
        assert_eq!(AppCommand::from_id("start_listening"), None, "the model must not turn the mic on");
    }
}
