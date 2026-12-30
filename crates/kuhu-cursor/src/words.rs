//! Finds where Thai text may wrap. Thai is written without spaces between words.
use crate::typography::fit_by;
use std::borrow::Cow;

/// Marks a place where a line may wrap. It has no width and is never drawn.
pub const JOINT: char = '\u{200B}';

/// Adds a `JOINT` between Thai words. Other text stays as it is.
pub fn mark_thai_words(text: &str) -> Cow<'_, str> {
    if !kuhu_core::thai::has_thai(text) {
        return Cow::Borrowed(text);
    }
    let thai = |c: char| matches!(c, '\u{0E01}'..='\u{0E5B}');
    let mut out = String::with_capacity(text.len() + text.len() / 4);
    let mut from = 0;
    for at in dictionary::breaks(text).unwrap_or_else(|| syllable_breaks(text)) {
        let (Some(before), Some(after)) = (text[..at].chars().next_back(), text[at..].chars().next()) else { continue };
        let gap = |c: char| c.is_whitespace() || c == JOINT;
        if (thai(before) || thai(after)) && !gap(before) && !gap(after) {
            out.push_str(&text[from..at]);
            out.push(JOINT);
            from = at;
        }
    }
    out.push_str(&text[from..]);
    Cow::Owned(out)
}

/// Breaks text into lines of at most `width`, without its `**` and backticks. Text past `most`
/// lines is cut with an ellipsis. Lines may contain `JOINT`s.
pub(crate) fn wrap(text: &str, width: f32, most: usize, measure: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in mark_thai_words(&text.replace("**", "").replace('`', "")).lines() {
        let mut line = String::new();
        for spaced in paragraph.split_whitespace() {
            for (i, word) in spaced.split(JOINT).enumerate() {
                let word = fit_by(word, width, measure);
                let gap = if i == 0 { ' ' } else { JOINT };
                let longer = if line.is_empty() { word.clone() } else { format!("{line}{gap}{word}") };
                if measure(&longer) <= width {
                    line = longer;
                } else {
                    lines.push(std::mem::replace(&mut line, word));
                }
            }
        }
        if !line.is_empty() { lines.push(line); }
    }
    if lines.len() > most {
        lines.truncate(most);
        if let Some(last) = lines.last_mut() {
            *last = format!("{}…", fit_by(last, width - measure("…") * 1.5, measure).trim_end_matches('…'));
        }
    }
    lines
}

/// Without a dictionary, a line may wrap inside a word, but never between a letter and its marks.
fn syllable_breaks(text: &str) -> Vec<usize> {
    let mut prev = ' ';
    text.char_indices()
        .filter_map(|(at, c)| {
            let starts = matches!(c, '\u{0E01}'..='\u{0E2E}' | '\u{0E40}'..='\u{0E44}') && !matches!(prev, '\u{0E40}'..='\u{0E44}');
            prev = c;
            (starts && at > 0).then_some(at)
        })
        .collect()
}

#[cfg(not(windows))]
mod dictionary {
    pub fn breaks(_text: &str) -> Option<Vec<usize>> {
        None
    }
}

/// The word dictionary that comes with Windows.
#[cfg(windows)]
mod dictionary {
    use std::ffi::{c_char, c_void};
    use std::sync::LazyLock;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    use windows::core::{s, w};

    /// `UBRK_LINE`
    const LINE: i32 = 2;

    struct Icu {
        open: unsafe extern "C" fn(i32, *const c_char, *const u16, i32, *mut i32) -> *mut c_void,
        next: unsafe extern "C" fn(*mut c_void) -> i32,
        close: unsafe extern "C" fn(*mut c_void),
    }

    /// Looked up by name, because Windows 10 before 1903 has no `icu.dll`.
    static ICU: LazyLock<Option<Icu>> = LazyLock::new(|| unsafe {
        let dll = LoadLibraryExW(w!("icu.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        Some(Icu {
            open: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(GetProcAddress(dll, s!("ubrk_open"))?),
            next: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(GetProcAddress(dll, s!("ubrk_next"))?),
            close: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(GetProcAddress(dll, s!("ubrk_close"))?),
        })
    });

    pub fn breaks(text: &str) -> Option<Vec<usize>> {
        let icu = ICU.as_ref()?;
        // The byte offset of every UTF-16 unit.
        let (mut wide, mut bytes) = (Vec::with_capacity(text.len()), Vec::with_capacity(text.len()));
        for (at, c) in text.char_indices() {
            for unit in c.encode_utf16(&mut [0; 2]) {
                wide.push(*unit);
                bytes.push(at);
            }
        }
        let mut error = 0;
        let mut found = Vec::new();
        unsafe {
            // `wide` outlives the iterator, which only borrows it.
            let iter = (icu.open)(LINE, s!("th").0.cast(), wide.as_ptr(), i32::try_from(wide.len()).ok()?, &mut error);
            if error > 0 || iter.is_null() {
                return None;
            }
            while let Ok(at) = usize::try_from((icu.next)(iter)) {
                found.extend(bytes.get(at).copied().filter(|at| *at > 0));
            }
            (icu.close)(iter);
        }
        Some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thai_words_are_separated_and_other_text_is_untouched() {
        assert!(matches!(mark_thai_words("Opened YouTube"), Cow::Borrowed(_)));
        let text = "วิดีโอที่ยอดวิวเยอะสุดคือ \"The Little Dragon\" มี 1,234 วิว ครับ";
        let marked = mark_thai_words(text);
        assert_eq!(marked.replace(JOINT, ""), text);
        assert!(marked.contains("\"The Little Dragon\"") && marked.contains("1,234"), "{marked}");
        assert!(marked.matches(JOINT).count() >= 4, "{marked}");
        if cfg!(windows) {
            assert!(marked.starts_with("วิดีโอ\u{200B}ที่\u{200B}"), "{marked}");
        }
    }

    #[test]
    fn without_a_dictionary_marks_stay_with_their_letter() {
        let text = "ปุ่มนี้เปิดไฟล์ได้";
        let parts: Vec<_> = {
            let mut ends = syllable_breaks(text);
            ends.push(text.len());
            let mut from = 0;
            ends.into_iter().map(|end| { let part = &text[from..end]; from = end; part }).collect()
        };
        assert_eq!(parts.concat(), text);
        for part in parts {
            let first = part.chars().next().unwrap();
            assert!(!matches!(first, '\u{0E30}'..='\u{0E3A}' | '\u{0E45}'..='\u{0E4E}'), "{part}");
        }
    }
}
