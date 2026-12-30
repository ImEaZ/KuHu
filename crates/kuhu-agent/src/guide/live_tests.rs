//! Guides over a small window of their own on the real screen. They send no input: the clicks are
//! only told to the guide, so mouse and keyboard stay with whoever sits there.
//! `cargo test --release -p kuhu-agent --lib live_tests -- --ignored --nocapture --test-threads 1`
use super::*;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

const CHILD: &str = "KUHU_GUIDE_TEST_WINDOW";

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, message, w, l) }
}

/// The window itself, in a process of its own like any app. It does what it reads from its input.
#[test]
#[ignore = "Only started by the tests below"]
fn window_process() {
    if std::env::var_os(CHILD).is_none() {
        return;
    }
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = WNDCLASSW { lpfnWndProc: Some(procedure), lpszClassName: w!("KuHuGuideTest"), hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(16 as _), ..Default::default() };
        RegisterClassW(&class);
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let window = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("KuHuGuideTest"), w!("KuHu guide test"), WS_POPUP | WS_CAPTION,
            sw - 760, sh - 560, 640, 420, None, None, None, None,
        ).unwrap();
        let add = |class: PCWSTR, name: &str, style: u32, (x, y, w, h): (i32, i32, i32, i32)| {
            CreateWindowExW(WINDOW_EX_STYLE(0), class, &HSTRING::from(name), WS_CHILD | WINDOW_STYLE(style), x, y, w, h, window, None, None, None).unwrap().0 as isize
        };
        let shown = WS_VISIBLE.0 | WS_TABSTOP.0;
        let mut all: Vec<(String, isize)> = Vec::new();
        for (i, name) in ["Alpha test", "Beta test", "Gamma test", "Delta test"].into_iter().enumerate() {
            let style = WS_TABSTOP.0 | if i == 0 { WS_VISIBLE.0 } else { 0 };
            all.push((name.into(), add(w!("BUTTON"), name, style, (40 + (i as i32 % 2) * 300, 40 + (i as i32 / 2) * 90, 180, 36))));
        }
        add(w!("STATIC"), "Title of the test:", WS_VISIBLE.0, (40, 240, 180, 24));
        all.push(("text".into(), add(w!("EDIT"), "", shown | WS_BORDER.0, (240, 236, 320, 30))));
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        println!("\nWINDOW {}", window.0 as isize);
        let _ = std::io::stdout().flush();
        let top = window.0 as isize;
        std::thread::spawn(move || {
            let handle = |name: &str| all.iter().find(|a| a.0 == name).map(|a| HWND(a.1 as _)).unwrap();
            for line in std::io::stdin().lines().map_while(Result::ok) {
                let (what, rest) = line.split_once(' ').unwrap_or((&line, ""));
                let numbers: Vec<i32> = rest.split(' ').filter_map(|n| n.parse().ok()).collect();
                match what {
                    "show" => { let _ = ShowWindow(handle(rest), SW_SHOWNA); }
                    "hide" => { let _ = ShowWindow(handle(rest), SW_HIDE); }
                    "write" => { SendMessageW(handle("text"), WM_SETTEXT, WPARAM(0), LPARAM(HSTRING::from(rest).as_ptr() as isize)); }
                    "move" => { let _ = SetWindowPos(HWND(top as _), None, numbers[0], numbers[1], 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
                    _ => break,
                }
            }
            let _ = PostMessageW(HWND(top as _), WM_CLOSE, WPARAM(0), LPARAM(0));
        });
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

struct App {
    window: isize,
    process: Child,
    input: ChildStdin,
}

impl App {
    fn open() -> Self {
        let mut process = Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "guide::walk::live_tests::window_process", "--nocapture"]).env(CHILD, "1")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let mut lines = BufReader::new(process.stdout.take().unwrap()).lines().map_while(Result::ok);
        let window = lines.find_map(|l| l.strip_prefix("WINDOW ")?.trim().parse().ok()).unwrap();
        std::thread::spawn(move || lines.for_each(drop));
        let input = process.stdin.take().unwrap();
        std::thread::sleep(ms(300));
        Self { window, process, input }
    }

    fn tell(&mut self, line: &str) {
        writeln!(self.input, "{line}").unwrap();
        self.input.flush().unwrap();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = writeln!(self.input, "quit");
        std::thread::sleep(ms(150));
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// The window of a test, which isn't in front so that nobody's typing goes there.
static WINDOW: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

pub(in crate::guide) fn window() -> Option<isize> {
    Some(WINDOW.load(std::sync::atomic::Ordering::Relaxed)).filter(|w| *w != 0)
}

/// Where KuHu's own pointer is, if it shows.
fn pointer() -> Option<(i32, i32)> {
    let mut found = HWND::default();
    loop {
        found = unsafe { FindWindowExW(None, found, w!("KuHuCursorOverlayClass"), None) }.ok()?;
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(found, Some(&mut process)) };
        if process == std::process::id() { break }
    }
    let mut at = windows::Win32::Foundation::RECT::default();
    unsafe { GetWindowRect(found, &mut at) }.ok()?;
    unsafe { IsWindowVisible(found) }.as_bool().then_some(((at.left + at.right) / 2, (at.top + at.bottom) / 2))
}

type Shown = Arc<Mutex<Vec<(Instant, String, Option<Bounds>)>>>;

/// The real screen, with the time of each mark.
struct Timed {
    desk: Desk,
    shown: Shown,
}

impl Screen for Timed {
    fn find(&mut self, step: &Step, near: Option<(i32, i32)>) -> Option<Target> { self.desk.find(step, near) }
    fn peek(&mut self, index: usize, step: &Step) { self.desk.peek(index, step) }
    fn read(&mut self, target: &Target) -> Option<Reading> { self.desk.read(target) }
    fn scroll_to(&mut self, step: &Step) { self.desk.scroll_to(step) }
    fn is_changing(&mut self) -> bool { self.desk.is_changing() }
    fn show(&mut self, step: &Step, badge: String, target: Option<&Target>) -> Option<u64> {
        let id = self.desk.show(step, badge, target);
        self.shown.lock().push((Instant::now(), step.say.clone(), target.map(|t| t.at)));
        id
    }
    fn finish(&mut self, mark: u64) { self.desk.finish(mark) }
    fn remove(&mut self, mark: u64) { self.desk.remove(mark) }
    fn call(&mut self, mark: u64) { self.desk.call(mark) }
    fn expect(&mut self, keys: Option<&str>) { self.desk.expect(keys) }
    fn idle(&mut self) -> Duration { ms(0) }
}

struct Run {
    app: App,
    notes: mpsc::Sender<Note>,
    plan: Arc<Mutex<Plan>>,
    shown: Shown,
    thread: std::thread::JoinHandle<()>,
}

fn step(name: &str) -> Step {
    Step { act: Act::Click, say: name.into(), names: vec![name.into()], role: None, text: None, keys: None, enter: false, target: None }
}

fn begin(steps: Vec<Step>) -> Run {
    let app = App::open();
    annotate::warm_up();
    let (notes, rx) = mpsc::channel();
    let plan = Arc::new(Mutex::new(Plan { steps, ..Plan::default() }));
    let desk = Desk::new(UiaEngine::start().unwrap(), None, notes.clone(), app.window).unwrap();
    let shown = Shown::default();
    let walk = Walk::new(Timed { desk, shown: shown.clone() }, plan.clone(), rx, watch::channel(None).0);
    let thread = std::thread::spawn(move || walk.run());
    Run { app, notes, plan, shown, thread }
}

impl Run {
    /// Waits for the mark of a step. Says when it came and where it went.
    fn sees(&self, say: &str, count: usize) -> (Instant, Option<Bounds>) {
        let began = Instant::now();
        loop {
            if let Some(found) = self.shown.lock().iter().filter(|s| s.1 == say).nth(count) { return (found.0, found.2) }
            assert!(began.elapsed() < Duration::from_secs(8), "no mark for {say}: {:?}", self.shown.lock().iter().map(|s| &s.1).collect::<Vec<_>>());
            std::thread::sleep(ms(1));
        }
    }

    fn click(&self, at: Bounds) -> Instant {
        let (x, y) = ((at.0 + at.2) / 2, (at.1 + at.3) / 2);
        for did in [Did::Press(Button::Left, x, y), Did::Release(Button::Left, x, y)] { self.notes.send(Note::Did(did)).unwrap(); }
        Instant::now()
    }

    fn end(self) -> Option<End> {
        let Self { app, thread, plan, .. } = self;
        thread.join().unwrap();
        std::thread::sleep(ms(900));
        drop(app);
        plan.lock().end
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "Shows a small window and marks on the real screen for a few seconds"]
async fn the_next_mark_comes_as_soon_as_its_control_is_there() {
    let names = ["Alpha test", "Beta test", "Gamma test", "Delta test"];
    let rounds = 6;
    let steps = (0..names.len() * rounds).map(|i| step(names[i % names.len()])).collect();
    let mut run = begin(steps);
    let mut times = Vec::new();
    for i in 0..names.len() * rounds {
        let (_, at) = run.sees(names[i % names.len()], i / names.len());
        std::thread::sleep(ms(420));
        let clicked = run.click(at.unwrap());
        // The app shows the next control and takes this one away, as menus and dialogs do.
        run.app.tell(&format!("show {}", names[(i + 1) % names.len()]));
        run.app.tell(&format!("hide {}", names[i % names.len()]));
        if i + 1 < names.len() * rounds {
            let (shown, _) = run.sees(names[(i + 1) % names.len()], (i + 1) / names.len());
            times.push((shown - clicked).as_secs_f32() * 1000.);
        }
    }
    assert_eq!(run.end(), Some(End::Done));
    times.sort_by(f32::total_cmp);
    println!("{} steps: from the click to the next mark {:.0} ms (median), {:.0} ms (95%), {:.0} ms (longest)", times.len(), times[times.len() / 2], times[times.len() * 95 / 100], times[times.len() - 1]);
    assert!(times[times.len() - 1] < 900.);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "Shows a small window and marks on the real screen for a few seconds"]
async fn typing_and_moving_windows_are_followed() {
    let typing = Step { act: Act::Type, say: "Type report".into(), text: Some("report".into()), ..step("Title of the test:") };
    let mut run = begin(vec![step("Alpha test"), typing, step("Beta test")]);
    let (_, first) = run.sees("Alpha test", 0);
    let (l, t, r, b) = first.unwrap();
    // The window goes somewhere else while its step is shown.
    let (x, y) = corner(run.app.window).unwrap();
    for i in 1..=30 {
        run.app.tell(&format!("move {} {}", x - i * 12, y - i * 2));
        std::thread::sleep(ms(8));
    }
    std::thread::sleep(ms(500));
    run.click((l, t, r, b));
    std::thread::sleep(ms(200));
    assert_eq!(run.plan.lock().at, 0, "nothing is there any more");
    run.click((l - 360, t - 60, r - 360, b - 60));
    let (_, field) = run.sees("Type report", 0);
    run.app.tell("show Beta test");
    for text in ["r", "rep", "report"] {
        std::thread::sleep(ms(120));
        run.app.tell(&format!("write {text}"));
        run.notes.send(Note::Did(Did::Key)).unwrap();
    }
    let typed = Instant::now();
    let (next, at) = run.sees("Beta test", 0);
    println!("field at {field:?}; next mark {:.0} ms after the last letter", (next - typed).as_secs_f32() * 1000.);
    std::thread::sleep(ms(400));
    run.click(at.unwrap());
    assert_eq!(run.end(), Some(End::Done));
}

/// Stands in for a model that writes about as fast as a real one. Returns what it was asked.
async fn model(answers: Vec<String>) -> (String, Arc<Mutex<Vec<(Instant, String)>>>) {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    tokio::spawn(async move {
        for answer in answers {
            let (socket, _) = listener.accept().await.unwrap();
            let mut reader = tokio::io::BufReader::new(socket);
            let mut length = 0;
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).await.unwrap() == 0 || line.trim().is_empty() { break }
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") { length = n.trim().parse().unwrap(); }
            }
            let mut body = vec![0; length];
            reader.read_exact(&mut body).await.unwrap();
            seen.lock().push((Instant::now(), String::from_utf8(body).unwrap()));
            let mut socket = reader.into_inner();
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").await.unwrap();
            let letters: Vec<char> = answer.chars().collect();
            for part in letters.chunks(14) {
                let part = serde_json::json!({"choices": [{"index": 0, "delta": {"content": part.iter().collect::<String>()}, "finish_reason": null}]});
                socket.write_all(format!("data: {part}\n\n").as_bytes()).await.unwrap();
                socket.flush().await.unwrap();
                tokio::time::sleep(ms(50)).await;
            }
            socket.write_all(b"data: [DONE]\n\n").await.unwrap();
        }
    });
    (address, asked)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "Shows a small window and marks on the real screen for a few seconds"]
async fn a_whole_request_from_the_question_to_the_last_step() {
    use crate::{AgentHarness, ToolExecutor};
    use kuhu_core::{AppConfig, MemoryStore, ProviderKind, SteerEvent, SteeringHub, TraceStore};
    let mut app = App::open();
    WINDOW.store(app.window, std::sync::atomic::Ordering::Relaxed);
    annotate::warm_up();
    let uia = UiaEngine::start().unwrap();
    let seen = uia.snapshot_window(app.window, 90).await.unwrap();
    let alpha = seen.nodes.iter().find(|n| n.name == "Alpha test").unwrap();
    let place = alpha.center();
    let (address, asked) = model(vec![
        r#"{"steps":[{"tool":"guide","args":{"of":3,"id":"ALPHA","name":"Alpha test","say":"กด Alpha test"}},{"tool":"guide","args":{"name":"Beta test","say":"กด Beta test"}},{"tool":"guide","args":{"name":"Gamma test","say":"กด Gamma test"}},{"tool":"done","args":{"summary":"เท่านี้ก็เสร็จแล้ว"}}]}"#.replace("ALPHA", &alpha.id),
        r#"{"done":"ปุ่มนี้เปิดหน้าถัดไป"}"#.into(),
    ]).await;
    let (hub, traces) = (SteeringHub::new(), TraceStore::new());
    let providers = kuhu_providers::ProviderEngine::new();
    let cursor = kuhu_cursor::CursorAnimator::start(hub.clone(), false).unwrap();
    let mut executor = ToolExecutor::new(uia, Some(cursor), kuhu_cursor::AppCatalog::new_indexed());
    executor.memory = MemoryStore::in_dir(std::env::temp_dir().join(format!("kuhu-guide-test-{}", std::process::id())));
    let memory = executor.memory.root().to_owned();
    let guide = executor.guide.clone();
    let harness = Arc::new(AgentHarness::new(providers.clone(), executor, traces.clone(), hub.clone()));
    let mut cfg = AppConfig { provider: ProviderKind::OpenAiByok, model: "guide-test".into(), animate_cursor: true, network_health_monitoring: false, streaming_execution: true, ..AppConfig::default() };
    cfg.byok.openai_base_url = address;
    cfg.byok.openai_api_key = "test-key".into();
    providers.for_account(cfg.account_id(&cfg.provider)).mark_ready(&cfg.provider, cfg.api(), &cfg.model, cfg.reasoning_effort, cfg.codex_fast_enabled(), 15);

    // The window of the test isn't in front, so it is told to have been read there a moment ago.
    harness.preparer.store_snapshot(seen);
    let mut events = hub.subscribe();
    let goal = SteerEvent::voice_final("สอนวิธีทดสอบหน้าต่างนี้หน่อย", 1).in_session(91).in_utterance(1);
    let began = Instant::now();
    let running = tokio::spawn({ let harness = harness.clone(); async move { harness.run_with_events(goal, cfg, None, None, &mut events).await.unwrap() } });
    let at = |badge: &'static str| {
        let guide = guide.clone();
        async move {
            let since = Instant::now();
            while guide.at().is_none_or(|a| a.0 != badge) {
                assert!(since.elapsed() < Duration::from_secs(12), "never got to {badge}: {:?}", guide.at());
                tokio::time::sleep(ms(2)).await;
            }
            Instant::now()
        }
    };
    let click = |x: i32, y: i32| {
        let (left, top) = corner(window().unwrap()).unwrap();
        let state = guide.state.lock();
        for did in [Did::Press(Button::Left, left + x, top + y), Did::Release(Button::Left, left + x, top + y)] {
            state.walking.as_ref().unwrap().notes.send(Note::Did(did)).unwrap();
        }
    };
    // The pointer sets out before the words of the first step have come, and that step is there before the others.
    let far = |p: (i32, i32)| ((p.0 - place.0) as f32).hypot((p.1 - place.1) as f32);
    let mut way = Vec::new();
    while guide.at().is_none() {
        assert!(began.elapsed() < Duration::from_secs(12), "no guide");
        if let Some(p) = pointer() { way.push((Instant::now(), far(p))); }
        tokio::time::sleep(ms(1)).await;
    }
    let (aimed, from) = *way.first().expect("the pointer sets out before the guide begins");
    assert!(way.last().unwrap().1 <= from, "it goes to the control: {way:?}");
    let first = at("1/3").await;
    let request = asked.lock()[0].0;
    let after = |t: Instant| (t - request).as_secs_f32() * 1000.;
    println!("request sent after {:.0} ms; the pointer sets out {:.0} ms after that, {from:.0} px away; the guide begins after {:.0} ms", (request - began).as_secs_f32() * 1000., after(aimed), after(first));
    tokio::time::sleep(ms(1700)).await;
    // A question in the middle is answered while the step stays.
    hub.send(SteerEvent::voice_final("ปุ่มนี้ทำอะไร", 1).in_session(91).in_utterance(2));
    let since = Instant::now();
    while harness.status().output_text != "ปุ่มนี้เปิดหน้าถัดไป" {
        assert!(since.elapsed() < Duration::from_secs(12), "no answer: {:?}", harness.status());
        tokio::time::sleep(ms(5)).await;
    }
    println!("answered after {:.0} ms, still at {:?}", since.elapsed().as_secs_f32() * 1000., guide.at());
    assert_eq!(guide.at().unwrap(), ("1/3".to_owned(), "กด Alpha test".to_owned()));
    assert!(harness.status().running);
    // Words that only steer the guide don't cost a request.
    hub.send(SteerEvent::voice_final("โอเคครับ", 1).in_session(91).in_utterance(3));
    tokio::time::sleep(ms(300)).await;
    app.tell("show Beta test");
    click(130, 58 + 30);
    at("2/3").await;
    tokio::time::sleep(ms(300)).await;
    app.tell("show Gamma test");
    hub.send(SteerEvent::voice_final("ข้ามเลย", 1).in_session(91).in_utterance(4));
    at("3/3").await;
    tokio::time::sleep(ms(500)).await;
    click(130, 148 + 30);
    let out = tokio::time::timeout(Duration::from_secs(5), running).await.unwrap().unwrap();
    WINDOW.store(0, std::sync::atomic::Ordering::Relaxed);
    let _ = std::fs::remove_dir_all(memory);
    assert!(out.success);
    assert_eq!(out.summary, "เท่านี้ก็เสร็จแล้ว");
    let asked = asked.lock();
    assert_eq!(asked.len(), 2, "one request for the guide and one for the question");
    assert!(asked[0].1.contains("[SHOW HOW]") && !asked[0].1.contains("[GUIDE ON SCREEN]"));
    assert!(asked[1].1.contains("[GUIDE ON SCREEN]") && asked[1].1.contains("[THE USER SAYS DURING THE GUIDE]") && asked[1].1.contains("ปุ่มนี้ทำอะไร"));
    assert!(!guide.is_on());
    tokio::time::sleep(ms(900)).await;
}
