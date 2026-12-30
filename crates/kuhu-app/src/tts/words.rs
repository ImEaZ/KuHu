//! Turns a reply into what is said: without its markup, and cut up so that each voice gets the words of
//! its own language.
use kuhu_core::thai::has_thai;
use kuhu_voice::SpokenLanguage::{self, Default as Native, English, Thai};

#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub words: String,
    pub language: SpokenLanguage,
    /// Silence after it, in milliseconds.
    pub pause: usize,
}

/// Between two voices in one sentence, at a comma or bracket, and at the end of a sentence or a line.
const JOIN: usize = 60;
const BREATH: usize = 180;
const STOP: usize = 360;

const KEYS: &[(&str, &str)] = &[
    ("ctrl", "Control"), ("esc", "Escape"), ("del", "Delete"), ("ins", "Insert"), ("win", "Windows"), ("cmd", "Command"), ("pgup", "Page Up"), ("pgdn", "Page Down"), ("prtsc", "Print Screen"),
];

/// "5GB" is a number and a unit, but "4K", "3D" and "MP4" are names.
const UNITS: &[&str] = &["b", "kb", "mb", "gb", "tb", "kib", "mib", "gib", "px", "pt", "fps", "ms", "km", "cm", "mm", "kg", "hz", "khz", "mhz", "ghz", "mbps", "gbps", "kbps", "mah"];

pub fn pieces(reply: &str) -> Vec<Piece> {
    let lines = plain(reply);
    let letters = |pick: fn(char) -> bool| lines.iter().flat_map(|l| l.chars()).filter(|c| pick(*c)).count();
    let (thai, latin) = (letters(|c| matches!(c, '\u{0E01}'..='\u{0E2E}')), letters(is_latin));
    let mut out = Vec::new();
    for line in &lines {
        if !has_thai(line) {
            let language = if latin == 0 { if thai == 0 { Native } else { Thai } } else { English };
            push(&mut out, line, language);
        } else {
            // A number belongs to the language around it.
            split(&mut out, line, latin > 3 * thai);
        }
        if let Some(last) = out.last_mut() { last.pause = STOP; }
    }
    out
}

fn is_latin(c: char) -> bool {
    c.is_ascii_alphabetic() || matches!(c, '\u{C0}'..='\u{24F}')
}

fn push(out: &mut Vec<Piece>, words: &str, language: SpokenLanguage) {
    let words = words.trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | ';' | '-' | '/' | '+' | '(' | ')'));
    if !words.chars().any(char::is_alphanumeric) {
        return;
    }
    let words = if language == English { english(words) } else { words.to_owned() };
    out.push(Piece { words, language, pause: JOIN });
}

/// One line with words of both languages.
fn split(out: &mut Vec<Piece>, line: &str, english_numbers: bool) {
    // English words that only have spaces and commas between them stay together.
    let mut run: Option<(usize, usize)> = None;
    let mut from = 0;
    let gap = |out: &mut Vec<Piece>, between: &str| {
        let marks = between.trim_end().ends_with([',', ':', ';', '(', ')', '-', '/']) || between.trim_start().starts_with([',', ':', ';', '(', ')', '-']);
        if let Some(last) = out.last_mut() && marks { last.pause = last.pause.max(BREATH); }
        push(out, between, Thai);
        if let Some(last) = out.last_mut() {
            if between.trim_end().ends_with(['.', '!', '?']) { last.pause = STOP } else if marks { last.pause = last.pause.max(BREATH) }
        }
    };
    for (start, end) in latin_words(line, english_numbers) {
        run = Some(match run {
            Some((first, last)) if line[last..start].chars().all(|c| c.is_whitespace() || matches!(c, ',' | ';' | '/' | '-')) => (first, end),
            Some((first, last)) => {
                push(out, &line[first..last], English);
                gap(out, &line[last..start]);
                from = start;
                (start, end)
            }
            None => {
                gap(out, &line[from..start]);
                from = start;
                (start, end)
            }
        });
    }
    if let Some((first, last)) = run {
        push(out, &line[first..last], English);
        from = last;
    }
    gap(out, &line[from..]);
}

/// Where the words with Latin letters are.
fn latin_words(line: &str, english_numbers: bool) -> Vec<(usize, usize)> {
    let inside = |c: char| is_latin(c) || c.is_ascii_digit() || matches!(c, '\'' | '’' | '&' | '-' | '_' | '@' | '.' | '+' | '#' | '/' | ':' | '\\');
    let mut out = Vec::new();
    let mut chars = line.char_indices().peekable();
    while let Some((start, c)) = chars.next() {
        if !inside(c) { continue; }
        let mut end = start + c.len_utf8();
        while let Some((at, c)) = chars.next_if(|(_, c)| inside(*c)) { end = at + c.len_utf8(); }
        let word = &line[start..end];
        let word = word.trim_end_matches(['.', ':', '-', '/', '\'', '’', '&']);
        let end = start + word.len();
        let lead = word.len() - word.trim_start_matches(['-', '/', '\'', '’', '&', ':', '+', '#']).len();
        let (mut start, word) = (start + lead, &word[lead..]);
        // The Thai voice says the number of "5GB" and the English one the unit.
        let digits = word.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(word.len());
        if digits > 0 && !english_numbers && UNITS.contains(&word[digits..].to_ascii_lowercase().as_str()) { start += digits; }
        if line[start..end].chars().any(is_latin) || english_numbers && start < end { out.push((start, end)); }
    }
    out
}

/// Names of keys in full, and no signs that would be read out.
fn english(words: &str) -> String {
    let mut out = String::new();
    for word in words.split_whitespace() {
        let word = if word.ends_with('+') { word.to_owned() } else { word.replace('+', " ") };
        let word = if word.contains(|c: char| c.is_ascii_digit()) { word } else { word.replace('/', " ") };
        for part in word.replace(['_', '\\'], " ").split(' ').filter(|p| !p.is_empty()) {
            let bare = part.trim_end_matches([',', '.']);
            let key = KEYS.iter().find(|(short, _)| bare.eq_ignore_ascii_case(short)).map(|(_, full)| *full);
            if !out.is_empty() { out.push(' '); }
            out += key.unwrap_or(bare);
            out += &part[bare.len()..];
        }
    }
    out
}

/// The lines of a reply without markup, code blocks, emojis and addresses.
fn plain(reply: &str) -> Vec<String> {
    let (mut out, mut code) = (Vec::new(), false);
    for line in reply.lines().map(str::trim) {
        if line.starts_with("```") || line.starts_with("~~~") {
            code = !code;
            continue;
        }
        if code { continue; }
        let line = line.trim_start_matches(['#', '>', ' ']);
        let line = ["- [ ] ", "- [x] ", "- ", "* ", "+ ", "• "].iter().find_map(|b| line.strip_prefix(b)).unwrap_or(line);
        let line = readable(&without_links(line));
        if line.chars().any(char::is_alphanumeric) { out.push(line); }
    }
    out
}

/// `[text](address)` becomes its text, and an address only the name of the site.
fn without_links(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find(['[', 'h']) {
        let (before, here) = rest.split_at(at);
        out += before;
        let link = here.strip_prefix('[').and_then(|l| l.split_once("](")).and_then(|(text, l)| Some((text, l.split_once(')')?.1)));
        if let Some((text, after)) = link.filter(|(text, _)| !text.contains(']')) {
            if out.ends_with('!') { out.pop(); }
            out += text;
            rest = after;
        } else if let Some(address) = here.strip_prefix("https://").or_else(|| here.strip_prefix("http://")) {
            let end = address.find(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | '"' | ',') || has_thai(&c.to_string())).unwrap_or(address.len());
            let site = address[..end].split(['/', '?', '#']).next().unwrap_or_default();
            out += site.trim_start_matches("www.").trim_end_matches('.');
            rest = &address[end..];
        } else {
            let next = here.chars().next().map_or(0, char::len_utf8);
            out += &here[..next];
            rest = &here[next..];
        }
    }
    out + rest
}

fn readable(line: &str) -> String {
    let line = line.replace("**", "").replace("__", "").replace("~~", "").replace("°C", " องศาเซลเซียส").replace("°F", " องศาฟาเรนไฮต์");
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let spaced = out.ends_with(' ') || out.is_empty();
        let next = chars.peek().is_none_or(|n| n.is_whitespace());
        match c {
            '`' | '"' | '“' | '”' | '\u{200B}'..='\u{200D}' | '\u{FE0F}' => {}
            '*' if !(spaced && next) => {}
            // A way through menus: "File > Save As".
            '>' | '›' | '»' if spaced && next => comma(&mut out),
            '→' | '➜' | '⇒' | '|' => comma(&mut out),
            '–' | '—' | '-' if spaced && next => comma(&mut out),
            '…' => out.push('.'),
            '\u{2190}'..='\u{2BFF}' | '\u{1F000}'..='\u{1FAFF}' => out.push(' '),
            c => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches([',', ' ']).to_owned()
}

fn comma(out: &mut String) {
    let end = out.trim_end().len();
    out.truncate(end);
    if !out.is_empty() && !out.ends_with(',') { out.push(','); }
    out.push(' ');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(reply: &str) -> Vec<(String, char)> {
        pieces(reply).into_iter().map(|p| (p.words, match p.language { Thai => 'T', English => 'E', Native => 'N' })).collect()
    }

    fn check(reply: &str, want: &[(&str, char)]) {
        let want: Vec<_> = want.iter().map(|(w, l)| (w.to_string(), *l)).collect();
        assert_eq!(said(reply), want, "{reply}");
    }

    #[test]
    fn each_voice_gets_the_words_of_its_language() {
        check("เปิด **YouTube** ให้แล้วครับ คลิปที่ยอดวิวเยอะที่สุดคือ *The Little Dragon* มี 1.2 ล้านวิว", &[
            ("เปิด", 'T'), ("YouTube", 'E'), ("ให้แล้วครับ คลิปที่ยอดวิวเยอะที่สุดคือ", 'T'), ("The Little Dragon", 'E'), ("มี 1.2 ล้านวิว", 'T'),
        ]);
        check("กด `Ctrl+Shift+S` แล้วเลือก File > Save As", &[("กด", 'T'), ("Control Shift S", 'E'), ("แล้วเลือก", 'T'), ("File, Save As", 'E')]);
        check("พอร์ต HDMI/USB และ F5, MP4", &[("พอร์ต", 'T'), ("HDMI USB", 'E'), ("และ", 'T'), ("F5, MP4", 'E')]);
        check("ไฟล์นี้ใหญ่ 5GB เล่นแบบ 4K ได้ วันนี้ 32°C ถึง 10:30 น.", &[
            ("ไฟล์นี้ใหญ่ 5", 'T'), ("GB", 'E'), ("เล่นแบบ", 'T'), ("4K", 'E'), ("ได้ วันนี้ 32 องศาเซลเซียส ถึง 10:30 น.", 'T'),
        ]);
        check("Found 3 files in Downloads.", &[("Found 3 files in Downloads.", 'E')]);
        check("The label ไฟล์ means File in all 3 of the menus.", &[("The label", 'E'), ("ไฟล์", 'T'), ("means File in all 3 of the menus", 'E')]);
        check("เสร็จแล้ว\n42", &[("เสร็จแล้ว", 'T'), ("42", 'T')]);
        check("Готово", &[("Готово", 'N')]);
    }

    #[test]
    fn markup_code_emojis_and_addresses_are_not_read() {
        check("## วิธีทำ\n1. เปิดไฟล์ 📁\n- ดูที่ [คู่มือ](https://a.b/c)\n```\nlet x = 1;\n```\n> จบแล้ว ✅", &[
            ("วิธีทำ", 'T'), ("1. เปิดไฟล์", 'T'), ("ดูที่ คู่มือ", 'T'), ("จบแล้ว", 'T'),
        ]);
        check("ดูต่อได้ที่ https://www.github.com/ImEaZ/KuHu?tab=readme นะครับ", &[("ดูต่อได้ที่", 'T'), ("github.com", 'E'), ("นะครับ", 'T')]);
        check("| ชื่อ | ราคา |\n|---|---|\n| หมู | 120 |", &[("ชื่อ, ราคา", 'T'), ("หมู, 120", 'T')]);
        check("report_final.pdf พร้อมแล้ว", &[("report final.pdf", 'E'), ("พร้อมแล้ว", 'T')]);
        for nothing in ["", "```\nx\n```", "…", "---", "👍"] {
            check(nothing, &[]);
        }
    }

    #[test]
    fn pauses_follow_the_punctuation() {
        let pauses: Vec<_> = pieces("ขั้นแรก: Settings (ตั้งค่า) อยู่ใน File ครับ.\nจบ").iter().map(|p| p.pause).collect();
        assert_eq!(pauses, [BREATH, BREATH, BREATH, JOIN, STOP, STOP]);
    }

    #[test]
    fn long_replies_keep_every_word() {
        let reply = "คำตอบ word ตัวอย่าง 12 รายการ ".repeat(400);
        let letters = |s: &str| s.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        assert_eq!(letters(&pieces(&reply).iter().map(|p| p.words.as_str()).collect::<String>()), letters(&reply));
    }
}
