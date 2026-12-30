//! Checks of marks on the real screen: where the ink lands, how even the motion is, and what stays
//! behind. They draw click-through marks for a while and send no input, so they only run when asked:
//! `cargo test --release -p kuhu-cursor --lib screen_tests -- --ignored --nocapture --test-threads 1`
use super::*;
use crate::panel::frames::FRAMES;
use crate::screenshot::{capture_scaled_bgra, primary_screen};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == std::process::id() {
        let mut name = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
        if String::from_utf16_lossy(&name[..len]) == "KuHuScreenAnnotateClass" {
            // EnumWindows runs synchronously while the caller owns this list.
            unsafe { &mut *(data.0 as *mut Vec<HWND>) }.push(hwnd);
        }
    }
    BOOL(1)
}

/// The windows marks are drawn in.
fn overlays() -> Vec<HWND> {
    let mut found: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(std::ptr::addr_of_mut!(found) as isize)) };
    found
}

fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Lets the windows of this thread live for a while.
fn pump(time: u64) {
    let until = Instant::now() + Duration::from_millis(time);
    let mut message = MSG::default();
    loop {
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() { unsafe { DispatchMessageW(&message) }; }
        if Instant::now() >= until { return }
        wait(1);
    }
}

/// Marks are left out of pictures of the screen, except in these tests.
fn let_marks_be_seen() {
    for hwnd in overlays() { let _ = unsafe { SetWindowDisplayAffinity(hwnd, WDA_NONE) }; }
}

const BLUE: u32 = 0x00ff5a00;
const PINK: &str = "#ff2d78";
fn is_blue(p: &[u8]) -> bool { p[0] > 230 && p[2] < 40 }
fn is_pink(p: &[u8]) -> bool { p[2] > 210 && p[1] < 110 && p[0] < 190 }

/// Where the target and the ink are in one picture of the screen, as `(left, top, right, bottom)`.
fn seen((left, top, w, h): (i32, i32, i32, i32)) -> [Option<Bounds>; 2] {
    let picture = capture_scaled_bgra(None, left, top, w, h, w, h).unwrap();
    [is_blue, is_pink].map(|is: fn(&[u8]) -> bool| {
        let (mut all, mut count) = ((i32::MAX, i32::MAX, i32::MIN, i32::MIN), 0);
        for (i, _) in picture.chunks_exact(4).enumerate().filter(|p| is(p.1)) {
            let (x, y) = (i as i32 % w, i as i32 / w);
            (all, count) = ((all.0.min(x), all.1.min(y), all.2.max(x + 1), all.3.max(y + 1)), count + 1);
        }
        (count > 60).then_some(all)
    })
}

fn middle(b: Bounds) -> (f32, f32) {
    ((b.0 + b.2) as f32 / 2., (b.1 + b.3) as f32 / 2.)
}

fn aware() {
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

fn percentile(sorted: &[f32], part: f32) -> f32 {
    sorted[((sorted.len() - 1) as f32 * part).round() as usize]
}

#[test]
#[ignore = "Draws on the real screen for a few seconds"]
fn ink_lands_around_its_target_to_the_pixel() {
    aware();
    let (_, _, sw, sh) = primary_screen();
    warm_up();
    wait(300);
    let (mut off, mut touched) = (Vec::new(), 0);
    for round in 0..8usize {
        // Places spread over the whole screen, from icons to wide rows. Each is on a sheet of its own,
        // so whatever is new there is ink.
        let targets: Vec<(i32, i32, i32, i32)> = (0..8usize).map(|i| {
            let (w, h) = [(18, 18), (32, 32), (96, 28), (180, 34), (420, 24), (260, 90)][(round + i) % 6];
            let spread = |n: usize, room: i32| 45 + ((n * 7919 + 13) % 997) as i32 * (room - 90) / 997;
            let (cell_w, cell_h) = (sw / 4, sh / 2);
            let n = round * 8 + i;
            ((i as i32 % 4) * cell_w + spread(n, cell_w - w), (i as i32 / 4) * cell_h + spread(n * 3 + 1, cell_h - h), w, h)
        }).collect();
        let color = [0x00ffffff, 0x001e1b1a, 0x00df6c2d, 0x004db7ff, 0x00808080][round % 5];
        let sheets: Vec<HWND> = targets.iter().map(|(x, y, w, h)| sheet(color, (x - 40, y - 40, w + 80, h + 80), None)).collect();
        pump(120);
        let look = |(x, y, w, h): &(i32, i32, i32, i32)| capture_scaled_bgra(None, x - 40, y - 40, w + 80, h + 80, w + 80, h + 80).unwrap();
        let before: Vec<_> = targets.iter().map(look).collect();
        for (x, y, w, h) in &targets { show_marks(vec![boxed(*x, *y, *w, *h, None).into()], 0, true, None).unwrap(); }
        wait(150);
        let_marks_be_seen();
        wait(560);
        let after: Vec<_> = targets.iter().map(look).collect();
        clear_screen_annotations().unwrap();
        wait(170);
        for sheet in sheets { let _ = unsafe { DestroyWindow(sheet) }; }
        for ((target, before), after) in targets.iter().zip(before).zip(after) {
            let (x, y, w, h) = *target;
            let (cw, ch) = (w + 80, h + 80);
            // Its soft glow doesn't count.
            let ink = |cx: i32, cy: i32| {
                let at = ((cy * cw + cx) * 4) as usize;
                let (was, is) = (&before[at..at + 3], &after[at..at + 3]);
                let change: u32 = was.iter().zip(is).map(|(a, b)| u32::from(a.abs_diff(*b))).sum();
                change > 150 && is.iter().max().unwrap() - is.iter().min().unwrap() > 110
            };
            let marked: Vec<(i32, i32)> = (0..ch).flat_map(|cy| (0..cw).map(move |cx| (cx, cy))).filter(|p| ink(p.0, p.1)).collect();
            assert!(marked.len() > 60, "{w}x{h} at {x},{y}: no ink on {color:06x}");
            touched += marked.iter().filter(|p| p.0 >= 40 && p.0 < 40 + w && p.1 >= 40 && p.1 < 40 + h).count();
            let side = |f: fn(&(i32, i32)) -> i32| (marked.iter().map(f).min().unwrap(), marked.iter().map(f).max().unwrap() + 1);
            let ((ml, mr), (mt, mb)) = (side(|p| p.0), side(|p| p.1));
            assert!(ml < 40 && mt < 40 && mr > 40 + w && mb > 40 + h, "{w}x{h} at {x},{y} on {color:06x} is not enclosed: {ml},{mt},{mr},{mb}");
            off.push(((ml + mr) as f32 / 2. - cw as f32 / 2.).hypot((mt + mb) as f32 / 2. - ch as f32 / 2.));
        }
    }
    off.sort_by(f32::total_cmp);
    let worst = off[off.len() - 1];
    println!("{} targets: middle of the loop off by {:.1} px (median), {worst:.1} px (worst); {touched} pixels of ink on a target", off.len(), percentile(&off, 0.5));
    assert!(touched == 0 && worst <= 3.);
}

#[test]
#[ignore = "Draws on the real screen for a few seconds"]
fn motion_keeps_up_with_the_display() {
    aware();
    let (_, _, sw, sh) = primary_screen();
    warm_up();
    wait(400);
    let cases: [(&str, Vec<AnnotationItem>); 3] = [
        ("a button with words", vec![boxed(sw / 2, sh / 2, 120, 30, Some("Press this to save, then choose a folder"))]),
        ("three marks", (0..3).map(|i| boxed(sw / 4 + i * sw / 4, sh / 3 + i * 90, 160, 32, Some("A few words here"))).collect()),
        ("a large frame", vec![boxed(sw / 3, sh / 3, 900.min(sw / 3), 500.min(sh / 3), Some("This whole part"))]),
    ];
    for (name, items) in cases {
        let (mut gaps, mut first) = (Vec::new(), Vec::new());
        for _ in 0..8 {
            FRAMES.lock().unwrap().clear();
            let asked = Instant::now();
            show_marks(items.iter().cloned().map(NewMark::from).collect(), 0, false, None).unwrap();
            wait(1500);
            let frames = std::mem::take(&mut *FRAMES.lock().unwrap());
            let moving: Vec<_> = frames.iter().skip_while(|f| f.0 < asked || !f.1).take_while(|f| f.1).collect();
            first.push((moving[0].0 - asked).as_secs_f32() * 1000.);
            gaps.extend(moving.windows(2).map(|p| (p[1].0 - p[0].0).as_secs_f32() * 1000.));
            clear_screen_annotations().unwrap();
            wait(260);
        }
        report(name, gaps, first);
    }
}

/// `gaps` are the times between frames, and `first` those until the first one, in milliseconds.
fn report(name: &str, mut gaps: Vec<f32>, mut first: Vec<f32>) {
    gaps.sort_by(f32::total_cmp);
    first.sort_by(f32::total_cmp);
    let usual = percentile(&gaps, 0.5);
    let late = gaps.iter().filter(|g| **g > usual * 1.6).count();
    println!(
        "{name}: {:.0} frames a second, {} frames; between frames {usual:.2} ms (p50) {:.2} (p95) {:.2} (p99) {:.2} (longest); {:.1}% late; drawing starts after {:.1} ms (p50) {:.1} (worst)",
        1000. / usual, gaps.len(), percentile(&gaps, 0.95), percentile(&gaps, 0.99), gaps[gaps.len() - 1],
        late as f32 * 100. / gaps.len() as f32, percentile(&first, 0.5), first[first.len() - 1],
    );
}

#[test]
#[ignore = "Writes on the real screen for a few seconds"]
fn answers_are_written_as_smoothly_as_marks_are_drawn() {
    aware();
    let short = "คลิปที่มียอดวิวเยอะที่สุดคือ The Little Dragon มี 1.2 ล้านวิว อยู่แถวบนสุด";
    let long = format!("{short} กดปุ่มเล่นได้เลยครับ แล้วกดหัวใจถ้าชอบ This one is longer, so it takes a few more lines to write. ").repeat(4);
    for (name, text, streamed) in [("an answer", short, false), ("a long answer that arrives in parts", long.as_str(), true)] {
        let (mut gaps, mut first) = (Vec::new(), Vec::new());
        for _ in 0..5 {
            FRAMES.lock().unwrap().clear();
            let asked = Instant::now();
            if streamed {
                // About as fast as a model writes.
                for end in (0..text.len()).step_by(24).filter(|i| text.is_char_boundary(*i)) {
                    crate::stream_caption(&text[..end]);
                    wait(40);
                }
            }
            crate::show_caption(text, Duration::from_secs(9));
            wait(1700);
            let frames = std::mem::take(&mut *FRAMES.lock().unwrap());
            let moving: Vec<_> = frames.iter().skip_while(|f| f.0 < asked || !f.1).take_while(|f| f.1).collect();
            first.push((moving[0].0 - asked).as_secs_f32() * 1000.);
            gaps.extend(moving.windows(2).map(|p| (p[1].0 - p[0].0).as_secs_f32() * 1000.));
            crate::clear_caption();
            wait(300);
        }
        report(name, gaps, first);
    }
}

fn boxed(x: i32, y: i32, width: i32, height: i32, label: Option<&str>) -> AnnotationItem {
    AnnotationItem::Box { x, y, width, height, color: None, label: label.map(str::to_owned) }
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetGuiResources(process: windows::Win32::Foundation::HANDLE, flags: u32) -> u32;
}

#[repr(C)]
#[derive(Default)]
struct Memory {
    size: u32,
    faults: u32,
    peak_working: usize,
    working: usize,
    peak_paged: usize,
    paged: usize,
    peak_nonpaged: usize,
    nonpaged: usize,
    committed: usize,
    peak_committed: usize,
    private: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn K32GetProcessMemoryInfo(process: windows::Win32::Foundation::HANDLE, memory: *mut Memory, size: u32) -> BOOL;
}

/// Drawing objects, windows and private memory in megabytes of this program.
fn held() -> (u32, u32, f32) {
    let mut memory = Memory { size: std::mem::size_of::<Memory>() as u32, ..Default::default() };
    unsafe {
        let process = GetCurrentProcess();
        let _ = K32GetProcessMemoryInfo(process, &mut memory, memory.size);
        (GetGuiResources(process, 0), GetGuiResources(process, 1), memory.private as f32 / 1048576.)
    }
}

#[test]
#[ignore = "Draws on the real screen for about 40 seconds"]
fn nothing_is_left_behind_after_hundreds_of_marks() {
    aware();
    let (_, _, sw, sh) = primary_screen();
    warm_up();
    let round = |n: usize| {
        for i in 0..n as i32 {
            let at = |k: i32| (80 + (i * 137 + k * 611) % (sw - 500), 80 + (i * 89 + k * 307) % (sh - 260));
            let items = (0..1 + i % 4).map(|k| { let (x, y) = at(k); boxed(x, y, 40 + (i * 13) % 300, 20 + (i * 7) % 60, (k % 2 == 0).then_some("Some words beside it")) });
            show_marks(items.map(NewMark::from).collect(), 0, i % 5 == 0, None).unwrap();
            wait(45);
            // Often replaced, removed or cleared in the middle of being drawn.
            if i % 7 == 0 { clear_screen_annotations().unwrap(); }
        }
        clear_screen_annotations().unwrap();
        wait(700);
    };
    round(120);
    let before = held();
    round(600);
    let after = held();
    println!("after 120 marks {before:?}, after 600 more {after:?} (drawing objects, windows, private MB)");
    assert!(after.0 <= before.0 + 4 && after.1 <= before.1 + 4, "{before:?} {after:?}");
    assert!(after.2 < before.2 + 12., "{before:?} {after:?}");
    assert!(overlays().iter().all(|w| !unsafe { IsWindowVisible(*w) }.as_bool()), "a mark is still showing");
}

unsafe extern "system" fn plain_window(hwnd: HWND, message: u32, w: windows::Win32::Foundation::WPARAM, l: LPARAM) -> windows::Win32::Foundation::LRESULT {
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}

/// An empty window of one colour that nobody can click, and that doesn't take the focus.
fn sheet(color: u32, (x, y, w, h): (i32, i32, i32, i32), parent: Option<HWND>) -> HWND {
    unsafe {
        let class = windows::core::HSTRING::from(format!("KuHuTestSheet{color:06x}"));
        let brush = windows::Win32::Graphics::Gdi::CreateSolidBrush(windows::Win32::Foundation::COLORREF(color));
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain_window), lpszClassName: windows::core::PCWSTR(class.as_ptr()), hbrBackground: brush, ..Default::default() });
        let style = if parent.is_some() { WS_CHILD | WS_VISIBLE } else { WS_POPUP };
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, &class, w!("KuHu test"), style, x, y, w, h, parent.unwrap_or_default(), None, None, None).unwrap();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        hwnd
    }
}

#[test]
#[ignore = "Shows a small window and a mark on the real screen for a few seconds"]
fn a_mark_moves_with_its_window() {
    aware();
    let (_, _, sw, sh) = primary_screen();
    let area @ (left, top, cw, ch) = (sw - 1000, sh - 420, 960, 300);
    warm_up();
    let (sender, windows) = std::sync::mpsc::channel();
    // The windows and the thread that moves them, at the pace of the display.
    const TRAVEL: f32 = 560.;
    const PERIOD: f32 = 2.1;
    let mover = std::thread::spawn(move || {
        let back = sheet(0x00f4f4f4, (left, top, cw, ch), None);
        let app = sheet(0x00ffffff, (left + 40, top + 40, 300, 200), None);
        let _target = sheet(BLUE, (90, 80, 120, 40), Some(app));
        sender.send(app.0 as isize).unwrap();
        pump(1500);
        let began = Instant::now();
        while began.elapsed() < Duration::from_millis(4200) {
            let t = began.elapsed().as_secs_f32();
            let x = left + 40 + (TRAVEL * (0.5 - 0.5 * (t * std::f32::consts::TAU / PERIOD).cos())) as i32;
            let _ = unsafe { SetWindowPos(app, None, x, top + 40, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
            pump(0);
            let _ = unsafe { windows::Win32::Graphics::Dwm::DwmFlush() };
        }
        pump(500);
        unsafe { let _ = (DestroyWindow(app), DestroyWindow(back)); }
    });
    let window = windows.recv().unwrap();
    wait(200);
    let item = AnnotationItem::Box { x: left + 130, y: top + 120, width: 120, height: 40, color: Some(PINK.into()), label: None };
    let pin = Pin { window, locate: None };
    show_marks(vec![NewMark { pin: Some(pin), ..item.into() }], 0, false, None).unwrap();
    wait(100);
    let_marks_be_seen();
    wait(900);
    let apart = || match seen(area) { [Some(target), Some(ink)] => Some(middle(ink).0 - middle(target).0), _ => None };
    let rest = apart().expect("the target and its mark are on the screen");
    let began = Instant::now();
    let mut off = Vec::new();
    while began.elapsed() < Duration::from_millis(4300) {
        if let Some(apart) = apart() { off.push((apart - rest).abs()) }
    }
    clear_screen_annotations().unwrap();
    mover.join().unwrap();
    off.sort_by(f32::total_cmp);
    println!(
        "{} pictures while the window moved, up to {:.0} pixels a second: mark off by {:.0} px (median), {:.0} px (95%), {:.0} px (worst)",
        off.len(), TRAVEL * std::f32::consts::PI / PERIOD, percentile(&off, 0.5), percentile(&off, 0.95), off[off.len() - 1],
    );
    assert!(off.len() > 60 && percentile(&off, 0.95) < 30.);
}

#[test]
#[ignore = "Shows a small window and a mark on the real screen for a few seconds"]
fn a_mark_hides_while_its_control_scrolls_or_is_covered() {
    aware();
    let (_, _, sw, sh) = primary_screen();
    let area @ (left, top, ..) = (sw - 1000, sh - 460, 700, 340);
    warm_up();
    wait(200);
    let app = sheet(0x00ffffff, area, None);
    let target = sheet(BLUE, (300, 40, 120, 40), Some(app));
    pump(100);
    let handle = target.0 as isize;
    // Windows answers here in place of the app.
    let locate = move || {
        let mut r = windows::Win32::Foundation::RECT::default();
        unsafe { GetWindowRect(HWND(handle as _), &mut r) }.ok()?;
        Some(Found::At((r.left, r.top, r.right, r.bottom)))
    };
    let item = AnnotationItem::Box { x: left + 300, y: top + 40, width: 120, height: 40, color: Some(PINK.into()), label: None };
    let pin = Pin { window: app.0 as isize, locate: Some(Box::new(locate)) };
    show_marks(vec![NewMark { pin: Some(pin), ..item.into() }], 0, false, None).unwrap();
    pump(80);
    let_marks_be_seen();
    pump(700);
    let is_around = |[target, ink]: [Option<Bounds>; 2]| target.zip(ink).is_some_and(|(t, i)| {
        let (a, b) = (middle(t), middle(i));
        (a.0 - b.0).hypot(a.1 - b.1) < 2.5 && i.0 < t.0 && i.1 < t.1 && i.2 > t.2 && i.3 > t.3
    });
    assert!(is_around(seen(area)), "{:?}", seen(area));
    // How long until something is true on the screen.
    let until = |what: &str, is: &dyn Fn([Option<Bounds>; 2]) -> bool| {
        let began = Instant::now();
        loop {
            if is(seen(area)) { return began.elapsed().as_secs_f32() * 1000. }
            assert!(began.elapsed() < Duration::from_secs(3), "never {what}: {:?}", seen(area));
            pump(1);
        }
    };
    let (mut wrong, mut back) = (Vec::new(), Vec::new());
    for (from, to) in [(40, 240), (240, 40), (40, 160), (160, 60)] {
        let began = Instant::now();
        let mut last_wrong = 0.;
        for step in 1..=14 {
            let y = from + (to - from) * step / 14;
            let _ = unsafe { SetWindowPos(target, None, 300, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
            pump(14);
            let picture = seen(area);
            if picture[1].is_some() && !is_around(picture) { last_wrong = began.elapsed().as_secs_f32() * 1000.; }
        }
        wrong.push(last_wrong);
        back.push(until("around it again", &is_around));
    }
    println!("scrolled: gone {wrong:.0?} ms after the start, drawn again {back:.0?} ms after the end");
    // Something else comes in front of it for a while.
    let cover = sheet(0x00d0d0d0, (left + 250, top + 20, 260, 200), None);
    let gone = until("hidden", &|p| p[1].is_none());
    pump(300);
    let _ = unsafe { DestroyWindow(cover) };
    let returned = until("back", &is_around);
    // The window is minimised, or closed for good.
    let _ = unsafe { ShowWindow(app, SW_HIDE) };
    pump(250);
    assert!(seen(area)[1].is_none(), "its window is hidden");
    let _ = unsafe { ShowWindow(app, SW_SHOWNOACTIVATE) };
    let shown = until("back with its window", &is_around);
    println!("covered: hidden after {gone:.0} ms, back after {returned:.0} ms; with its window after {shown:.0} ms");
    clear_screen_annotations().unwrap();
    pump(300);
    let _ = unsafe { DestroyWindow(app) };
    assert!(wrong.iter().all(|w| *w < 160.) && back.iter().all(|b| *b < 700.) && gone < 250. && returned < 400.);
}
