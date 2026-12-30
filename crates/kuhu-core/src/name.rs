use crate::thai;

/// What people call the app, in lower case. "คู่หู" is Thai for a partner.
pub const SPOKEN_NAMES: &[&str] = &["kuhu", "ku hu", "koo hoo", "คู่หู"];

/// Whether `name` is this app, by its name or its process.
pub fn is_app_name(name: &str) -> bool {
    let compact = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let name = compact(name);
    name == "kuhuexe" || SPOKEN_NAMES.iter().any(|n| name == compact(n))
}

/// How the speech models write the name when someone says it. None of these are other words, but
/// "cuckoo" is one, so it only counts after a greeting.
const HEARD_NAMES: &[&str] = &[
    "คู่หู", "กู้หู", "โกหู", "คูฮู", "กูฮู", "โคฮู", "โคหู", "คุณหู", "คุหู", "คู่หัว", "กู้หัว", "khu hu", "kuhu", "ku hu", "ku-hu", "cuhu", "cu hu", "ku hoo", "kuhoo", "kuohoo", "koo hoo", "koohoo", "koo-hoo",
    "coo hoo", "kuu huu",
];
const HEARD_AFTER_A_CALL: &str = "cuckoo";

/// Calling someone, or the sounds before that. The speech models often write "เท", "เอ๊ะ" or "เฮด" for "เฮ้".
const CALLS: &[&str] = &[
    "เฮ้ย", "เห้ย", "เฮด", "เฮ้", "เห", "แฮ", "เอ๊ะ", "เอ้อ", "เอ่อ", "เออ", "เอ", "เท", "อ่า", "อืม", "สวัสดี", "หวัดดี", "ฮัลโหล", "ฮาโหล", "โอเค", "นี่", "ครับ", "ค่ะ", "คะ", "hello", "hey", "hi",
    "okay", "ok", "yo",
];

/// Politeness after the name, and asking whether it listens.
const AFTER_CALL: &[&str] = &[
    "ครับผม", "ครับ", "ค่ะ", "คะ", "จ๋า", "จ้ะ", "จ้า", "จ๊ะ", "เอ๋ย", "อยู่ไหม", "อยู่มั้ย", "อยู่รึเปล่า", "ได้ยินไหม", "ได้ยินมั้ย", "ฟังอยู่ไหม", "ฟังอยู่มั้ย", "ตื่น", "มานี่", "นะ", "หน่อย",
];

/// "คู่หูของผม", "คู่หูคนใหม่": about a partner. English: "KuHu is", "the KuHu repo".
const ABOUT_A_PARTNER: &[&str] = &[
    "ของ", "คน", "คู่", "กัน", "ที่", "ใหม่", "เก่า", "เดิม", "ตำรวจ", "นักสืบ", "ต่าง", "ทั้ง", "กับ", "และ", "หรือ", "ซึ่ง", "คือ", "เป็น", "ได้", "มา", "โทร", "ก็", "เขา", "เธอ", "แก", "มัน", "เรา",
    "ผม", "ฉัน", "หนู", "กู", "ชื่อ", "นี้", "นั้น", "แบบ", "อย่าง", "ไม่", "ยัง", "จะ", "เคย", "กำลัง", "ถูก", "โดน", "รัก", "ชอบ", "เก่ง", "ดี", "สนุก", "ไปไหน", "ไปแล้ว", "สุด", "ใน", "จาก", "เพื่อน", "พี่", "น้อง",
];
const ABOUT_THE_APP: &[&str] = &["is", "was", "has", "s", "repo", "project", "app", "branch", "code", "version", "build", "and", "or"];

/// What people ask for: "คู่หู ช่วย...", "คู่หู อยากรู้ว่า...".
const REQUESTS: &[&str] = &[
    "ช่วย", "ขอ", "อยาก", "ผมอยาก", "ผมขอ", "ผมต้องการ", "ผมลืม", "ผมจะ", "ฉันอยาก", "ฉันขอ", "ฉันต้องการ", "ฉันลืม", "ฉันจะ", "หนูอยาก", "หนูขอ", "เราอยาก", "มาช่วย", "มาดู", "รบกวน", "เปิด", "ปิด", "หา",
    "ค้น", "เสิร์ช", "เล่น", "หยุด", "เลื่อน", "กด", "คลิก", "พิมพ์", "เขียน", "วาด", "สร้าง", "ทำ", "สอน", "อธิบาย", "แปล", "อ่าน", "สรุป", "บอก", "ดู", "ตั้ง", "เตือน", "ส่ง", "ถาม", "เพิ่ม", "ลด", "ลบ", "บันทึก", "เซฟ",
    "ไปที่", "เข้า", "แก้", "เปลี่ยน", "ย้าย", "คัดลอก", "วาง", "จด", "จำ", "เช็ก", "เช็ค", "ตรวจ", "นับ", "คำนวณ", "แนะนำ", "ชี้", "วง", "ซ่อน", "โชว์", "แสดง", "เงียบ", "ยกเลิก", "กลับ", "ย่อ", "ขยาย", "รีเฟรช", "โหลด",
];

/// Without the punctuation and spaces in front.
fn trimmed(text: &str) -> &str {
    text.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | '!' | '?' | ':' | ';' | '-' | '\'' | '’' | '"' | '“' | '”' | '…'))
}

/// The rest after `word`, which must end there if it has Latin letters: "hi" isn't the start of "history".
pub(crate) fn spoken_after<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    let rest = thai::after(text, word)?;
    (!word.is_ascii() || !text[text.len() - rest.len()..].starts_with(|c: char| c.is_ascii_alphanumeric())
        || text[..text.len() - rest.len()].ends_with(|c: char| !c.is_ascii_alphanumeric())).then(|| trimmed(rest))
}

/// What is left when a sentence starts with the app's name, and whether a greeting came before it.
pub(crate) fn after_name(transcript: &str) -> Option<(&str, bool)> {
    let (mut rest, mut greeted) = (trimmed(transcript), false);
    loop {
        let names = HEARD_NAMES.iter().chain(greeted.then_some(&HEARD_AFTER_A_CALL));
        if let Some(after) = names.copied().find_map(|n| spoken_after(rest, n)) {
            return Some((after, greeted));
        }
        rest = CALLS.iter().find_map(|c| spoken_after(rest, c))?;
        greeted = true;
    }
}

/// The request after the app's name: "เฮ้ คู่หู เปิดยูทูป" -> "เปิดยูทูป", or "" if someone only calls it.
/// `None` if nobody calls the app, also when the talk is about a partner ("คู่หูของผมไปไหน").
pub fn called(transcript: &str) -> Option<&str> {
    let (rest, greeted) = after_name(transcript)?;
    let mut bare = rest;
    while let Some(next) = AFTER_CALL.iter().find_map(|w| spoken_after(bare, w)) {
        bare = next;
    }
    if bare.is_empty() {
        return Some("");
    }
    // With their tone marks, because "เข้า" (go in) and "เขา" (he) differ only there.
    let starts = |words: &[&str]| words.iter().any(|w| rest.starts_with(w));
    // "ของ" begins with "ขอ", and "หาย" with "หา".
    if thai::asks_about_pointer(rest) || starts(REQUESTS) && !starts(&["ของ", "หาย"]) || thai::command(rest).is_some() {
        return Some(rest);
    }
    let aside = starts(ABOUT_A_PARTNER) || ABOUT_THE_APP.iter().any(|w| spoken_after(rest, w).is_some());
    (!aside && (greeted || !thai::has_thai(rest) || thai::is_question(rest))).then_some(rest)
}

/// Whether what was heard so far is a call or may still become one: "เฮ้", "เฮ้ คู่".
pub fn may_call(so_far: &str) -> bool {
    if after_name(so_far).is_some() {
        return true;
    }
    let mut rest = trimmed(so_far);
    while let Some(next) = CALLS.iter().find_map(|c| spoken_after(rest, c)) {
        rest = next;
    }
    HEARD_NAMES.iter().any(|name| thai::after(name, rest).is_some())
}

#[test]
fn every_name_of_the_app_is_recognized() {
    for name in ["KuHu", " kuhu ", "คู่หู", "Ku Hu", "kuhu.exe"] {
        assert!(is_app_name(name), "{name}");
    }
    for name in ["", "Dia", "WhatsApp", "คู่มือ"] {
        assert!(!is_app_name(name), "{name}");
    }
}

#[test]
fn calling_the_app_by_its_name_starts_it_and_talk_about_a_partner_does_not() {
    for (heard, request) in [
        ("คู่หู", ""), ("คู่หู!", ""), ("เฮ้ คู่หู", ""), ("เท คู่หู", ""), ("เฮดคู่หู", ""), ("เอ๊ะ โกหู", ""), ("คู่หูครับ", ""), ("คู่หู ได้ยินไหม", ""), ("สวัสดีคู่หู", ""), ("สวัสดีครับ คู่หู", ""), ("Hey, KuHu!", ""),
        ("เฮ้ คู่หู เปิด YouTube ให้หน่อย", "เปิด YouTube ให้หน่อย"),
        ("เห๊กู้หูอันนี้คืออะไร", "อันนี้คืออะไร"),
        ("คู่หู นี่คืออะไร", "นี่คืออะไร"),
        ("คู่หู คนนี้คือใคร", "คนนี้คือใคร"),
        ("คุณหูช่วยอธิบายตรงนี้หน่อย", "ช่วยอธิบายตรงนี้หน่อย"),
        ("คู่หูวันนี้อากาศเป็นอย่างไร", "วันนี้อากาศเป็นอย่างไร"),
        ("คู่หู เมืองหลวงของฝรั่งเศสคือเมืองอะไร", "เมืองหลวงของฝรั่งเศสคือเมืองอะไร"),
        ("คู่หู ผมอยากได้เพลงเบาๆ", "ผมอยากได้เพลงเบาๆ"),
        ("โอเค คู่หู สอนวิธีแปลงไฟล์เป็น PDF หน่อย", "สอนวิธีแปลงไฟล์เป็น PDF หน่อย"),
        ("Hey KuHu, what does this mean?", "what does this mean?"),
        ("KuHu, open YouTube", "open YouTube"),
        ("Hey Ku Hu explain GitHub.", "explain GitHub."),
        ("Hey koo-hoo, what does this mean?", "what does this mean?"),
        ("Okay, cuckoo, what is this button?", "what is this button?"),
    ] {
        assert_eq!(called(heard), Some(request), "{heard}");
        assert!(may_call(heard), "{heard}");
    }
    for aside in [
        "", "คู่หูของผมไปไหนแล้ว", "เขาเป็นคู่หูกันมานาน", "นี่คือคู่หูคนใหม่ของฉัน", "คู่หูคู่นี้เก่งมาก", "หนังเรื่องคู่หูตำรวจสนุกดี", "เมื่อวานคู่หูผมโทรมา", "คู่หูตำรวจเรื่องนี้สนุกไหม", "คู่หูไปไหน", "คู่หูหายไปไหน", "คู่หูเขาเป็นใคร", "คู่หู โน้ตแพด",
        "เฮ้ ไปกินข้าวกัน", "ประตูห้องน้ำเปิดอยู่", "คุณฟังอยู่ไหน", "กู้เงินมาซื้อบ้าน", "คู่มือเล่มนี้อ่านยาก", "เฮ้ คุณทำอะไรอยู่", "KuHu is really fast now", "KuHu's repo", "push the KuHu repo", "say Hey KuHu", "history of KuHu",
        "Hey you", "Hey Dive, open YouTube", "Cuckoo clocks are loud", "เปิดยูทูปหน่อย",
    ] {
        assert_eq!(called(aside), None, "{aside}");
    }
    for start in ["", "เฮ้", "เฮ้ คู่", "สวัสดีครับ"] {
        assert!(may_call(start), "{start}");
    }
    for talk in ["วันนี้อากาศดี", "เฮ้ ไปกินข้าวกัน", "กู้เงิน", "Hey you"] {
        assert!(!may_call(talk), "{talk}");
    }
}
