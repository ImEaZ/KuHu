//! Takes over the settings, memory and speech models of BUA Dive, the app KuHu was made from.
use anyhow::{Context, Result};
use std::{fs, path::Path};

const OLD: &str = "BUADive-Computer";
const NEW: &str = "KuHu";

/// Call before anything reads the settings, and do not start when it fails: a start with empty
/// settings would create the new folder, and the old one would never be taken over.
pub fn take_over() -> Result<()> {
    let settings = kuhu_core::paths::config_root();
    let old = settings.join(OLD);
    if !old.is_dir() || settings.join(NEW).exists() {
        return Ok(());
    }
    #[cfg(windows)]
    anyhow::ensure!(
        !crate::instance::old_app_is_open(&old.join("config.json")),
        "BUA Dive is still open. Right-click its tray icon and choose Quit, then open KuHu again. \
         KuHu will take over its settings, memory and speech models."
    );
    let data = kuhu_core::paths::local_data_root().unwrap_or_else(|| settings.clone());
    move_folders(&settings, &data)
}

/// The settings folder moves last, so an interrupted move continues at the next start.
fn move_folders(settings: &Path, data: &Path) -> Result<()> {
    let (old, new) = (data.join(OLD), data.join(NEW));
    if data != settings && old.is_dir() && !new.exists() {
        rename(&old, &new)?;
    }
    // The settings name the speech model by its full path.
    let json = |path: &Path| serde_json::to_string(&path.to_string_lossy()).map(|s| s.trim_matches('"').to_owned());
    let (from, to) = (json(&old)?, json(&new)?);
    edit(&settings.join(OLD).join("config.json"), |text| text.replace(&from, &to))?;
    for file in ["scratchpad.md", "memory.md"] {
        edit(&settings.join(OLD).join("memory").join(file), |text| text.replacen("# BUADive ", "# KuHu ", 1))?;
    }
    rename(&settings.join(OLD), &settings.join(NEW))
}

fn edit(file: &Path, change: impl Fn(&str) -> String) -> Result<()> {
    let Ok(text) = fs::read_to_string(file) else { return Ok(()) };
    let changed = change(&text);
    if changed != text {
        fs::write(file, changed).with_context(|| format!("Could not update {}", file.display()))?;
    }
    Ok(())
}

fn rename(from: &Path, to: &Path) -> Result<()> {
    #[cfg(windows)]
    let moved = crate::package::rename_with_retry(from, to);
    #[cfg(not(windows))]
    let moved = fs::rename(from, to);
    moved.with_context(|| {
        format!("Could not rename {} to {NEW}. Close BUA Dive and any window that shows this folder, then open KuHu again", from.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// Folders as the old app left them. Returns the parents of settings and models.
    fn old_app(test: &str) -> (PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("kuhu-old-data-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (settings, data) = (root.join("Roaming"), root.join("Local"));
        fs::create_dir_all(settings.join(OLD).join("memory")).unwrap();
        fs::create_dir_all(data.join(OLD).join("models")).unwrap();
        let model = data.join(OLD).join("models").join("thai.gguf");
        fs::write(&model, "weights").unwrap();
        fs::write(settings.join(OLD).join("config.json"), serde_json::json!({ "model": model, "name": "ไทย" }).to_string()).unwrap();
        fs::write(settings.join(OLD).join("memory/memory.md"), "# BUADive Long-Term Memory\n\n## BUADive notes\nstay\n").unwrap();
        (settings, data)
    }

    #[test]
    fn settings_models_and_memory_come_over_once() {
        let (settings, data) = old_app("move");
        move_folders(&settings, &data).unwrap();

        assert!(!settings.join(OLD).exists() && !data.join(OLD).exists());
        let config: serde_json::Value = serde_json::from_slice(&fs::read(settings.join(NEW).join("config.json")).unwrap()).unwrap();
        assert_eq!(fs::read_to_string(config["model"].as_str().unwrap()).unwrap(), "weights");
        assert_eq!(config["name"], "ไทย");
        // Only the app's own heading changes, never what the user saved below it.
        assert_eq!(fs::read_to_string(settings.join(NEW).join("memory/memory.md")).unwrap(), "# KuHu Long-Term Memory\n\n## BUADive notes\nstay\n");
        fs::remove_dir_all(settings.parent().unwrap()).unwrap();
    }

    /// Windows refuses to rename a folder while a file in it is open.
    #[cfg(windows)]
    #[test]
    fn a_folder_in_use_keeps_everything_for_the_next_start() {
        let (settings, data) = old_app("busy");
        let model = fs::File::open(data.join(OLD).join("models/thai.gguf")).unwrap();
        let error = move_folders(&settings, &data).unwrap_err();
        assert!(format!("{error:#}").contains("open KuHu again"), "{error:#}");
        assert!(settings.join(OLD).join("config.json").is_file() && !settings.join(NEW).exists());

        drop(model);
        // The models may already have moved when the settings could not.
        let config = fs::File::open(settings.join(OLD).join("config.json")).unwrap();
        move_folders(&settings, &data).unwrap_err();
        assert!(data.join(NEW).exists() && !settings.join(NEW).exists());
        drop(config);
        move_folders(&settings, &data).unwrap();
        assert!(settings.join(NEW).join("config.json").is_file());
        fs::remove_dir_all(settings.parent().unwrap()).unwrap();
    }
}
