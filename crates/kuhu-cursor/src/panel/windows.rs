//! Click-through layered window.
use anyhow::{anyhow, Result};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetMonitorInfoW,
    MonitorFromPoint, SelectObject, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, PeekMessageW,
    RegisterClassW, SetWindowDisplayAffinity, SetWindowPos, ShowWindow, TranslateMessage,
    UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW, HWND_TOPMOST, MSG, PM_REMOVE, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

unsafe extern "system" fn panel_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Must be used only on the thread that created it.
pub(crate) struct Panel {
    hwnd: HWND,
    /// Kept between frames, because making a new one is slower than drawing.
    surface: RefCell<Option<Surface>>,
}

impl Panel {
    pub fn new(class: &str, title: &str) -> Result<Self> {
        let (class, title) = (HSTRING::from(class), HSTRING::from(title));
        unsafe {
            let hinstance = GetModuleHandleW(None)?;
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(panel_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                &class,
                &title,
                WS_POPUP,
                0,
                0,
                16,
                16,
                None,
                None,
                hinstance,
                None,
            )?;
            if hwnd.0.is_null() {
                return Err(anyhow!("CreateWindowExW for an overlay returned null"));
            }
            // Keep cursor and screen-annotation overlays out of AI observation captures.
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            let panel = Self { hwnd, surface: RefCell::default() };
            panel.raise();
            Ok(panel)
        }
    }

    pub fn present(&self, x: i32, y: i32, pixmap: &Pixmap, opacity: f32) {
        let mut surface = self.surface.borrow_mut();
        let (w, h) = (pixmap.width() as i32, pixmap.height() as i32);
        // One that fits is used again, unless it is far too large.
        if !surface.as_ref().is_some_and(|s| s.w >= w && s.h >= h && s.w * s.h <= (w * h * 4).max(250_000)) {
            *surface = None;
            *surface = Surface::new(w, h);
        }
        let Some(surface) = surface.as_ref() else { return };
        surface.fill(pixmap);
        surface.show(self.hwnd, x, y, w, h, opacity);
    }

    /// Moves what was presented last, without sending it again.
    pub fn move_to(&self, x: i32, y: i32, _pixmap: &Pixmap, _opacity: f32) {
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        let _ = unsafe { SetWindowPos(self.hwnd, None, x, y, 0, 0, flags) };
    }

    /// Like `present`, but with the position in points.
    pub fn present_scaled(&self, x: i32, y: i32, pixmap: &Pixmap, _scale: f32, opacity: f32) {
        let scale = main_scale();
        let pixels = |points: i32| (points as f32 * scale).round() as i32;
        self.present(pixels(x), pixels(y), pixmap, opacity);
    }

    pub fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    pub fn set_visible(&self, visible: bool) {
        unsafe {
            let _ = ShowWindow(self.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        if !visible {
            self.surface.take();
        }
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// `(left, top, right, bottom)` of the monitor nearest to a point.
pub(crate) fn monitor_at(x: i32, y: i32) -> Option<(i32, i32, i32, i32)> {
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let monitor = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then(|| {
        let r = info.rcMonitor;
        (r.left, r.top, r.right, r.bottom)
    })
}

/// Pixels per point on the main display, which always starts at (0, 0).
pub(crate) fn main_scale() -> f32 {
    scale_at(0, 0)
}

/// How many screen units make a point on the display nearest to a place.
pub(crate) fn scale_at(x: i32, y: i32) -> f32 {
    let (mut across, mut down) = (96, 96);
    unsafe {
        let monitor = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut across, &mut down);
    }
    (across as f32 / 96.).max(1.)
}

/// `(left, top, right, bottom)` of the main display in points, without the taskbar.
pub(crate) fn main_work_area() -> Option<(i32, i32, i32, i32)> {
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    let scale = main_scale();
    let points = |pixels: i32| (pixels as f32 / scale) as i32;
    unsafe { GetMonitorInfoW(MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY), &mut info) }
        .as_bool()
        .then(|| {
            let r = info.rcWork;
            (points(r.left), points(r.top), points(r.right), points(r.bottom))
        })
}

pub(crate) fn escape_down() -> bool {
    unsafe { (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0 }
}

/// Memory that both this program and Windows can draw from.
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
}

impl Surface {
    fn new(w: i32, h: i32) -> Option<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) if !bits.is_null() => bitmap,
                _ => {
                    let _ = DeleteDC(dc);
                    return None;
                }
            };
            Some(Self { dc, bitmap, before: SelectObject(dc, bitmap), bits: bits.cast(), w, h })
        }
    }

    /// Converts premultiplied RGBA from tiny-skia to the premultiplied BGRA of a layered window.
    fn fill(&self, pixmap: &Pixmap) {
        // SAFETY: the bitmap holds `w * h` pixels, and GDI has finished with it after the flush.
        let to = unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits.cast::<[u8; 4]>(), (self.w * self.h) as usize)
        };
        let width = pixmap.width() as usize;
        for (from, to) in pixmap.data().chunks_exact(width * 4).zip(to.chunks_exact_mut(self.w as usize)) {
            for (s, d) in from.chunks_exact(4).zip(to) {
                *d = [s[2], s[1], s[0], s[3]];
            }
        }
    }

    fn show(&self, hwnd: HWND, x: i32, y: i32, w: i32, h: i32, opacity: f32) {
        let (at, size, from) = (POINT { x, y }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (255. * opacity).round() as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let _ = UpdateLayeredWindow(hwnd, None, Some(&at), Some(&size), self.dc, Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA);
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            let _ = SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Waits until the display is about to show the next picture.
pub(crate) fn next_frame() {
    let began = Instant::now();
    let waited = unsafe { DwmFlush() }.is_ok();
    // It returns at once while the display is off or the session is locked.
    if !waited || began.elapsed() < Duration::from_micros(300) {
        std::thread::sleep(Duration::from_millis(3));
    }
}

pub(crate) fn pump_messages() {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
