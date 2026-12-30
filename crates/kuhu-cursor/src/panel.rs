//! The click-through, always-on-top surface behind the cursor and screen annotations.

#[cfg(windows)]
#[path = "panel/windows.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "panel/macos.rs"]
mod platform;
#[cfg(target_os = "linux")]
#[path = "panel/linux.rs"]
mod platform;

pub(crate) use platform::*;
#[cfg(target_os = "macos")]
pub use platform::{appkit_rect, escape_down, image_from_pixmap, new_panel, on_main, show_image};
#[cfg(target_os = "linux")]
pub use platform::{Panel, escape_down};

/// When each frame was drawn, and whether another one was to follow it.
#[cfg(test)]
pub(crate) mod frames {
    use std::sync::Mutex;
    use std::time::Instant;

    pub static FRAMES: Mutex<Vec<(Instant, bool)>> = Mutex::new(Vec::new());

    pub fn note(now: Instant, busy: bool) {
        FRAMES.lock().unwrap().push((now, busy));
    }
}
