/// What people call the app, in lower case. "คู่หู" is Thai for a partner.
pub const SPOKEN_NAMES: &[&str] = &["kuhu", "ku hu", "koo hoo", "คู่หู"];

/// Whether `name` is this app, by its name or its process.
pub fn is_app_name(name: &str) -> bool {
    let compact = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
    let name = compact(name);
    name == "kuhuexe" || SPOKEN_NAMES.iter().any(|n| name == compact(n))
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
