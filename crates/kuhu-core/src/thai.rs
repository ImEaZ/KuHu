//! Thai command phrases, mapped onto the English ones the local matchers already know.
//!
//! Thai is written without spaces between words, so nothing here relies on word boundaries. Tables
//! are compared without spaces, tone marks and silent-letter marks, which speech models often get
//! wrong. Every function ignores text without Thai characters. Only matchers use the result. The
//! model always receives the user's own words.

/// Phrases that mean the same thing as a whole utterance.
const PHRASES: &[(&str, &[&str])] = &[
    // "พอ" alone also starts sentences ("พอเปิดเสร็จ..."), so it is not a stop word.
    (
        "stop",
        &[
            "หยุด", "หยุดก่อน", "หยุดเลย", "หยุดเดี๋ยวนี้", "หยุดทำ", "หยุดทำงาน", "พอแล้ว", "พอก่อน", "พอได้แล้ว",
            "เลิก", "สต็อป",
        ],
    ),
    // The speech model sometimes writes "ยกเลิศ" or "หยุดเลิก" for it.
    ("cancel", &["ยกเลิก", "ยกเลิศ", "หยุดเลิก", "ยกเลิกเลย", "ยกเลิกก่อน", "แคนเซิล", "แคนเซล"]),
    ("stop everything", &["หยุดทั้งหมด", "หยุดทุกอย่าง", "ยกเลิกทั้งหมด", "ยกเลิกทุกอย่าง"]),
    (
        "wait",
        &[
            "รอ", "รอก่อน", "รอเดี๋ยว", "รอแป๊บ", "รอแป๊บนึง", "รอสักครู่", "เดี๋ยว", "เดี๋ยวก่อน", "แป๊บนึง", "แป๊บ",
            "อย่าเพิ่ง",
        ],
    ),
    (
        "scratch that",
        &["ไม่เอาอันนี้", "ไม่เอาอันนั้น", "ยกเลิกอันนี้", "ยกเลิกอันนั้น", "ยกเลิกงานนี้", "ลืมอันนั้นไป"],
    ),
    (
        "never mind",
        &["ไม่เอาแล้ว", "ไม่ต้องแล้ว", "ไม่ต้องทำแล้ว", "ไม่เป็นไร", "ไม่เป็นไรแล้ว", "ช่างมัน", "ช่างเถอะ"],
    ),
    ("cancel previous task", &["ยกเลิกงานก่อนหน้า", "ยกเลิกงานที่แล้ว", "ยกเลิกงานเก่า"]),
    ("cancel first task", &["ยกเลิกงานแรก"]),
    ("continue", &["ทำต่อ", "ทำต่อเลย", "ต่อเลย", "ไปต่อ", "ดำเนินการต่อ"]),
    ("yes", &["ใช่", "ใช่แล้ว", "ถูกต้อง"]),
    ("no", &["ไม่", "ไม่ใช่", "ไม่เอา"]),
    ("okay", &["โอเค", "ตกลง", "ได้", "ได้เลย"]),
    (
        "go back",
        &["กลับ", "กลับไป", "ย้อนกลับ", "ถอยกลับ", "กลับไปหน้าก่อน", "กลับไปหน้าที่แล้ว", "กลับหน้าก่อนหน้า", "ย้อนกลับไปหน้าก่อน"],
    ),
    ("go forward", &["ไปข้างหน้า", "เดินหน้า"]),
    ("refresh page", &["รีเฟรช", "รีเฟรชหน้า", "รีเฟรชหน้านี้", "รีโหลด", "โหลดใหม่", "โหลดหน้าใหม่", "โหลดหน้านี้ใหม่"]),
    ("close tab", &["ปิดแท็บ", "ปิดแท็บนี้", "ปิดแท็ป", "ปิดแท็ปนี้"]),
    ("new tab", &["แท็บใหม่", "เปิดแท็บใหม่", "เพิ่มแท็บใหม่", "แท็ปใหม่", "เปิดแท็ปใหม่"]),
    ("next tab", &["แท็บถัดไป", "แท็บต่อไป", "ไปแท็บถัดไป", "ไปแท็บต่อไป", "สลับแท็บ"]),
    ("previous tab", &["แท็บก่อนหน้า", "แท็บก่อน", "แท็บที่แล้ว", "กลับไปแท็บก่อนหน้า", "กลับไปแท็บที่แล้ว", "กลับไปแท็บก่อน"]),
    ("reopen closed tab", &["เปิดแท็บที่ปิดไป", "เปิดแท็บที่เพิ่งปิด", "เปิดแท็บที่เพิ่งปิดไป", "เปิดแท็บล่าสุดที่ปิด"]),
    ("undo", &["เลิกทำ", "อันดู", "ยกเลิกการกระทำล่าสุด"]),
    ("redo", &["ทำซ้ำ", "รีดู"]),
    ("copy", &["คัดลอก", "คัดลอกอันนี้", "ก๊อปปี้", "ก๊อป", "ก๊อปปี้อันนี้"]),
    ("paste", &["วาง", "วางตรงนี้", "วางที่นี่", "แปะ", "แปะตรงนี้"]),
    ("cut", &["ตัด", "ตัดอันนี้"]),
    ("select all", &["เลือกทั้งหมด"]),
    ("save", &["บันทึก", "บันทึกไฟล์", "บันทึกไฟล์นี้", "เซฟ", "เซฟไฟล์", "เซฟไฟล์นี้"]),
    ("zoom in", &["ซูมเข้า", "ซูมเข้าไป"]),
    ("zoom out", &["ซูมออก", "ซูมออกมา"]),
    ("reset zoom", &["รีเซ็ตซูม", "ขนาดปกติ"]),
    ("find on page", &["ค้นหาในหน้านี้", "หาในหน้านี้"]),
    ("press enter", &["กดเอนเทอร์", "กด enter"]),
    ("press escape", &["กดเอสเคป", "กด escape", "กด esc"]),
    ("volume up", &["เพิ่มเสียง", "เพิ่มเสียงขึ้น", "เพิ่มเสียงอีก", "เร่งเสียง", "เร่งเสียงขึ้น", "เสียงดังขึ้น"]),
    ("volume down", &["ลดเสียง", "ลดเสียงลง", "ลดเสียงอีก", "เบาเสียง", "เบาเสียงลง", "หรี่เสียง"]),
    ("mute", &["ปิดเสียง"]),
    ("unmute", &["เปิดเสียง"]),
    ("pause video", &["หยุดเพลง", "หยุดเพลงก่อน", "หยุดวิดีโอ", "หยุดคลิป", "พักวิดีโอ", "หยุดเล่น"]),
    ("play video", &["เล่นต่อ", "เล่นวิดีโอ", "เล่นวิดีโอต่อ", "เล่นเพลงต่อ", "เล่นคลิปต่อ"]),
    ("next track", &["เพลงถัดไป", "เพลงต่อไป", "ข้ามเพลง", "ข้ามเพลงนี้"]),
    ("previous track", &["เพลงก่อนหน้า", "เพลงที่แล้ว"]),
    ("minimize window", &["ย่อหน้าต่าง", "ย่อหน้าต่างนี้", "พับหน้าต่าง", "พับจอ", "ย่อจอ"]),
    ("maximize window", &["ขยายหน้าต่าง", "ขยายหน้าต่างนี้", "ขยายเต็มจอ"]),
];

const SCROLL_VERBS: &[&str] = &["เลื่อนหน้าจอ", "เลื่อนหน้า", "เลื่อนจอ", "เลื่อน", "สกรอล", "สโครล", "ไถหน้าจอ", "ไถจอ", "ไถ"];

const SCROLL: &[(&str, &[&str])] = &[
    ("scroll down", &["ลง", "ลงไป", "ลงมา", "ลงอีก", "ลงไปอีก", "ลงล่าง", "ลงข้างล่าง", "ลงด้านล่าง", "ลงไปข้างล่าง"]),
    (
        "scroll down a bit",
        &["ลงนิดหน่อย", "ลงนิดนึง", "ลงนิดหนึ่ง", "ลงนิดเดียว", "ลงอีกนิด", "ลงอีกนิดนึง", "ลงอีกหน่อย", "ลงเล็กน้อย"],
    ),
    ("scroll up", &["ขึ้น", "ขึ้นไป", "ขึ้นมา", "ขึ้นอีก", "ขึ้นไปอีก", "ขึ้นบน", "ขึ้นข้างบน", "ขึ้นด้านบน", "ขึ้นไปข้างบน"]),
    (
        "scroll up a bit",
        &["ขึ้นนิดหน่อย", "ขึ้นนิดนึง", "ขึ้นนิดหนึ่ง", "ขึ้นนิดเดียว", "ขึ้นอีกนิด", "ขึ้นอีกนิดนึง", "ขึ้นอีกหน่อย", "ขึ้นเล็กน้อย"],
    ),
    ("scroll left", &["ซ้าย", "ไปซ้าย", "ไปทางซ้าย"]),
    ("scroll right", &["ขวา", "ไปขวา", "ไปทางขวา"]),
    ("scroll to the top", &["ขึ้นบนสุด", "ขึ้นไปบนสุด", "ไปบนสุด", "ขึ้นสุด"]),
    ("scroll to the bottom", &["ลงล่างสุด", "ลงไปล่างสุด", "ไปล่างสุด", "ลงสุด"]),
];

const OPEN_VERBS: &[&str] = &["เปิดหน้า", "เปิด", "เข้าไปที่", "เข้าไป", "เข้า", "ไปที่", "รัน"];

const RETURN_VERBS: &[&str] = &["กลับไปที่", "กลับไป", "สลับไปที่", "สลับไป"];

const SEARCH_VERBS: &[&str] = &["ค้นหา", "ค้น", "เสิร์ช", "เซิร์ช"];

/// Words that say what kind of thing follows: "เปิดโปรแกรม Notepad".
const KINDS: &[&str] = &["แอปพลิเคชัน", "แอป", "แอพ", "โปรแกรม", "เว็บไซต์", "เว็บ"];

const TARGETS: &[(&str, &[&str])] = &[
    ("calculator", &["เครื่องคิดเลข", "เครื่องคำนวณ"]),
    ("notepad", &["โน้ตแพด", "โน้ตแพดด์", "โน้ตแพทย์"]),
    ("explorer", &["ตัวจัดการไฟล์", "ไฟล์เอ็กซ์พลอเรอร์"]),
    ("settings", &["การตั้งค่า", "ตั้งค่า"]),
    ("terminal", &["เทอร์มินัล"]),
    ("paint", &["เพ้นท์", "เพนต์", "โปรแกรมวาดรูป", "โปรแกรมวาดภาพ"]),
    ("blender", &["เบลนเดอร์"]),
    ("spotify", &["สปอติฟาย", "สปอติฟาย์"]),
    ("discord", &["ดิสคอร์ด"]),
    ("steam", &["สตีม"]),
    ("line", &["ไลน์"]),
    ("word", &["เวิร์ด"]),
    ("excel", &["เอ็กเซล", "เอ็กเซลล์"]),
    ("powerpoint", &["พาวเวอร์พอยต์", "พาวเวอร์พอยท์"]),
    ("google chrome", &["โครม", "กูเกิลโครม", "google โครม", "chrome"]),
    ("browser", &["เบราว์เซอร์", "บราวเซอร์", "เบราเซอร์"]),
    ("downloads", &["ดาวน์โหลด", "ดาวโหลด"]),
    ("documents", &["เอกสาร", "เอกสารของฉัน"]),
    ("desktop", &["เดสก์ท็อป", "เดสท็อป"]),
    ("kuhu", &["คู่หู"]),
    ("youtube", &["ยูทูบ", "ยูทูป"]),
    ("google", &["กูเกิล", "กูเกิ้ล"]),
    ("google docs", &["กูเกิลด็อก", "กูเกิลด็อกส์", "google ด็อก"]),
    ("google sheets", &["กูเกิลชีต", "กูเกิลชีท"]),
    ("google slides", &["กูเกิลสไลด์"]),
    ("google drive", &["กูเกิลไดรฟ์"]),
    ("google maps", &["กูเกิลแมพ", "กูเกิลแมป", "กูเกิลแมปส์"]),
    ("gmail", &["จีเมล", "จีเมล์"]),
    ("github", &["กิตฮับ", "กิทฮับ"]),
    ("facebook", &["เฟซบุ๊ก", "เฟซบุ๊ค", "เฟสบุ๊ก", "เฟสบุ๊ค"]),
    ("instagram", &["อินสตาแกรม", "ไอจี"]),
    ("tiktok", &["ติ๊กต็อก", "ติ๊กต๊อก"]),
    ("twitter", &["ทวิตเตอร์"]),
    ("netflix", &["เน็ตฟลิกซ์", "เน็ตฟลิก"]),
    ("whatsapp", &["วอตส์แอป", "วอทส์แอป"]),
    ("chatgpt", &["แชตจีพีที", "แชทจีพีที"]),
    ("wikipedia", &["วิกิพีเดีย"]),
];

/// What may follow "โฟลเดอร์". "เปิดเพลง" asks for music, not for the folder.
const FOLDERS: &[(&str, &[&str])] = &[
    ("downloads", &["ดาวน์โหลด", "ดาวโหลด", "downloads", "download"]),
    ("documents", &["เอกสาร", "documents"]),
    ("desktop", &["เดสก์ท็อป", "desktop"]),
    ("pictures", &["รูปภาพ", "รูป", "ภาพ", "pictures"]),
    ("videos", &["วิดีโอ", "videos"]),
    ("music", &["เพลง", "music"]),
];

/// Openings that decide how the rest of the sentence relates to the running task. Longer ones first.
/// They are matched with their tone marks, because "ใช่" (yes) and "ใช้" (use) differ only there.
const LEADS: &[(&str, &str)] = &[
    ("ระหว่างที่รอ", "in the meantime"),
    ("ระหว่างรอ", "in the meantime"),
    ("ระหว่างนั้น", "in the meantime"),
    ("ระหว่างนี้", "in the meantime"),
    ("หลังจากนั้น", "and then"),
    ("แล้วจากนั้น", "and then"),
    ("จากนั้น", "and then"),
    ("แล้วค่อย", "and then"),
    ("แล้วก็", "and"),
    ("แล้ว", "then"),
    ("และ", "and"),
    ("ไม่เอาแล้ว", "scratch that"),
    ("ไม่ต้องแล้ว", "scratch that"),
    ("ช่างมัน", "scratch that"),
    ("ช่างเถอะ", "scratch that"),
    ("ยกเลิกอันนี้", "scratch that"),
    ("ยกเลิกอันนั้น", "scratch that"),
    ("เดี๋ยวก่อน", "wait"),
    ("รอก่อน", "wait"),
    ("ผมหมายถึง", "i mean"),
    ("ฉันหมายถึง", "i mean"),
    ("หมายถึง", "i mean"),
    ("เปลี่ยนเป็น", "make it"),
    ("เปลี่ยน", "change the"),
    ("ทำให้เป็น", "make it"),
    ("ทำให้มัน", "make it"),
    ("ให้มัน", "make it"),
    ("ขอเป็น", "make it"),
    ("เอาเป็น", "make it"),
    ("ใช้", "use"),
    ("แต่", "but"),
    ("พร้อม", "with"),
    // A sentence that starts with a negation restricts the running task. It is not a new one.
    ("ไม่ต้อง", "but don't"),
    ("อย่า", "but don't"),
    ("ไม่", "but not"),
];

/// Longer words that only look like one of the openings above.
const NOT_LEADS: &[&str] = &["อย่าง", "แต่ง", "แต่ละ", "แล้วแต่"];

const FILLERS: &[&str] = &[
    "รบกวนช่วย", "รบกวน", "กรุณา", "โปรด", "ช่วย", "ผมอยากให้", "ฉันอยากให้", "อยากให้", "เอ่อ", "เออ", "อ่า", "อืม",
    "อือ", "โอเค", "เอาล่ะ", "งั้น", "คือว่า", "คือ", "แบบว่า", "เฮ้", "สวัสดี", "ลอง", "ครับ", "ค่ะ", "คะ", "นะ", "จ้ะ", "จ้า", "ก็",
    "หน่อย",
    // Calling the app by its name.
    "คู่หู",
];

/// Politeness at the end. These need their tone marks: "ที" is one, but "แผนที่" is a map.
const TAILS: &[&str] = &[
    "ครับผม", "ครับ", "ค่ะ", "คะ", "ค่า", "จ้ะ", "จ้า", "นะ", "น่ะ", "ให้หน่อย", "หน่อย", "ให้ที", "ที", "ให้ด้วย", "ด้วย", "เลย",
    "สิ", "ซิ", "ได้ไหม", "ได้มั้ย",
];

/// What a sentence ends with. "นะ", "ที", "เลย" and "ด้วย" also stand in the middle of one.
const ENDINGS: &[&str] = &[
    "ครับ", "ครับผม", "ค่ะ", "คะ", "จ้ะ", "จ้า", "หน่อย", "ให้ที", "ไหม", "มั้ย", "ไหน", "ยังไง", "อย่างไร", "อะไร", "เท่าไหร่", "เท่าไร",
    "เมื่อไหร่", "เมื่อไร", "หรือเปล่า", "รึเปล่า", "หรือยัง", "รึยัง", "ทำไม",
];

const BARE_VERBS: &[&str] = &[
    "เปิด", "ปิด", "วาด", "สร้าง", "เพิ่ม", "กด", "คลิก", "พิมพ์", "เขียน", "ค้นหา", "ค้น", "หา", "เลื่อน", "ส่ง", "เล่น", "ไปที่", "เข้า",
];

const APPROVALS: &[&str] = &[
    "ใช่", "ใช่แล้ว", "ตกลง", "โอเค", "ได้", "ได้เลย", "อนุญาต", "อนุมัติ", "ยืนยัน", "ทำเลย", "เอาเลย", "ส่งเลย", "จัดไป", "ok", "okay", "yes",
];

const REFUSALS: &[&str] = &["ไม่", "อย่า", "หยุด", "ยกเลิก", "ยกเลิศ", "เดี๋ยว", "รอก่อน", "ยังก่อน", "ห้าม", "ปฏิเสธ", "stop", "cancel"];

const THANKS: &[&str] = &[
    "ขอบคุณ", "ขอบคุณมาก", "ขอบคุณมากๆ", "ขอบใจ", "ขอบใจมาก", "เยี่ยม", "เยี่ยมมาก", "เยี่ยมไปเลย", "ดีมาก", "สุดยอด", "สุดยอดไปเลย",
    "เก่งมาก", "สวยมาก", "เจ๋ง", "เจ๋งมาก",
];

pub fn has_thai(s: &str) -> bool {
    s.chars().any(|c| matches!(c, '\u{0E01}'..='\u{0E5B}'))
}

/// Left out when comparing: spaces, pause punctuation, tone marks, "็", "์" and the repeat sign "ๆ".
fn is_skipped(c: char) -> bool {
    c.is_whitespace() || matches!(c, ',' | '\u{200B}' | '\u{0E46}'..='\u{0E4C}' | '\u{0E4E}')
}

fn folded(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars().filter(|c| !is_skipped(*c)).map(|c| c.to_ascii_lowercase())
}

fn same(a: &str, b: &str) -> bool {
    folded(a).eq(folded(b))
}

/// Without the outer punctuation, and with "ำ" and "แ" as one character each.
fn normalize(raw: &str) -> String {
    raw.trim_matches(|c: char| c.is_whitespace() || matches!(c, '.' | '!' | '?' | ',' | '…' | '"' | '“' | '”'))
        .replace("\u{0E4D}\u{0E32}", "\u{0E33}")
        .replace("\u{0E40}\u{0E40}", "\u{0E41}")
}

/// The untouched rest of `text` after `prefix`.
fn after<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let mut want = folded(prefix).peekable();
    let mut chars = text.char_indices();
    while want.peek().is_some() {
        let (_, c) = chars.next()?;
        if !is_skipped(c) && want.next() != Some(c.to_ascii_lowercase()) {
            return None;
        }
    }
    Some(chars.as_str().trim_start_matches(is_skipped))
}

/// One layer of politeness or hesitation less, or `None` when there is nothing left to take off.
fn peel(text: &str) -> Option<&str> {
    TAILS
        .iter()
        .find_map(|t| text.strip_suffix(t))
        .or_else(|| FILLERS.iter().find_map(|f| after(text, f)))
        .map(|rest| rest.trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '?' | '!')))
        .filter(|rest| !rest.is_empty())
}

/// `text` and then every shorter version of it with less politeness around it.
fn layers(text: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(text), |t| peel(t))
}

fn lookup(table: &[(&'static str, &[&str])], text: &str) -> Option<&'static str> {
    table.iter().find(|(_, forms)| forms.iter().any(|f| same(f, text))).map(|(english, _)| *english)
}

fn target(text: &str) -> Option<String> {
    if let Some(folder) = after(text, "โฟลเดอร์") {
        return lookup(FOLDERS, folder).map(Into::into);
    }
    if let Some(known) = lookup(TARGETS, text) {
        return Some(known.into());
    }
    let name = KINDS.iter().find_map(|k| after(text, k)).unwrap_or(text).trim();
    if let Some(known) = lookup(TARGETS, name) {
        return Some(known.into());
    }
    (!name.is_empty() && name.is_ascii() && !name.contains("://")).then(|| name.to_ascii_lowercase())
}

/// "ค้นหาเพลงไทยใน YouTube" -> "search youtube for เพลงไทย".
fn search(text: &str) -> Option<String> {
    let rest = SEARCH_VERBS.iter().find_map(|v| after(text, v))?;
    let at = ["ใน", "บน", "จาก"].iter().filter_map(|p| rest.rfind(p).map(|i| (i, i + p.len()))).max()?;
    let site = lookup(TARGETS, &rest[at.1..])
        .or_else(|| ["youtube", "google"].into_iter().find(|s| same(s, &rest[at.1..])))
        .filter(|s| matches!(*s, "youtube" | "google"))?;
    let query = rest[..at.0].trim();
    // Another clause, or something on the screen, needs the model.
    let plain = query.chars().count() >= 2 && !["แล้ว", "และ", "นี้", "นั้น"].iter().any(|w| query.contains(w));
    plain.then(|| format!("search {site} for {query}"))
}

fn whole(text: &str) -> Option<String> {
    if let Some(english) = lookup(PHRASES, text) {
        return Some(english.into());
    }
    // "หยุด หยุด หยุด"
    let mut rest = text;
    while let Some(next) = after(rest, "หยุด") {
        rest = next;
        if rest.is_empty() {
            return Some("stop".into());
        }
    }
    // "ไม่ หยุด" is two sentences, unlike "ไม่หยุด". If the pause was a mistake, stopping is still harmless.
    if let Some(rest) = text.strip_prefix("ไม่").filter(|r| r.starts_with([' ', ',', 'ๆ'])) {
        return command(rest).filter(|c| matches!(c.as_str(), "stop" | "cancel" | "stop everything"));
    }
    if let Some(rest) = SCROLL_VERBS.iter().find_map(|v| after(text, v)) {
        return lookup(SCROLL, rest).map(Into::into);
    }
    if let Some(rest) = RETURN_VERBS.iter().find_map(|v| after(text, v)) {
        return target(rest).map(|t| format!("go back to {t}"));
    }
    if let Some(found) = search(text) {
        return Some(found);
    }
    OPEN_VERBS.iter().find_map(|v| target(after(text, v)?)).map(|t| format!("open {t}"))
}

/// The English command for a complete Thai one: "ช่วยเปิดเครื่องคิดเลขหน่อยครับ" -> "open calculator".
/// `None` when the text is not Thai or not a known command.
pub fn command(raw: &str) -> Option<String> {
    if !has_thai(raw) {
        return None;
    }
    layers(&normalize(raw)).find_map(whole)
}

/// Whether the whole text controls the running task: "หยุด", "ยกเลิก", "เดี๋ยวก่อน".
pub fn is_control(raw: &str) -> bool {
    command(raw).is_some_and(|c| {
        matches!(c.as_str(), "stop" | "cancel" | "stop everything" | "wait" | "scratch that" | "never mind"
            | "cancel previous task" | "cancel first task")
    })
}

/// Translate only the opening of a longer sentence: "เปลี่ยนเป็นสีแดง" -> "make it สีแดง".
pub fn lead(raw: &str) -> Option<String> {
    if !has_thai(raw) {
        return None;
    }
    let text = normalize(raw);
    layers(&text).find_map(|text| {
        if NOT_LEADS.iter().any(|w| text.starts_with(w)) {
            return None;
        }
        if let Some((rest, english)) = LEADS.iter().find_map(|(th, en)| Some((text.strip_prefix(th)?, *en))) {
            // "ไม่ เปิด Chrome" corrects, "ไม่เปิด Chrome" forbids.
            let english = if english == "but not" && rest.starts_with([' ', ',']) { "no" } else { english };
            let rest = rest.trim_start_matches([' ', ',']);
            let rest = command(rest).unwrap_or_else(|| rest.to_owned());
            return (!rest.is_empty()).then(|| format!("{english} {rest}"));
        }
        // "เปิด Chrome แทน", but not "ตัวแทน" (an agent).
        let head = text.strip_suffix("แทน")?.trim_end();
        (!head.is_empty() && !["ตัว", "ทด", "ผู้"].iter().any(|w| head.ends_with(w)))
            .then(|| format!("{} instead", command(head).unwrap_or_else(|| head.to_owned())))
    })
}

/// The command, or failing that the sentence with a translated opening.
pub fn interpret(raw: &str) -> Option<String> {
    command(raw).or_else(|| lead(raw))
}

/// Text that carries no request of its own: "เอ่อ", "ช่วย", "ครับ".
pub fn is_filler(word: &str) -> bool {
    let mut rest = word;
    while has_thai(rest) {
        match FILLERS.iter().find_map(|f| after(rest, f)) {
            Some("") => return true,
            Some(next) => rest = next,
            None => return false,
        }
    }
    false
}

/// Verbs that need an object before there is anything to do.
pub fn is_bare_verb(word: &str) -> bool {
    has_thai(word) && layers(&normalize(word)).any(|t| BARE_VERBS.iter().any(|v| same(v, t)))
}

/// The speaker paused before naming the object.
pub fn is_unfinished(text: &str) -> bool {
    is_bare_verb(text)
}

/// "เปิดการตั้งค่า" may continue with "...เบราว์เซอร์". Wait for the end of the phrase.
pub fn may_continue(raw: &str) -> bool {
    command(raw).is_some_and(|c| matches!(c.as_str(), "open settings" | "open documents" | "open downloads" | "open desktop"))
}

/// Whether nothing more is to be expected after a short pause: "ต่อหูฟังยังไง", "เลื่อนลง". After "เปิดยูทูป"
/// many people go on with "แล้วค้นหา...", and "ช่วยหน่อย" is only the beginning.
pub fn is_finished(raw: &str) -> bool {
    let text = normalize(raw);
    has_thai(&text)
        && !is_filler(&text)
        && (ENDINGS.iter().any(|e| text.ends_with(e))
            || command(&text).is_some_and(|c| !["open ", "search ", "go back to "].iter().any(|v| c.starts_with(v))))
}

/// The answer to a yes or no question. One refusal is enough, but an approval must contain nothing
/// else and have the right tone marks, because "ใช้" (use) and "ใช่ไหม" (is it?) are not a yes.
pub fn answer(raw: &str) -> Option<bool> {
    if !has_thai(raw) {
        return None;
    }
    let text = normalize(raw).to_ascii_lowercase();
    // The speech model sometimes writes "ใหม่" (new) for "ไม่" (no). As an answer it can only mean no.
    if REFUSALS.iter().any(|w| text.contains(w)) || layers(&text).any(|t| t == "ใหม่") {
        return Some(false);
    }
    let mut rest = text.as_str();
    loop {
        rest = rest.trim_start_matches([' ', ',', '.', '!', 'ๆ']);
        if rest.is_empty() {
            return Some(true);
        }
        // The longest match, so "ใช่แล้ว" isn't cut after "ใช่".
        rest = APPROVALS
            .iter()
            .chain(&["ครับผม", "ครับ", "ค่ะ", "คะ", "จ้ะ", "จ้า", "นะ"])
            .filter_map(|w| rest.strip_prefix(w))
            .min_by_key(|r| r.len())?;
    }
}

/// Ways to ask for something to be marked on the screen. Longer ones first.
const POINT_VERBS: &[&str] = &[
    "ชี้ให้ดูหน่อยว่า", "ชี้ให้ดูว่า", "ชี้ให้ดูหน่อย", "ชี้ให้ดู", "ชี้หน่อยว่า", "ชี้ไปที่", "ชี้ว่า", "ชี้", "วงให้ดูหน่อยว่า", "วงให้ดูว่า",
    "วงให้ดูหน่อย", "วงให้ดู", "วงหน่อยว่า", "วงกลมรอบ", "วงรอบ", "วง", "ไฮไลต์ให้ดูว่า", "ไฮไลท์ให้ดูว่า", "ไฮไลต์", "ไฮไลท์",
];

/// "วงดนตรี" is a band and "ชี้แจง" is to explain, so these need one of the words below as well.
const SHORT_POINT_VERBS: &[&str] = &["ชี้", "วง"];
const POINTABLE: &[&str] = &["ปุ่ม", "คำว่า", "ข้อความ", "ไฟล์", "ลิงก์", "ลิงค์", "เมนู", "ไอคอน", "แท็บ", "ตรง", "อัน"];
const SHOWING: &[&str] = &["ให้ดู", "ให้เห็น"];

const WHERE: &[&str] = &["อยู่ตรงไหน", "อยู่ที่ไหน", "อยู่ส่วนไหน", "อยู่ไหน"];

/// Words before and after the name of what is asked for.
const AROUND_NAME: (&[&str], &[&str]) = (
    &["ดูหน่อยว่า", "ดูให้หน่อยว่า", "ดูว่า", "บอกหน่อยว่า", "บอกว่า", "หาหน่อยว่า", "ที่เขียนว่า", "ว่า", "คำว่า", "ข้อความ", "ปุ่ม", "ไฟล์ชื่อ", "ไฟล์", "ลิงก์", "ลิงค์", "เมนู", "ไอคอน", "แท็บ"],
    &["ให้ดู", "ให้เห็น", "บนหน้าจอ", "บนจอ", "ในหน้านี้"],
);

/// What the user wants pointed out, and whether they asked to have it marked: "ชี้ให้ดูหน่อยว่าปุ่มบันทึกอยู่ตรงไหน"
/// -> ("บันทึก", true), "ไฟล์ Report.pdf อยู่ไหน" -> ("report.pdf", false).
fn pointing(raw: &str) -> Option<(String, bool)> {
    if !has_thai(raw) {
        return None;
    }
    let text = normalize(raw);
    // The last layer has no politeness left after the name.
    let marked = layers(&text).filter_map(|text| {
        POINT_VERBS.iter().find_map(|verb| {
            let rest = after(text, verb)?;
            let clear = !SHORT_POINT_VERBS.contains(verb)
                || POINTABLE.iter().any(|w| rest.starts_with(w))
                || SHOWING.iter().chain(WHERE).any(|w| rest.ends_with(w));
            clear.then_some(rest)
        })
    }).last();
    let place = |text: &str| WHERE.iter().find_map(|w| text.strip_suffix(w)).map(str::len);
    let mut rest = match marked {
        Some(rest) => place(rest).map_or(rest, |end| &rest[..end]),
        // "เอ่อ ช่วยดูหน่อยว่า..." has several layers in front of the name.
        None => layers(&text).filter_map(|t| Some(&t[..place(t)?])).last()?,
    }
    .trim();
    // Take off the words around the name, but never the whole name ("เมนูไฟล์").
    while let Some(next) = AROUND_NAME.0.iter().find_map(|w| rest.strip_prefix(w))
        .or_else(|| AROUND_NAME.1.iter().find_map(|w| rest.strip_suffix(w)))
        .map(str::trim).filter(|next| !next.is_empty())
    {
        rest = next;
    }
    let name = rest.trim_matches(['"', '\'', '“', '”', '‘', '’', ' ']);
    // "คุณอยู่ไหน" is not about the screen.
    let person = ["ผม", "ฉัน", "หนู", "เรา", "คุณ", "เธอ", "เขา", "แก", "ตอนนี้", "มัน"].contains(&name);
    (name.chars().count() >= 2 && !person).then(|| (name.to_lowercase(), marked.is_some()))
}

/// The control, file or text whose place on the screen the user asks for.
pub fn location(raw: &str) -> Option<String> {
    pointing(raw).map(|(name, _)| name)
}

/// Whether the user asks to have something marked on the screen: "วงปุ่มบันทึกให้ดูหน่อย".
pub fn is_pointing(raw: &str) -> bool {
    pointing(raw).is_some_and(|(_, marked)| marked)
}

/// Thanks or praise that isn't a request.
pub fn is_thanks(raw: &str) -> bool {
    has_thai(raw) && layers(&normalize(raw)).any(|t| THANKS.iter().any(|w| same(w, t)))
}

/// Short answers to a step that is shown on the screen: "next", "back" or "again".
const GUIDING: &[(&str, &[&str])] = &[
    ("next", &[
        "ต่อไป", "ถัดไป", "อันต่อไป", "อันถัดไป", "ขั้นต่อไป", "ขั้นถัดไป", "ไปต่อ", "ต่อ", "ทำต่อ", "ข้าม", "ข้ามไป", "ข้ามขั้นนี้", "ข้ามอันนี้", "เสร็จ", "เสร็จแล้ว",
        "ทำแล้ว", "ทำเสร็จแล้ว", "กดแล้ว", "คลิกแล้ว", "พิมพ์แล้ว", "เลือกแล้ว", "เปิดแล้ว", "ได้แล้ว", "เรียบร้อย", "เรียบร้อยแล้ว", "ต่อไปทำอะไร", "แล้วไงต่อ", "ยังไงต่อ",
        "ทำไงต่อ", "ทำยังไงต่อ",
    ]),
    ("back", &["กลับ", "ย้อนกลับ", "ถอยกลับ", "ย้อนไป", "ขั้นก่อน", "ขั้นก่อนหน้า", "ก่อนหน้า", "อันก่อนหน้า", "อันเมื่อกี้", "กลับไปขั้นก่อน", "กลับไปขั้นก่อนหน้า", "กลับไปอันเมื่อกี้"]),
    ("again", &[
        "อีกที", "อีกครั้ง", "อีกรอบ", "ขอดูอีกที", "ขอดูอีกครั้ง", "ตรงไหน", "อยู่ตรงไหน", "อยู่ไหน", "ที่ไหน", "กดตรงไหน", "อันไหน", "ไม่เห็น", "มองไม่เห็น", "หาไม่เจอ",
    ]),
];

/// What a short sentence means while the user is being guided.
pub fn guiding(raw: &str) -> Option<&'static str> {
    if !has_thai(raw) {
        return None;
    }
    layers(&normalize(raw)).find_map(|t| lookup(GUIDING, t))
}

/// Sounds and agreement that ask for nothing: "อืม", "อ๋อ เข้าใจแล้ว".
pub fn is_agreement(raw: &str) -> bool {
    const SOUNDS: &[&str] = &["อ๋อ", "อ้อ", "อื้ม", "เข้าใจแล้ว", "เข้าใจ", "โอเค", "ได้", "ใช่", "รอแป๊บ", "แป๊บนึง", "แป๊บ", "เดี๋ยวก่อน", "เดี๋ยวนะ", "รอก่อน", "รอเดี๋ยว", "เดี๋ยว"];
    if !has_thai(raw) {
        return false;
    }
    let text = normalize(raw);
    let mut rest = text.as_str();
    loop {
        rest = rest.trim_start_matches([' ', ',', '.', 'ๆ', '!']);
        if rest.is_empty() {
            return true;
        }
        let sounds = SOUNDS.iter().chain(FILLERS).chain(&["ครับผม"]).filter(|w| !matches!(**w, "ช่วย" | "ลอง" | "คู่หู"));
        match sounds.filter_map(|w| after(rest, w)).min_by_key(|r| r.len()) {
            Some(next) => rest = next,
            None => return false,
        }
    }
}

/// Whether the user wants to be shown how to do something: "สอนวิธีส่งออกเป็น PDF หน่อย".
pub fn is_teaching(goal: &str) -> bool {
    has_thai(goal)
        && ["สอนวิธี", "สอนใช้", "สอนผม", "สอนฉัน", "สอนหนู", "สอนหน่อย", "สอนให้", "สอนการ", "สอนทำ", "ช่วยสอน", "พาทำ", "พากด", "พาไปที", "ทีละขั้น", "ทีละสเต็ป", "ทีละสเตป",
            "ทำยังไง", "ทำอย่างไร", "ทำไงถึง", "ยังไงให้", "ยังไงดี", "กดตรงไหน", "กดที่ไหน", "กดปุ่มไหน", "กดอะไร", "คลิกตรงไหน", "คลิกที่ไหน", "เข้าตรงไหน", "ไปตรงไหน", "แนะนำวิธี",
            "บอกวิธี", "อธิบายวิธี", "มีวิธี", "วิธีการ", "ใช้ยังไง", "ใช้งานยังไง"]
            .iter().any(|w| after_any(goal, w))
}

/// Whether the text asks to delete something.
pub fn is_destructive(goal: &str) -> bool {
    ["ลบ", "ถอนการติดตั้ง", "ถอนโปรแกรม", "ล้างถังขยะ", "ล้างข้อมูล"].iter().any(|w| goal.contains(w))
}

/// "วาดรูปบ้าน", but not "กวาด" (sweep).
pub fn is_drawing(goal: &str) -> bool {
    goal.match_indices("วาด").any(|(i, _)| !goal[..i].ends_with('ก'))
        || ["สเก็ตช์", "ระบายสี"].iter().any(|w| goal.contains(w))
}

/// Changes and retries, which mean the picture while Paint is in front.
pub fn is_drawing_follow_up(goal: &str) -> bool {
    ["ลองใหม่", "ทำใหม่", "อยากได้", "เพิ่ม", "เติม", "แก้", "เปลี่ยน"].iter().any(|w| goal.contains(w))
}

/// Whether a control with this label sends, publishes, buys or deletes something.
pub fn is_consequential_label(label: &str) -> bool {
    let label = normalize(label.trim_start_matches(|c: char| !c.is_alphanumeric()));
    // Export, and reordering in drawing apps.
    if ["ส่งออก", "ส่งไปข้างหลัง", "ส่งไปด้านหลัง", "ส่งไปไว้ข้างหลัง"].iter().any(|p| label.starts_with(p)) {
        return false;
    }
    ["ส่ง", "ลบ", "ซื้อ", "สั่งซื้อ", "ชำระ", "จ่าย", "โอนเงิน", "เผยแพร่", "ยืนยันการ", "ยืนยันคำสั่งซื้อ"].iter().any(|p| label.starts_with(p))
        || ["โพสต์", "โพสต์เลย", "แสดงความคิดเห็น", "คอมเมนต์", "โอน", "นำออก", "ถอนการติดตั้ง"].contains(&label.as_str())
}

/// Labels that must not be clicked ahead of the plan: accounts, sending, buying, deleting.
pub fn is_held_label(label: &str) -> bool {
    is_consequential_label(label)
        || [
            "ออกจากระบบ", "ลงชื่อออก", "เข้าสู่ระบบ", "ลงชื่อเข้าใช้", "สลับบัญชี", "เปลี่ยนบัญชี", "ลบ", "ส่ง", "โพสต์", "เผยแพร่", "ยืนยัน",
            "ซื้อ", "ชำระเงิน", "ยกเลิกการเชื่อมต่อ", "ตัดการเชื่อมต่อ",
        ]
        .iter()
        .any(|w| label.contains(w))
}

/// Whether Enter in a text box with this label sends a message or comment.
pub fn is_message_field(label: &str) -> bool {
    ["ข้อความ", "ความคิดเห็น", "คอมเมนต์", "ตอบกลับ"].iter().any(|w| label.contains(w)) && !label.contains("ค้นหา")
}

/// Whether the text is about a password or a one-time code.
pub fn mentions_secret(text: &str) -> bool {
    ["รหัสผ่าน", "พาสเวิร์ด", "รหัสลับ", "รหัสยืนยัน", "รหัสพิน", "โอทีพี"].iter().any(|w| after_any(text, w))
}

fn after_any(text: &str, word: &str) -> bool {
    text.char_indices().any(|(i, _)| after(&text[i..], word).is_some())
}

/// Words separated by spaces, with an estimate for Thai, which has none: about four letters a word.
/// The same as counting by spaces for every other language.
pub fn word_count(text: &str) -> usize {
    text.split_whitespace()
        .map(|w| (w.chars().filter(|c| matches!(c, '\u{0E01}'..='\u{0E45}')).count() / 4).max(1))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_commands_map_to_known_english_ones() {
        for (th, en) in [
            ("หยุด", "stop"),
            ("หยุด!", "stop"),
            ("หยุด หยุด หยุด", "stop"),
            ("หยุดๆๆ", "stop"),
            ("โอเค หยุดก่อนครับ", "stop"),
            ("ไม่ หยุด", "stop"),
            ("พอแล้วค่ะ", "stop"),
            ("ยกเลิก", "cancel"),
            ("ยกเลิศ", "cancel"),
            ("หยุดทุกอย่าง", "stop everything"),
            ("เดี๋ยวก่อนนะ", "wait"),
            ("ไม่เอาแล้ว", "never mind"),
            ("เปิดเครื่องคิดเลข", "open calculator"),
            ("ช่วยเปิดเครื่องคิดเลขให้หน่อยครับ", "open calculator"),
            ("เปิด เครื่อง คิด เลข", "open calculator"),
            ("เปิด YouTube", "open youtube"),
            ("เปิดยูทูปหน่อย", "open youtube"),
            ("เข้าเฟซบุ๊กหน่อยค่ะ", "open facebook"),
            ("เปิดโปรแกรมโน้ตแพด", "open notepad"),
            ("เปิดโปรแกรม Notepad", "open notepad"),
            ("เปิด Visual Studio Code", "open visual studio code"),
            ("เปิดเว็บ GitHub", "open github"),
            ("เปิดโฟลเดอร์ดาวน์โหลด", "open downloads"),
            ("เปิดโฟลเดอร์รูปภาพ", "open pictures"),
            ("เปิดหน้าการตั้งค่า", "open settings"),
            ("กลับไปที่ YouTube", "go back to youtube"),
            ("สลับไปโครม", "go back to google chrome"),
            ("ย้อนกลับ", "go back"),
            ("เลื่อนลง", "scroll down"),
            ("เลื่อนลงหน่อย", "scroll down"),
            ("เลื่อนลงนิดนึงครับ", "scroll down a bit"),
            ("เลื่อนหน้าจอขึ้น", "scroll up"),
            ("เลื่อนลงไปล่างสุดเลย", "scroll to the bottom"),
            ("เปิดแท็บใหม่", "new tab"),
            ("ปิดแท็บนี้", "close tab"),
            ("ลดเสียงหน่อย", "volume down"),
            ("เพิ่มเสียง", "volume up"),
            ("ปิดเสียง", "mute"),
            ("หยุดเพลงก่อน", "pause video"),
            ("เปิดเสียง", "unmute"),
            ("ย่อหน้าต่าง", "minimize window"),
            ("บันทึกไฟล์นี้", "save"),
            ("ค้นหาร้านอาหารใกล้ฉันใน Google", "search google for ร้านอาหารใกล้ฉัน"),
            ("ช่วยค้นหาเพลงไทยในยูทูบหน่อย", "search youtube for เพลงไทย"),
        ] {
            assert_eq!(command(th).as_deref(), Some(en), "{th}");
        }
    }

    #[test]
    fn a_finished_sentence_needs_no_long_pause() {
        for text in ["สอนวิธีต่อหูฟังบลูทูธหน่อย", "คลิปไหนยอดวิวเยอะที่สุดครับ", "ใส่รหัสผ่านไฟล์นี้ยังไง", "ปุ่มนี้ทำอะไร", "กดตรงไหน", "เปิด YouTube ให้หน่อยค่ะ", "เลื่อนลง", "หยุด", "เปิดแท็บใหม่"] {
            assert!(is_finished(text), "{text}");
        }
        for text in ["", "stop", "ครับ", "ช่วยหน่อย", "เปิด", "เปิด YouTube", "เปิดการตั้งค่า", "เปิดยูทูปแล้ว", "สอนวิธี", "ค้นหาเพลงไทยใน YouTube", "คือผมอยากให้"] {
            assert!(!is_finished(text), "{text}");
        }
    }

    #[test]
    fn everything_else_is_left_to_the_model() {
        for text in [
            "stop",
            "open calculator",
            "",
            "วาดรูปบ้านหลังคาสีแดง",
            "เปิดคลิปแมว",
            "เปิดเพลง",
            "เปิดการตั้งค่าเบราว์เซอร์",
            "เปิด YouTube แล้วค้นหาเพลงไทย",
            "เปิด https://example.com/Path",
            "เปิดโฟลเดอร์ Projects",
            "ปิดหน้าต่างนี้",
            "เลื่อนนัดไปพรุ่งนี้",
            // The opposite of the command they contain.
            "ไม่หยุด",
            "อย่าหยุด",
            "ไม่ต้องหยุด",
            "อย่าเปิดเครื่องคิดเลข",
            "ไม่ต้องเปิด YouTube",
            // A question about it.
            "หยุดยังไง",
            "พอเปิดเสร็จให้บอกด้วย",
            "ค้นหาคำนี้ใน Google",
            "ค้นหารูปแมวแล้วส่งใน YouTube",
        ] {
            assert_eq!(command(text), None, "{text}");
        }
    }

    #[test]
    fn no_phrase_means_two_things_without_its_tone_marks() {
        for table in [PHRASES, SCROLL, TARGETS, FOLDERS] {
            for (english, forms) in table {
                for form in *forms {
                    assert_eq!(lookup(table, form), Some(*english), "{form}");
                }
            }
        }
        for (english, forms) in PHRASES {
            for form in *forms {
                assert_eq!(command(form).as_deref(), Some(*english), "{form}");
            }
        }
    }

    #[test]
    fn openings_keep_the_rest_of_the_sentence() {
        for (th, en) in [
            ("เปลี่ยนเป็นสีแดง", "make it สีแดง"),
            ("ใช้สีน้ำเงิน", "use สีน้ำเงิน"),
            ("แล้วก็เปิด YouTube", "and open youtube"),
            ("จากนั้นส่งให้แม่", "and then ส่งให้แม่"),
            ("แต่ไม่ต้องส่งนะ", "but ไม่ต้องส่งนะ"),
            ("อย่าส่ง", "but don't ส่ง"),
            ("ไม่ใช่อันนี้", "but not ใช่อันนี้"),
            ("ไม่ เปิด Chrome", "no open google chrome"),
            ("ช่างมัน เปิดเพ้นท์", "scratch that open paint"),
            ("เปิด Chrome แทน", "open google chrome instead"),
            ("ใช้ปุ่มสีเขียวแทน", "use ปุ่มสีเขียวแทน"),
        ] {
            assert_eq!(lead(th).as_deref(), Some(en), "{th}");
        }
        for text in ["อย่างนี้ดีกว่า", "แต่งรูปนี้ให้สวย", "ติดต่อตัวแทน", "ใช่", "make it red"] {
            assert_eq!(lead(text), None, "{text}");
        }
    }

    #[test]
    fn a_refusal_wins_and_an_approval_must_stand_alone() {
        for text in ["ไม่", "ไม่ครับ", "ไม่ใช่", "โอเค ไม่ต้อง", "อย่าส่ง", "ยกเลิก", "เดี๋ยวก่อน", "ใหม่", "ได้ แต่อย่าเพิ่งส่ง", "Stop ครับ"] {
            assert_eq!(answer(text), Some(false), "{text}");
        }
        for text in ["ใช่", "ใช่ครับ", "ใช่แล้วค่ะ", "ตกลง", "โอเคครับ", "ได้เลย", "ใช่ๆ", "โอเค ส่งเลย", "อนุญาต", "OK ครับ"] {
            assert_eq!(answer(text), Some(true), "{text}");
        }
        for text in ["", "yes", "ใช้", "ใช่ไหม", "ได้ไหม", "ได้ยินหรือเปล่า", "ส่งเลยเหรอ", "ครั", "โอเค เปิด YouTube", "ok ทำอะไรอยู่"] {
            assert_eq!(answer(text), None, "{text}");
        }
    }

    #[test]
    fn incomplete_speech_waits_for_its_object() {
        // The steerer drops tone marks before it asks.
        for word in ["ช่วย", "ชวย", "เอ่อ", "ครับ", "เอ่อครับ", "ค่ะ"] {
            assert!(is_filler(word), "{word}");
        }
        for word in ["เปิด", "หยุด", "ไม่", "ใช่", "um", ""] {
            assert!(!is_filler(word), "{word}");
        }
        assert!(is_unfinished("เปิด") && is_unfinished("ช่วยเปิด") && is_unfinished("ค้นหา"));
        assert!(!is_unfinished("เปิดเพลง") && !is_unfinished("หยุด") && !is_unfinished("open"));
        assert!(may_continue("เปิดการตั้งค่า") && !may_continue("เปิดเครื่องคิดเลข") && !may_continue("open settings"));
    }

    #[test]
    fn labels_that_send_buy_or_delete_are_recognized() {
        for label in ["ส่ง", "ส่งข้อความ", "🗑 ลบ", "ลบ…", "สั่งซื้อเลย", "ชำระเงิน", "โพสต์", "แสดงความคิดเห็น"] {
            assert!(is_consequential_label(label), "{label}");
        }
        for label in ["ส่งออก", "ส่งไปข้างหลัง", "เปิด", "โพสต์ทั้งหมด", "ค้นหา", "Send", ""] {
            assert!(!is_consequential_label(label), "{label}");
        }
        assert!(is_held_label("ออกจากระบบ") && !is_held_label("หน้าแรก"));
        assert!(is_message_field("พิมพ์ข้อความ...") && !is_message_field("ค้นหาข้อความ") && !is_message_field("ชื่อ"));
        assert!(mentions_secret("พิมพ์รหัสผ่านของฉัน") && !mentions_secret("รหัสสินค้า"));
    }

    #[test]
    fn other_requests_are_recognized() {
        assert!(is_thanks("ขอบคุณครับ") && is_thanks("ดีมากเลย") && !is_thanks("ขอบคุณเขาในอีเมล"));
        assert!(is_drawing("ช่วยวาดบ้าน") && !is_drawing("กวาดบ้าน") && !is_drawing("draw"));
        assert!(is_destructive("ช่วยลบไฟล์นี้") && !is_destructive("กลับไปที่ YouTube"));
    }

    #[test]
    fn questions_about_a_place_name_what_to_point_at() {
        for (text, name, marked) in [
            ("ช่วยชี้ให้ดูหน่อยว่าปุ่มบันทึกอยู่ตรงไหน", "บันทึก", true),
            ("ชี้ให้ดูว่าไฟล์ Report.pdf อยู่ที่ไหนครับ", "report.pdf", true),
            ("วงปุ่มบันทึกให้ดูหน่อย", "บันทึก", true),
            ("ไฮไลต์คำว่า \"ราคา\" ให้ดูหน่อย", "ราคา", true),
            ("ปุ่มบันทึกอยู่ตรงไหน", "บันทึก", false),
            ("เอ่อ ช่วยดูหน่อยว่าการตั้งค่าอยู่ไหน", "การตั้งค่า", false),
            ("เมนูไฟล์อยู่ตรงไหนคะ", "ไฟล์", false),
        ] {
            assert_eq!(location(text).as_deref(), Some(name), "{text}");
            assert_eq!(is_pointing(text), marked, "{text}");
        }
        for text in ["วงดนตรีนี้ชื่ออะไร", "ช่วยชี้แจงเรื่องนี้หน่อย", "คุณอยู่ไหน", "เปิด YouTube", "where is report.pdf", "อันไหนยอดวิวเยอะสุด"] {
            assert!(location(text).is_none() && !is_pointing(text), "{text}");
        }
    }

    #[test]
    fn thai_words_are_estimated_and_others_counted() {
        for text in ["", "stop", "open youtube and search", "Открой загрузки", "ouvre l'onglet"] {
            assert_eq!(word_count(text), text.split_whitespace().count(), "{text}");
        }
        assert_eq!(word_count("หยุด"), 1);
        assert!((5..=8).contains(&word_count("เปิด YouTube แล้วค้นหาเพลงไทย")));
        assert!(word_count("ช่วยเปิดโปรแกรมโน้ตแพดแล้วพิมพ์ว่าสวัสดีครับ") > 8);
    }

    #[test]
    fn matching_is_far_below_one_audio_frame() {
        let text = "ช่วยวาดรูปบ้านหลังใหญ่หลังคาสีแดงมีหน้าต่างสองบานทางขวาให้หน่อยครับ";
        let start = std::time::Instant::now();
        for _ in 0..200 {
            assert!(interpret(std::hint::black_box(text)).is_none());
        }
        let each = start.elapsed() / 200;
        assert!(each < std::time::Duration::from_millis(2), "{each:?}");
    }
}
