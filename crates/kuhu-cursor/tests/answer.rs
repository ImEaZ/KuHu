//! Manual check of a written answer and a mark on the real screen. Sends no mouse or keyboard input.
#![cfg(windows)]

use kuhu_cursor::annotate::{AnnotationItem, clear_screen_annotations, show_screen_annotations};
use kuhu_cursor::screenshot::{ScreenResolution, ScreenshotScope, capture_raw_bgra_frame};
use std::time::Duration;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible,
    SetWindowDisplayAffinity, WDA_NONE,
};

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == std::process::id() {
        let mut name = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
        // EnumWindows runs synchronously while the caller owns this list.
        unsafe { &mut *(data.0 as *mut Vec<(String, HWND)>) }.push((String::from_utf16_lossy(&name[..len]), hwnd));
    }
    BOOL(1)
}

/// The overlay of this class that is showing, and where it is.
fn overlay(class: &str) -> (HWND, RECT) {
    let mut found: Vec<(String, HWND)> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(std::ptr::addr_of_mut!(found) as isize)) };
    let hwnd = found.iter().find(|(name, w)| name == class && unsafe { IsWindowVisible(*w) }.as_bool()).unwrap_or_else(|| panic!("no {class}")).1;
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.unwrap();
    (hwnd, rect)
}

/// Room for the shadow around an answer, as in `card.rs`.
const MARGIN: i32 = 26;

fn boxed(x: i32, y: i32, label: &str) -> AnnotationItem {
    AnnotationItem::Box { x, y, width: 260, height: 40, color: None, label: Some(label.into()) }
}

#[test]
#[ignore = "Writes a short answer and marks on an interactive Windows desktop, and saves a picture of that spot to ANSWER_PNG"]
fn an_answer_and_a_mark_appear_without_taking_focus() {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }.unwrap();
    let text = "คลิปที่มียอดวิวเยอะที่สุดคือ The Little Dragon มี 1.2 ล้านวิว อยู่แถวบนสุด กดปุ่มเล่นได้เลยครับ";
    for part in ["คลิปที่มียอดวิว", "คลิปที่มียอดวิวเยอะที่สุดคือ The Li"] {
        kuhu_cursor::stream_caption(part);
        std::thread::sleep(Duration::from_millis(400));
    }
    kuhu_cursor::show_caption(text, Duration::from_secs(5));
    std::thread::sleep(Duration::from_millis(1500));
    let first = overlay("KuHuAnswerClass").1;
    // A mark right on the answer, which has to give way.
    show_screen_annotations(vec![boxed(first.left + MARGIN + 60, first.top + MARGIN + 10, "ปุ่มที่ต้องกด")], 4500, false).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    let ((window, answer), (ink, mark)) = (overlay("KuHuAnswerClass"), overlay("KuHuScreenAnnotateClass"));
    println!("answer {first:?}\nthen {answer:?}\nmark {mark:?}");
    let clear = answer.right - MARGIN <= first.left + MARGIN + 60 || answer.left + MARGIN >= first.left + MARGIN + 320
        || answer.bottom - MARGIN <= first.top + MARGIN + 10 || answer.top + MARGIN >= first.top + MARGIN + 50;
    let mut front = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut front)) };
    if let Ok(path) = std::env::var("ANSWER_PNG") {
        for hwnd in [window, ink] { let _ = unsafe { SetWindowDisplayAffinity(hwnd, WDA_NONE) }; }
        std::thread::sleep(Duration::from_millis(60));
        let (left, top) = (answer.left.min(mark.left), answer.top.min(mark.top));
        let shot = capture_raw_bgra_frame(ScreenResolution::P720, ScreenshotScope::Region {
            left, top, width: answer.right.max(mark.right) - left, height: answer.bottom.max(mark.bottom) - top,
        })
        .unwrap();
        let rgb = shot.bgra.chunks_exact(4).flat_map(|p| [p[2], p[1], p[0]]).collect();
        image::RgbImage::from_raw(shot.width, shot.height, rgb).unwrap().save(path).unwrap();
    }
    clear_screen_annotations().unwrap();
    kuhu_cursor::clear_caption();
    std::thread::sleep(Duration::from_millis(300));
    assert_ne!(front, std::process::id(), "an overlay took the focus");
    assert!(clear, "the answer covers the mark");
}
