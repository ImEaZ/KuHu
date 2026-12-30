//! What the person does with mouse and keyboard. It only looks, so nothing gets in their way, and
//! it doesn't know which letters they type.
use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    Press(Button, i32, i32),
    Release(Button, i32, i32),
    Enter,
    Tab,
    Space,
    /// Some other key.
    Key,
    /// The shortcut given to `Listening::expect`.
    Shortcut,
}

/// What was held down at the last look. Look often, or short clicks lose their place.
#[derive(Default)]
struct Hands {
    down: [bool; 5],
    pointer: (i32, i32),
    input: u32,
}

impl Hands {
    /// Everything since the last look.
    fn look(&mut self) -> Vec<Did> {
        let mut news = Vec::new();
        let pointer = crate::input::cursor_pos().unwrap_or(self.pointer);
        for (i, was) in self.down.iter_mut().enumerate() {
            let (now, tapped) = platform::state(i);
            let button = [Button::Left, Button::Right].get(i).copied();
            if (now || tapped) && !*was {
                news.push(match (button, i) {
                    (Some(button), _) => Did::Press(button, pointer.0, pointer.1),
                    (None, 2) => Did::Enter,
                    (None, 3) => Did::Tab,
                    _ => Did::Space,
                });
            }
            if let Some(button) = button.filter(|_| !now && (*was || tapped)) {
                news.push(Did::Release(button, pointer.0, pointer.1));
            }
            *was = now;
        }
        let input = platform::last_input();
        // Input that is neither the pointer nor a known key.
        if input != self.input && pointer == self.pointer && news.is_empty() && !self.down[0] && !self.down[1] {
            news.push(Did::Key);
        }
        (self.pointer, self.input) = (pointer, input);
        news
    }
}

/// Reports what the person does until this is dropped.
pub struct Listening {
    stop: Arc<AtomicBool>,
    shortcut: Arc<Mutex<Option<String>>>,
}

impl Listening {
    /// Reports `Did::Shortcut` when these keys are held down together.
    pub fn expect(&self, shortcut: Option<&str>) {
        *self.shortcut.lock() = shortcut.map(str::to_owned);
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn listen(tell: impl Fn(Did) + Send + 'static) -> std::io::Result<Listening> {
    let listening = Listening { stop: Arc::default(), shortcut: Arc::default() };
    let (stop, shortcut) = (listening.stop.clone(), listening.shortcut.clone());
    std::thread::Builder::new().name("kuhu-hands".into()).spawn(move || {
        let (mut hands, mut held) = (Hands::default(), false);
        // What is held down already doesn't count.
        hands.look();
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(4));
            hands.look().into_iter().for_each(&tell);
            let holding = shortcut.lock().as_deref().is_some_and(platform::holding);
            if holding && !held {
                tell(Did::Shortcut);
            }
            held = holding;
        }
    })?;
    Ok(listening)
}

/// Whether a shortcut such as `ctrl+s` can be recognised.
pub fn knows(shortcut: &str) -> bool {
    platform::knows(shortcut)
}

/// How long nobody touched mouse or keyboard.
pub fn idle() -> Duration {
    platform::idle()
}

#[cfg(windows)]
mod platform {
    use crate::input::keys_of;
    use std::time::Duration;
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VIRTUAL_KEY, VK_LBUTTON, VK_LWIN, VK_RBUTTON, VK_RETURN, VK_RWIN, VK_SPACE, VK_TAB,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};

    fn key(vk: VIRTUAL_KEY) -> (bool, bool) {
        let state = unsafe { GetAsyncKeyState(i32::from(vk.0)) } as u16;
        (state & 0x8000 != 0, state & 1 != 0)
    }

    /// Whether it is down, and whether it went down since the last call.
    pub fn state(index: usize) -> (bool, bool) {
        // This reports the physical buttons, and left-handed people swap them.
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        key(match (index, swapped) {
            (0, false) | (1, true) => VK_LBUTTON,
            (0, true) | (1, false) => VK_RBUTTON,
            (2, _) => VK_RETURN,
            (3, _) => VK_TAB,
            _ => VK_SPACE,
        })
    }

    pub fn holding(shortcut: &str) -> bool {
        let down = |k: VIRTUAL_KEY| key(k).0 || k == VK_LWIN && key(VK_RWIN).0;
        keys_of(shortcut).is_ok_and(|keys| !keys.is_empty() && keys.into_iter().all(down))
    }

    pub fn knows(shortcut: &str) -> bool {
        keys_of(shortcut).is_ok_and(|keys| !keys.is_empty())
    }

    pub fn last_input() -> u32 {
        let mut last = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if unsafe { GetLastInputInfo(&mut last) }.as_bool() { last.dwTime } else { 0 }
    }

    pub fn idle() -> Duration {
        let last = last_input();
        // The clock starts again after 49 days.
        Duration::from_millis(if last == 0 { 0 } else { u64::from(unsafe { GetTickCount() }.wrapping_sub(last)) })
    }
}

/// Guides only run on Windows so far.
#[cfg(not(windows))]
mod platform {
    use std::time::Duration;

    pub fn state(_index: usize) -> (bool, bool) {
        (false, false)
    }

    pub fn holding(_shortcut: &str) -> bool {
        false
    }

    pub fn knows(_shortcut: &str) -> bool {
        false
    }

    pub fn last_input() -> u32 {
        0
    }

    pub fn idle() -> Duration {
        Duration::ZERO
    }
}
