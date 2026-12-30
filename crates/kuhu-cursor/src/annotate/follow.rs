//! Keeps marks on what they point at while windows move and pages scroll.
use super::stage::Cmd;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Left, top, right and bottom on the screen.
pub type Bounds = (i32, i32, i32, i32);

/// Where a control is now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Found {
    At(Bounds),
    /// It exists, but is scrolled out of view.
    Hidden,
    /// It no longer exists.
    Gone,
}

/// Asks a control where it is. May take a while, so it runs on its own thread. `None` if the
/// control didn't answer this time.
pub type Locate = Box<dyn FnMut() -> Option<Found> + Send>;

/// What a mark stays attached to: a window, and something inside it.
pub struct Pin {
    pub window: isize,
    pub locate: Option<Locate>,
}

/// News about a control, with positions measured from the top left corner of its window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seen {
    At(Bounds),
    Hidden,
    Covered(bool),
    Gone,
}

pub enum Task {
    Follow { id: u64, pin: Pin, at: Bounds },
    Forget(u64),
}

struct Watched {
    id: u64,
    pin: Pin,
    last: Option<Seen>,
    covered: bool,
    /// The control's place on the screen.
    at: Bounds,
}

const PAUSE: Duration = Duration::from_millis(16);

pub fn run(tasks: mpsc::Receiver<Task>, news: mpsc::Sender<Cmd>) {
    let mut all: Vec<Watched> = Vec::new();
    let mut pause = PAUSE;
    loop {
        let task = if all.is_empty() {
            match tasks.recv() { Ok(task) => Some(task), Err(_) => return }
        } else {
            match tasks.recv_timeout(pause) {
                Ok(task) => Some(task),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        };
        match task {
            Some(Task::Follow { id, pin, at }) => {
                all.retain(|w| w.id != id);
                all.push(Watched { id, pin, last: None, covered: false, at });
            }
            Some(Task::Forget(id)) => all.retain(|w| w.id != id),
            None => {}
        }
        let began = Instant::now();
        for watched in &mut all {
            for seen in watched.look() {
                if news.send(Cmd::Seen(watched.id, seen)).is_err() {
                    return;
                }
            }
        }
        // A slow app isn't asked more often than it can answer.
        pause = PAUSE.max(began.elapsed() * 8).min(Duration::from_secs(1));
    }
}

impl Watched {
    fn look(&mut self) -> Vec<Seen> {
        let mut news = Vec::new();
        let Some(before) = origin(self.pin.window) else { return news };
        if let Some(found) = self.pin.locate.as_mut().and_then(|locate| locate()) {
            // While the window moves, the two positions don't belong together.
            if origin(self.pin.window) != Some(before) {
                return news;
            }
            let seen = match found {
                Found::At(r) => {
                    self.at = r;
                    Seen::At((r.0 - before.0, r.1 - before.1, r.2 - before.0, r.3 - before.1))
                }
                Found::Hidden => Seen::Hidden,
                Found::Gone => Seen::Gone,
            };
            if self.last != Some(seen) {
                self.last = Some(seen);
                news.push(seen);
            }
        }
        let covered = covered(self.pin.window, self.at);
        if covered != self.covered {
            self.covered = covered;
            news.push(Seen::Covered(covered));
        }
        news
    }
}

#[cfg(windows)]
mod platform {
    use super::Bounds;
    use windows::Win32::Foundation::{HWND, POINT, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, WindowFromPoint};

    /// Top left corner of a window, or `None` while it is closed, hidden or minimised.
    pub fn origin(window: isize) -> Option<(i32, i32)> {
        let hwnd = HWND(window as *mut _);
        let mut rect = RECT::default();
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return None;
            }
            GetWindowRect(hwnd, &mut rect).ok()?;
        }
        Some((rect.left, rect.top))
    }

    /// Whether a window belongs to KuHu.
    pub fn is_own_window(window: isize) -> bool {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut pid)) };
        pid == std::process::id()
    }

    pub fn root_at(x: i32, y: i32) -> isize {
        unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT).0 as isize }
    }

    /// The window that shows a place of an app: a menu in front of `window`, or `window` itself.
    pub fn window_for(x: i32, y: i32, window: isize) -> isize {
        let process = |window: isize| {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut pid)) };
            pid
        };
        let front = root_at(x, y);
        if window == 0 || front != 0 && process(front) == process(window) { front } else { window }
    }

    /// Whether another window is in front of most of an area. Click-through windows don't count.
    pub fn covered(window: isize, (l, t, r, b): Bounds) -> bool {
        let at = |across: i32, down: i32| root_at(l + (r - l) * across / 4, t + (b - t) * down / 4) != window;
        [(2, 2), (1, 1), (3, 1), (1, 3), (3, 3)].into_iter().filter(|p| at(p.0, p.1)).count() >= 3
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Bounds;

    pub fn origin(_window: isize) -> Option<(i32, i32)> {
        Some((0, 0))
    }

    pub fn is_own_window(_window: isize) -> bool {
        false
    }

    pub fn root_at(_x: i32, _y: i32) -> isize {
        0
    }

    pub fn window_for(_x: i32, _y: i32, window: isize) -> isize {
        window
    }

    pub fn covered(_window: isize, _area: Bounds) -> bool {
        false
    }
}

pub use platform::{is_own_window, origin as corner, window_for};
pub(super) use platform::origin;
use platform::covered;
