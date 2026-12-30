//! Finds English names that a Thai speech model wrote down by ear, such as "คลอสโค้ด" for
//! "Claude Code". Both are turned into the sounds a Thai speaker makes and compared.
use std::ops::Range;

/// A name that part of a text sounds like.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundAlike {
    /// The bytes of the text that sound like it.
    pub range: Range<usize>,
    pub name: String,
    /// 1 when every sound is the same.
    pub score: f32,
    /// How many sounds the name has, counting a vowel as a third of a consonant.
    pub weight: f32,
    /// Another name that fits the same words almost as well.
    pub rival: Option<String>,
}

impl SoundAlike {
    /// How much of the text the name explains, for choosing between names. The stricter, the more a
    /// short name that fits well wins over a long one that fits less.
    fn merit(&self, strictness: f32) -> f32 {
        self.weight * (self.score - strictness)
    }
}

/// Consonants are told apart by how a Thai speaker says them: `k t p` for ก ต ป, `K T P` for ข ท พ,
/// `C` for ช (also sh) and `G` for ง. Vowels are only `a e i o u`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sound {
    kind: u8,
    start: usize,
    end: usize,
    /// What it costs to leave it out, or to say it on top.
    weight: f32,
    /// Ends the last syllable of a word. Thai speakers hardly release a stop there.
    closing: bool,
}

impl Sound {
    fn new(kind: u8, start: usize, end: usize) -> Self {
        Self { kind, start, end, weight: weight(kind), closing: false }
    }
}

fn is_vowel(kind: u8) -> bool {
    matches!(kind, b'a' | b'e' | b'i' | b'o' | b'u')
}

fn weight(kind: u8) -> f32 {
    match kind {
        b'a' | b'e' | b'i' | b'o' | b'u' => 0.3,
        b'h' | b'y' | b'w' => 0.5,
        // Thai speakers drop these after another consonant and at the end of a syllable.
        b'r' => 0.45,
        b'l' => 0.6,
        _ => 1.,
    }
}

/// What it costs to hear one sound for another.
fn swap(a: u8, b: u8) -> f32 {
    if a == b {
        return 0.;
    }
    let pair = |x: &[u8], y: &[u8]| (x.contains(&a) && y.contains(&b)) || (x.contains(&b) && y.contains(&a));
    match (is_vowel(a), is_vowel(b)) {
        (true, true) => {
            if pair(b"i", b"e") || pair(b"u", b"o") || pair(b"a", b"oe") { 0.1 } else { 0.2 }
        }
        (false, false) => {
            if pair(b"k", b"K") || pair(b"t", b"T") || pair(b"p", b"P") || pair(b"c", b"C") {
                0.1
            } else if pair(b"r", b"l") || pair(b"s", b"C") {
                0.2
            } else if pair(b"d", b"tT") || pair(b"b", b"pP") || pair(b"s", b"c") || pair(b"n", b"mG") || pair(b"w", b"f") {
                0.3
            } else if pair(b"dtT", b"scC") || pair(b"n", b"lr") || pair(b"f", b"pPb") || pair(b"w", b"b") {
                // The same at the end of a Thai syllable, or close to it.
                0.4
            } else {
                2.
            }
        }
        _ if pair(b"w", b"u") || pair(b"y", b"i") || pair(b"r", b"oe") => 0.2,
        _ => 2.,
    }
}

/// The same for two sounds at the end of a syllable.
fn stops(a: u8, b: u8) -> f32 {
    let is_stop = |c: u8| b"kKtTdpPb".contains(&c);
    if is_stop(a) && is_stop(b) { 0.5 } else { 2. }
}

fn thai_consonant(c: char) -> Option<u8> {
    Some(match c {
        'ก' => b'k',
        'ข' | 'ฃ' | 'ค' | 'ฅ' | 'ฆ' => b'K',
        'ง' => b'G',
        'จ' => b'c',
        'ฉ' | 'ช' | 'ฌ' => b'C',
        'ซ' | 'ศ' | 'ษ' | 'ส' => b's',
        'ญ' | 'ย' => b'y',
        'ด' | 'ฎ' => b'd',
        'ต' | 'ฏ' => b't',
        'ถ' | 'ฐ' | 'ท' | 'ฑ' | 'ธ' | 'ฒ' => b'T',
        'น' | 'ณ' => b'n',
        'บ' => b'b',
        'ป' => b'p',
        'ผ' | 'พ' | 'ภ' => b'P',
        'ฝ' | 'ฟ' => b'f',
        'ม' => b'm',
        'ร' => b'r',
        'ล' | 'ฬ' => b'l',
        'ว' => b'w',
        'ห' | 'ฮ' => b'h',
        _ => return None,
    })
}

/// Marks above, below and after a consonant.
fn is_thai_sign(c: char) -> bool {
    matches!(c, 'ะ'..='ฺ' | 'ๅ' | '็'..='๎')
}

fn thai_sounds(text: &str, offset: usize, out: &mut Vec<Sound>) {
    let letters: Vec<(usize, char)> = text.char_indices().map(|(i, c)| (i + offset, c)).collect();
    let end_of = |i: usize| letters[i].0 + letters[i].1.len_utf8();
    let at = |i: usize| letters.get(i).map(|l| l.1);
    // A vowel that is written before its consonant, and where it is.
    let mut ahead: Option<(&'static [u8], usize)> = None;
    let mut i = 0;
    while i < letters.len() {
        let (start, c) = letters[i];
        let end = end_of(i);
        let mut add = |kinds: &[u8], start: usize| out.extend(kinds.iter().map(|&kind| Sound::new(kind, start, end)));
        match c {
            'เ' | 'แ' => ahead = Some((b"e", start)),
            'โ' => ahead = Some((b"o", start)),
            'ไ' | 'ใ' => ahead = Some((b"ai", start)),
            // "ออ" is one vowel.
            'อ' if ahead.is_none() && at(i + 1) == Some('อ') => {
                out.push(Sound::new(b'o', start, end_of(i + 1)));
                i += 1;
            }
            'อ' => {
                // Carries a vowel at the start of a syllable, and is one itself elsewhere.
                if let Some((kinds, from)) = ahead.take() {
                    add(kinds, from);
                } else if !at(i + 1).is_some_and(|c| is_thai_sign(c) && c != '์') {
                    add(b"o", start);
                }
            }
            'ะ' | 'ั' | 'า' | 'ๅ' => add(b"a", start),
            'ำ' => add(b"am", start),
            'ิ' | 'ี' => add(b"i", start),
            'ึ' | 'ื' | 'ุ' | 'ู' => add(b"u", start),
            '์' => {
                // The letter before it is silent, but it may still tell how the name is spelled.
                if matches!(at(i.wrapping_sub(1)), Some('ิ' | 'ุ')) && out.last().is_some_and(|s| is_vowel(s.kind) && s.start >= offset) {
                    out.pop();
                }
                if let Some(last) = out.last_mut().filter(|s| s.start >= offset) {
                    last.end = end;
                    if !is_vowel(last.kind) {
                        last.weight = 0.1;
                    }
                }
            }
            '0'..='9' => {
                const SPOKEN: [&[u8]; 10] = [b"sun", b"nuG", b"soG", b"sam", b"si", b"ha", b"hok", b"cet", b"pet", b"kao"];
                add(SPOKEN[c as usize - '0' as usize], start);
            }
            _ => {
                if let Some(kind) = thai_consonant(c) {
                    let from = ahead.map_or(start, |(_, from)| from);
                    add(&[kind], from);
                    // The vowel follows a pair such as "คล", unless the second letter ends the syllable.
                    let joins = matches!(at(i + 1), Some('ร' | 'ล' | 'ว'))
                        && at(i + 2).is_some_and(|c| thai_consonant(c).is_some() || c == 'อ' || (is_thai_sign(c) && c != '์'));
                    if !joins || !matches!(kind, b'k' | b'K' | b't' | b'T' | b'p' | b'P' | b'b' | b'f' | b'd' | b's') {
                        if let Some((kinds, _)) = ahead.take() {
                            add(kinds, start);
                        }
                    }
                } else if let Some(last) = out.last_mut().filter(|s| s.start >= offset && is_thai_sign(c)) {
                    last.end = end;
                }
            }
        }
        i += 1;
    }
}

/// How the letters of an abbreviation are said in Thai.
fn letter_name(c: u8) -> &'static [u8] {
    match c {
        b'a' => b"e",
        b'b' => b"bi",
        b'c' => b"si",
        b'd' => b"di",
        b'e' => b"i",
        b'f' => b"ef",
        b'g' => b"ci",
        b'h' => b"eC",
        b'i' => b"ai",
        b'j' => b"ce",
        b'k' => b"Ke",
        b'l' => b"el",
        b'm' => b"em",
        b'n' => b"en",
        b'o' => b"o",
        b'p' => b"Pi",
        b'q' => b"Kiw",
        b'r' => b"a",
        b's' => b"es",
        b't' => b"Ti",
        b'u' => b"yu",
        b'v' => b"wi",
        b'w' => b"dabenyu",
        b'x' => b"eks",
        b'y' => b"way",
        _ => b"set",
    }
}

fn is_spelled_out(word: &str) -> bool {
    let has_vowel = word.bytes().any(|b| b"AEIOUY".contains(&b));
    word.bytes().all(|b| b.is_ascii_uppercase()) && (word.len() == 1 || (word.len() <= 5 && !has_vowel) || word.len() <= 3)
}

/// The sounds of one English word, by the most common spelling rules.
fn english_sounds(word: &str, offset: usize, out: &mut Vec<Sound>) {
    if is_spelled_out(word) {
        for (i, b) in word.bytes().enumerate() {
            let (start, end) = (offset + i, offset + i + 1);
            out.extend(letter_name(b.to_ascii_lowercase()).iter().map(|&kind| Sound::new(kind, start, end)));
        }
        return;
    }
    let low = if word == "&" { "an".into() } else { word.to_ascii_lowercase() };
    // Longest first. A rule with a leading ^ needs the start of the word, one with a trailing $ its end.
    const RULES: &[(&str, &[u8])] = &[
        ("ssion", b"Can"), ("tion", b"Can"), ("sion", b"Can"), ("cial", b"Cian"), ("ture$", b"Coe"), ("ture", b"Coe"),
        ("ique$", b"ik"), ("igh", b"ai"), ("tch", b"C"), ("sch", b"sk"), ("ck", b"k"), ("ch", b"C"), ("sh", b"C"),
        ("ph", b"f"), ("^th", b"d"), ("th", b"T"), ("wh", b"w"), ("^wr", b"r"), ("^kn", b"n"), ("gh", b""),
        ("qu", b"Kw"), ("ng", b"G"), ("nk", b"Gk"), ("dge", b"C"), ("ce$", b"s"), ("ge$", b"C"), ("ces$", b"ses"),
        ("le$", b"en"), ("re$", b"r"), ("es$", b"s"), ("ed$", b"ed"), ("ce", b"se"), ("ci", b"si"), ("cy", b"si"),
        ("ge", b"ce"), ("gi", b"ci"), ("ee", b"i"), ("ea", b"i"), ("ie", b"i"), ("oo", b"u"), ("ou", b"ao"),
        ("ow", b"o"), ("ew", b"iw"), ("au", b"o"), ("aw", b"o"), ("ai", b"e"), ("ay", b"e"), ("ey", b"i"), ("oa", b"o"),
        ("oi", b"oy"), ("oy", b"oy"), ("^x", b"s"), ("x", b"ks"), ("e$", b""), ("y$", b"i"), ("^y", b"y"), ("y", b"i"),
        ("c", b"K"), ("j", b"c"), ("q", b"K"), ("v", b"w"), ("z", b"s"), ("k", b"K"), ("t", b"T"), ("p", b"P"), ("g", b"k"),
    ];
    let first = out.len();
    let mut i = 0;
    while i < low.len() {
        let rest = &low[i..];
        let b = rest.as_bytes()[0];
        // A doubled consonant is one sound.
        if i > 0 && low.as_bytes()[i - 1] == b && !is_vowel(b) && b.is_ascii_alphabetic() {
            if let Some(last) = out.last_mut() { last.end = offset + i + 1; }
            i += 1;
            continue;
        }
        let rule = RULES.iter().find(|(from, _)| {
            let bare = from.trim_start_matches('^').trim_end_matches('$');
            rest.starts_with(bare) && (!from.starts_with('^') || i == 0) && (!from.ends_with('$') || (rest.len() == bare.len() && i > 0))
        });
        let (len, kinds): (usize, &[u8]) = match rule {
            Some((from, kinds)) => (from.trim_start_matches('^').trim_end_matches('$').len(), kinds),
            None => (1, &rest.as_bytes()[..usize::from(b.is_ascii_lowercase())]),
        };
        let (start, end) = (offset + i.min(word.len() - 1), offset + (i + len).min(word.len()));
        out.extend(kinds.iter().map(|&kind| Sound::new(kind, start, end)));
        if kinds.is_empty() && out.len() > first {
            if let Some(last) = out.last_mut() { last.end = end; }
        }
        i += len;
    }
    // A Thai syllable ends in one consonant, so the rest of "prompt" and "connect" is hardly heard.
    let ending = out[first..].iter().rposition(|s| is_vowel(s.kind)).map_or(out.len(), |at| first + at + 1);
    for (i, sound) in out.iter_mut().enumerate().skip(ending) {
        sound.closing = true;
        if i > ending {
            sound.weight *= 0.3;
        }
    }
}

/// Splits Latin letters into words, also inside "DaVinci" and "MaliStudio".
fn latin_words(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut words: Vec<Range<usize>> = Vec::new();
    for (i, b) in bytes.iter().enumerate() {
        if *b == b'&' {
            words.push(i..i + 1);
        }
        if !b.is_ascii_alphabetic() {
            continue;
        }
        let joins = i > 0 && bytes[i - 1].is_ascii_alphabetic() && !(b.is_ascii_uppercase() && bytes[i - 1].is_ascii_lowercase());
        match words.last_mut().filter(|w| joins && w.end == i) {
            Some(word) => word.end = i + 1,
            None => words.push(i..i + 1),
        }
    }
    words
}

fn sounds(text: &str) -> Vec<Sound> {
    let mut out = Vec::new();
    let is_thai = |c: char| ('\u{0E00}'..='\u{0E7F}').contains(&c) || c.is_ascii_digit();
    let mut from = 0;
    while from < text.len() {
        let rest = &text[from..];
        let thai = rest.starts_with(is_thai);
        let len = rest.find(|c: char| is_thai(c) != thai).unwrap_or(rest.len());
        if thai {
            thai_sounds(&rest[..len], from, &mut out);
        } else {
            for word in latin_words(&rest[..len]) {
                english_sounds(&rest[word.clone()], from + word.start, &mut out);
            }
        }
        from += len;
    }
    // The end of one syllable and the start of the next are often written for the same sound.
    for i in 1..out.len() {
        let (a, b) = (out[i - 1], out[i]);
        if !is_vowel(a.kind) && !is_vowel(b.kind) && swap(a.kind, b.kind) <= 0.3 && a.end >= b.start {
            out[i - 1].weight = 0.12;
        }
    }
    out
}

/// Consonants that take a silent ห before them, as in "หน่อย".
fn is_led_by_h(c: char) -> bool {
    matches!(c, 'ง' | 'ญ' | 'น' | 'ม' | 'ย' | 'ร' | 'ล' | 'ว')
}

/// Whether a syllable can begin at a place in the text. Thai marks that nowhere, so this only says
/// yes where a letter has a vowel of its own or nothing before it could hold it.
fn begins_syllable(text: &str, at: usize) -> bool {
    let is_thai = |c: char| ('\u{0E01}'..='\u{0E4E}').contains(&c);
    let Some(c) = text[at..].chars().next().filter(|c| is_thai(*c)) else { return true };
    if is_thai_sign(c) {
        return false;
    }
    let mut back = text[..at].chars().rev();
    let Some(before) = back.next().filter(|c| is_thai(*c)) else { return true };
    if matches!(before, 'เ' | 'แ' | 'โ' | 'ไ' | 'ใ') || (before == 'ห' && is_led_by_h(c)) {
        return false;
    }
    if matches!(c, 'เ' | 'แ' | 'โ' | 'ไ' | 'ใ') || matches!(before, 'ะ' | 'ำ' | 'ๆ') {
        return true;
    }
    let mut next = text[at + c.len_utf8()..].chars();
    let (after, then) = (next.next(), next.next());
    let has_vowel = |c: Option<char>| c.is_some_and(|c| (is_thai_sign(c) && c != '์') || c == 'อ');
    let is_pair = matches!(after, Some('ร' | 'ล' | 'ว')) || (c == 'ห' && after.is_some_and(is_led_by_h));
    if has_vowel(after) || (is_pair && has_vowel(then)) {
        return true;
    }
    // "ชั่นตรง": the syllable before already has its last letter.
    let is_silent = after == Some('์') || then == Some('์');
    !is_silent && thai_consonant(before).is_some() && after.is_some_and(|c| thai_consonant(c).is_some())
        && back.find(|c| !matches!(c, '่'..='๋')).is_some_and(|c| matches!(c, 'ั' | 'า' | 'ิ'..='ู' | '็'))
}

/// The part of `heard` closest to `name`, as the first and last sound and what the difference costs.
fn closest(text: &str, heard: &[Sound], name: &[Sound]) -> Option<(usize, usize, f32)> {
    let free = |j: usize| heard.get(j).is_none_or(|s| (j == 0 || heard[j - 1].start < s.start) && begins_syllable(text, s.start));
    let mut row: Vec<(f32, usize)> = (0..=heard.len()).map(|j| (if free(j) { 0. } else { 99. }, j)).collect();
    for sound in name {
        let mut diagonal = row[0];
        row[0].0 += sound.weight;
        for (j, h) in heard.iter().enumerate() {
            let above = row[j + 1];
            let best = [
                (diagonal.0 + if sound.closing { swap(sound.kind, h.kind).min(stops(sound.kind, h.kind)) } else { swap(sound.kind, h.kind) }, diagonal.1),
                (above.0 + sound.weight, above.1),
                (row[j].0 + h.weight, row[j].1),
            ];
            diagonal = above;
            row[j + 1] = best.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        }
    }
    let (end, &(cost, start)) = row.iter().enumerate().filter(|(j, _)| free(*j)).min_by(|a, b| a.1.0.total_cmp(&b.1.0))?;
    (end > start).then(|| (start, end - 1, cost))
}

/// Every name that part of the text sounds like, best first.
fn candidates<'a>(text: &str, names: impl IntoIterator<Item = &'a str>, least: impl Fn(f32) -> f32) -> Vec<SoundAlike> {
    let heard = sounds(text);
    let mut found: Vec<SoundAlike> = Vec::new();
    for name in names {
        let wanted = sounds(name);
        let weight: f32 = wanted.iter().map(|s| s.weight).sum();
        if weight < 2. {
            continue;
        }
        let Some((first, last, cost)) = closest(text, &heard, &wanted) else { continue };
        let score = 1. - cost / weight;
        if score < least(weight) {
            continue;
        }
        let mut range = heard[first].start..heard[last].end;
        // Signs that make no sound of their own still belong to the last letter.
        while let Some(c) = text[range.end..].chars().next().filter(|c| is_thai_sign(*c)) {
            range.end += c.len_utf8();
        }
        found.push(SoundAlike { range, name: name.to_string(), score, weight, rival: None });
    }
    found
}

/// Where the text sounds like one of the names, best first and without overlaps. `least` is the
/// lowest score that counts for a name of some weight.
pub fn sound_alikes<'a>(text: &str, names: impl IntoIterator<Item = &'a str>, least: impl Fn(f32) -> f32) -> Vec<SoundAlike> {
    let mut kept: Vec<SoundAlike> = Vec::new();
    let mut found = candidates(text, names, least);
    found.sort_by(|a, b| b.merit(0.7).total_cmp(&a.merit(0.7)));
    for one in found {
        // English letters were recognized as such.
        if !crate::thai::has_thai(&text[one.range.clone()]) {
            continue;
        }
        let Some(same) = kept.iter_mut().find(|k| one.range.start < k.range.end && k.range.start < one.range.end) else {
            kept.push(one);
            continue;
        };
        // "Cats" says nothing new about "Cats and Dogs".
        let is_part = |a: &str, b: &str| a.to_ascii_lowercase().contains(&b.to_ascii_lowercase());
        if same.rival.is_none() && one.score > same.score - 0.1 && one.weight > same.weight * 0.7
            && !is_part(&same.name, &one.name) && !is_part(&one.name, &same.name)
        {
            same.rival = Some(one.name);
        }
    }
    kept
}

/// Whether some part of the text sounds enough like one of the names to stand for it.
pub fn mentions<'a>(text: &str, names: impl IntoIterator<Item = &'a str>) -> bool {
    !candidates(text, names, is_possible).is_empty()
}

/// The names that some part of the text may stand for, even if it only sounds a little like them.
pub fn likely<'a>(text: &str, names: impl IntoIterator<Item = &'a str>, most: usize) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let mut all = candidates(text, names, |_| 0.5);
    all.sort_by(|a, b| b.merit(0.45).total_cmp(&a.merit(0.45)));
    for one in all {
        if found.len() < most && !found.iter().any(|f| f.eq_ignore_ascii_case(&one.name)) {
            found.push(one.name);
        }
    }
    found
}

/// Lowest score at which a name takes the place of what was heard. Short names are too easy to hit
/// with an ordinary Thai word.
fn is_sure(weight: f32) -> f32 {
    match weight {
        w if w < 3.3 => f32::INFINITY,
        w if w < 4. => 0.9,
        w if w < 5. => 0.87,
        w if w < 6. => 0.77,
        _ => 0.78,
    }
}

/// Where the text sounds like a name on the screen, or like an app (`apps`) where someone names an app.
fn mentioned(text: &str, on_screen: &[String], apps: &[String], least: fn(f32) -> f32) -> Vec<SoundAlike> {
    const BEFORE_APPS: &[&str] = &["เปิด", "ปิด", "โปรแกรม", "แอป", "แอพ"];
    let names_app = |at: usize| BEFORE_APPS.iter().any(|w| text[..at].trim_end().ends_with(w));
    let mut found = sound_alikes(text, on_screen.iter().map(String::as_str), least);
    for app in sound_alikes(text, apps.iter().map(String::as_str), least) {
        if names_app(app.range.start) && !found.iter().any(|f| f.range.start < app.range.end && app.range.start < f.range.end) {
            found.push(app);
        }
    }
    found.retain(|f| !crate::thai::spells_target(&text[f.range.clone()]));
    found
}

/// Whether the text may contain a name that was not in the word list (`told`) when it was heard, and
/// that `fill_in` would not dare to put there.
pub fn is_doubtful(text: &str, on_screen: &[String], apps: &[String], told: &[String]) -> bool {
    mentioned(text, on_screen, apps, is_possible).into_iter()
        .any(|f| (f.rival.is_some() || f.score < is_sure(f.weight)) && !told.contains(&f.name))
}

/// Puts the names on the screen in the place of words that can hardly be anything else. Returns each
/// change as well.
pub fn fill_in(text: &str, on_screen: &[String], apps: &[String]) -> (String, Vec<(String, String)>) {
    let mut found = mentioned(text, on_screen, apps, is_sure);
    found.retain(|f| f.rival.is_none());
    found.sort_by_key(|f| f.range.start);
    let (mut out, mut changes, mut from) = (String::with_capacity(text.len()), Vec::new(), 0);
    for one in found {
        out.push_str(&text[from..one.range.start]);
        if out.chars().next_back().is_some_and(char::is_alphanumeric) || out.ends_with(is_thai_sign) {
            out.push(' ');
        }
        out.push_str(&one.name);
        from = one.range.end;
        if text[from..].chars().next().is_some_and(char::is_alphanumeric) {
            out.push(' ');
        }
        changes.push((text[one.range].to_string(), one.name));
    }
    out.push_str(&text[from..]);
    (out, changes)
}

/// Lowest score at which a name is worth mentioning to someone who knows what the sentence is about.
pub fn is_possible(weight: f32) -> f32 {
    match weight {
        w if w < 2.6 => f32::INFINITY,
        w if w < 3. => 0.85,
        w if w < 4. => 0.78,
        w if w < 6. => 0.7,
        _ => 0.62,
    }
}

/// English words that Thai speakers use in the middle of a Thai sentence about their computer.
pub const COMMON: &[&str] = &[
    "session", "project", "prompt", "plugin", "extension", "repository", "commit", "push", "pull request", "merge",
    "branch", "clone", "issue", "release", "deploy", "build", "server", "connect", "connected", "connector", "workspace",
    "dashboard", "template", "export", "import", "render", "timeline", "transition", "preview", "layer", "script",
    "terminal", "command", "package", "version", "update", "download", "upload", "install", "private", "public",
    "permission", "account", "subscribe", "playlist", "comment", "notification", "screenshot", "bookmark", "document",
    "Claude", "ChatGPT", "GitHub", "Google", "YouTube", "Facebook", "Discord", "Spotify", "Photoshop", "Visual Studio Code",
];

/// Parts of names that nobody needs to say to find the thing again.
const FURNITURE: &[&str] = &[
    "minimize", "maximize", "restore", "close", "menu", "back", "forward", "refresh", "reload", "home", "more", "options",
    "show", "hide", "sidebar", "toolbar", "navigation", "new", "tab", "tabs", "page", "pages", "running", "group", "items",
    "item", "address", "bar", "button", "window", "pane", "collapsed", "expanded", "unread", "search", "for", "and", "the",
];

/// The English names in the labels of a screen, whole and in the parts people say, in the order they come.
pub fn names<'a>(labels: impl IntoIterator<Item = &'a str>, most: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |name: &str| {
        let name = name.trim_matches(|c: char| !c.is_ascii_alphanumeric());
        let words: Vec<&str> = name.split_whitespace().collect();
        let says_something = words.iter().any(|w| w.len() >= 3 && !FURNITURE.contains(&w.to_ascii_lowercase().as_str()));
        if (1..=6).contains(&words.len()) && says_something && name.len() <= 48 && !out.iter().any(|o| o.eq_ignore_ascii_case(name)) {
            out.push(name.to_string());
        }
    };
    for label in labels {
        let spaced: String = label.chars().map(|c| if matches!(c, '—' | '–' | '·' | '|' | '•' | '(' | ')' | '[' | ']' | '/' | ',' | ':' | '\n') { '\u{1}' } else { c }).collect();
        for part in spaced.split('\u{1}').flat_map(|p| p.split(" - ")) {
            for run in part.split(|c: char| !c.is_ascii()) {
                let mut run = run.trim();
                for lead in ["More options for ", "Show message actions for ", "Show message actions", "New session in ", "rename "] {
                    run = run.strip_prefix(lead).unwrap_or(run);
                }
                // "Audacity 4.0" is only called by its name.
                add(run.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ' '));
                add(run);
            }
        }
    }
    let words: Vec<String> = out.iter().filter(|n| n.contains(' '))
        .flat_map(|n| n.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .filter(|w| w.len() >= 5 && w.chars().all(|c| c.is_ascii_alphabetic()) && !FURNITURE.contains(&w.to_ascii_lowercase().as_str()))
        .collect();
    out.truncate(most);
    for word in words {
        if out.len() < most * 2 && !out.iter().any(|o| o.eq_ignore_ascii_case(&word)) {
            out.push(word);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const LABELS: &[&str] = &[
        "Garden Notes — Claude", "Claude Code", "New session", "More options for A DaVinci Resolve Color Guide", "MaliStudio",
        "Coco's Little Cake Shop", "Connected", "Pull requests", "Audacity 4.0", "Settings", "Commits", "ตั้งค่า",
    ];

    fn filled(text: &str) -> String {
        fill_in(text, &names(LABELS.iter().copied(), 100), &["Photoshop".to_string(), "Bluetooth".to_string()]).0
    }

    #[test]
    fn finds_the_names_in_labels() {
        let found = names(LABELS.iter().copied(), 100);
        for name in ["Garden Notes", "Claude", "Claude Code", "A DaVinci Resolve Color Guide", "DaVinci", "Audacity", "Pull requests"] {
            assert!(found.iter().any(|f| f == name), "{name} in {found:?}");
        }
        assert!(!found.iter().any(|f| f == "New" || f.is_empty()), "{found:?}");
    }

    #[test]
    fn puts_names_in_place_of_what_they_were_heard_as() {
        // The Thai model writes English names like this.
        for (heard, meant) in [
            ("เปิดคอร์สโค้ดให้หน่อย", "เปิด Claude Code ให้หน่อย"),
            ("ไปที่มะลิสตูดิโอ", "ไปที่ MaliStudio"),
            ("กดคอลเล็กเต็ด", "กด Connected"),
            ("โคโค่ส์ Little เค้กช็อป", "Coco's Little Cake Shop"),
            ("เปิดออดาซิตี้หน่อย", "เปิด Audacity หน่อย"),
        ] {
            assert_eq!(filled(heard), meant);
        }
        let (_, changes) = fill_in("เปิดคอร์สโค้ดหน่อย", &names(LABELS.iter().copied(), 100), &[]);
        assert_eq!(changes, [("คอร์สโค้ด".to_string(), "Claude Code".to_string())]);
    }

    #[test]
    fn leaves_ordinary_thai_alone() {
        for text in [
            "เลื่อนลงไปข้างล่างหน่อย", "วันนี้อากาศเป็นยังไงบ้าง", "ครูกำลังเตรียมคำสอนของวันพรุ่งนี้", "ประชากรของประเทศไทยมีกี่คน",
            "พร้อมหรือยังครับ", "ของที่สั่งไว้ไม่น่าจะมาวันนี้", "ลบรูปที่ซ้ำกันออกให้หมด", "คู่แข่งที่มีอยู่ตอนนี้", "ไปที่ดาวน์โหลด", "", " ", "์", "เ",
        ] {
            assert_eq!(filled(text), text);
        }
    }

    #[test]
    fn other_apps_count_only_where_an_app_is_named() {
        assert_eq!(filled("เปิดโฟโต้ช็อปหน่อย"), "เปิด Photoshop หน่อย");
        assert_eq!(filled("ผมใช้โฟโต้ช็อปอยู่"), "ผมใช้โฟโต้ช็อปอยู่");
    }

    #[test]
    fn doubts_only_what_may_be_a_name() {
        let list = names(LABELS.iter().copied(), 100);
        let doubtful = |text: &str, told: &[&str]| is_doubtful(text, &list, &[], &told.iter().map(|t| t.to_string()).collect::<Vec<_>>());
        assert!(doubtful("เปิดคล็อดคลิปหน่อย", &[]));
        assert!(!doubtful("เปิดคล็อดคลิปหน่อย", &["Claude"]), "asked already");
        assert!(!doubtful("เปิดคอร์สโค้ดให้หน่อย", &[]), "sure enough");
        assert!(!doubtful("วันนี้อากาศเป็นยังไงบ้าง", &[]));
    }

    #[test]
    fn suggests_a_few_names_for_the_word_list() {
        let list = names(LABELS.iter().copied(), 100);
        let found = likely("ไปที่เซอร์ชั่น Claude Code หน่อย", list.iter().map(String::as_str).chain(COMMON.iter().copied()), 10);
        assert!(found.len() <= 10 && found.iter().any(|f| f == "session"), "{found:?}");
        assert!(found.iter().any(|f| f == "Claude Code"), "a name that is spelled right must stay in the list: {found:?}");
    }
}
