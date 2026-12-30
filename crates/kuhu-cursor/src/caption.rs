//! Answers written on the screen, in a rounded shape on the emptiest part of it.
mod card;

use crate::annotate::toward;
use crate::panel::{Panel, escape_down, main_scale, next_frame, pump_messages};
#[cfg(windows)]
use crate::panel::main_work_area;
#[cfg(unix)]
use crate::panel::monitor_at;
use crate::placement::{self, CELL, NOTCH, ScreenMap};
use crate::screenshot::capture_without;
use crate::words::{JOINT, mark_thai_words};
use card::{Card, MARGIN, MAX_LINES, even_column, lines, size};
use std::sync::{OnceLock, mpsc};
use std::time::{Duration, Instant};

const TITLE: &str = "KuHu Answer";
/// Column widths to try. Narrow ones fit beside a page.
const WIDTHS: [f32; 3] = [400., 320., 250.];
/// Lines set aside while the length of an answer is still unknown, if there is space for them.
const ROOMS: [usize; 2] = [9, 4];
/// Milliseconds to come or go.
const FADE: f32 = 150.;
/// Opacity with the pointer over it, so that what is below can be seen and clicked.
const UNDER_POINTER: f32 = 0.12;
/// How often the place is checked while text is showing.
const RECHECK: Duration = Duration::from_millis(500);

enum Message {
    /// An answer so far. More may follow.
    Part(String),
    /// A whole answer, and how long it stays once written out.
    Whole(String, Duration),
    Clear,
    /// Where the answer with this number may go.
    Place(u64, Option<(Spot, usize)>),
}

/// Long enough to read, including the time to notice it.
pub fn reading_time(text: &str) -> Duration {
    Duration::from_millis((5000 + 380 * kuhu_core::thai::word_count(text) as u64).clamp(8000, 45_000))
}

/// Writes click-through text on the emptiest part of the main display, moving if that fills up.
/// Finishes an answer started with `stream_caption`. Esc hides it.
pub fn show_caption(text: &str, duration: Duration) {
    send(Message::Whole(text.to_owned(), duration));
}

/// Shows an answer that is still arriving. Pass all of the text so far each time.
pub fn stream_caption(text: &str) {
    send(Message::Part(text.to_owned()));
}

pub fn clear_caption() {
    send(Message::Clear);
}

fn send(message: Message) {
    static CAPTION: OnceLock<mpsc::Sender<Message>> = OnceLock::new();
    let tx = CAPTION.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        let news = tx.clone();
        let spawned = std::thread::Builder::new().name("kuhu-caption".into()).spawn(move || run(rx, news));
        if let Err(e) = spawned {
            tracing::warn!("Answer text could not start: {e}");
        }
        tx
    });
    let _ = tx.send(message);
}

/// The top left corner of an answer in points, and the widest a line may be.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Spot {
    x: i32,
    y: i32,
    width: f32,
    /// A light shape, for a dark part of the screen.
    light: bool,
}

/// Looking at the screen takes a few frames, so another thread does it.
struct Job {
    id: u64,
    text: String,
    arriving: bool,
    current: Option<(Spot, usize)>,
}

struct Answer {
    id: u64,
    text: String,
    /// How long it stays once written out. `None` while more text may arrive.
    stay: Option<Duration>,
    /// `None` until it has a place.
    shown: Option<Shown>,
    asked: bool,
    leaving: bool,
}

struct Shown {
    card: Card,
    spot: Spot,
    /// Lines there is room for.
    room: usize,
    /// Where it goes as soon as it has faded.
    next: Option<(Spot, usize)>,
    /// A better place seen by the last check. Moving waits for a second one, so a passing change is ignored.
    unsettled: bool,
    checked: Instant,
    end: Option<Instant>,
    veil: f32,
    clear: f32,
    /// Opacity on the screen now.
    alpha: f32,
}

impl Answer {
    fn new(id: u64, text: String, stay: Option<Duration>) -> Self {
        Self { id, text, stay, shown: None, asked: false, leaving: false }
    }

    fn update(&mut self, text: String, stay: Option<Duration>) {
        (self.text, self.stay) = (text, stay);
        if let Some(shown) = &mut self.shown {
            shown.end = None;
            shown.card.write(&self.text, stay.is_some());
            shown.fit();
        }
    }

    /// A look at the screen, when it is time for one.
    fn job(&mut self) -> Option<Job> {
        if self.asked || self.leaving {
            return None;
        }
        let current = match &mut self.shown {
            None => None,
            Some(s) => {
                // It gives way to a mark right away, and to anything else after two looks.
                let covers = placement::marks().iter().any(|m| meets(*m, s.area()));
                s.unsettled |= covers;
                let due = covers || s.checked.elapsed() >= RECHECK && (s.unsettled || s.card.is_written());
                if cfg!(target_os = "linux") || s.next.is_some() || !due || covers && s.checked.elapsed() < RECHECK / 5 {
                    return None;
                }
                // Once the answer is complete, only the lines it uses matter.
                Some((s.spot, if self.stay.is_some() { s.card.lines() } else { s.room }))
            }
        };
        self.asked = true;
        Some(Job { id: self.id, text: self.text.clone(), arriving: self.stay.is_none(), current })
    }

    fn placed(&mut self, place: Option<(Spot, usize)>) {
        self.asked = false;
        match (&mut self.shown, place) {
            (None, None) => self.leaving = true,
            (None, Some((spot, room))) => {
                let card = Card::new(&self.text, spot.width, spot.light, main_scale(), self.stay.is_some());
                let mut shown = Shown {
                    card, spot, room, next: None, unsettled: false, checked: Instant::now(), end: None, veil: 1., clear: 1., alpha: 0.,
                };
                shown.fit();
                self.shown = Some(shown);
            }
            (Some(s), place) => {
                s.checked = Instant::now();
                let Some((spot, room)) = place else { return };
                let better = spot != s.spot;
                if better && s.unsettled { s.next = Some((spot, room)); } else if !better { s.room = s.room.max(room); }
                s.unsettled = better && s.next.is_none();
            }
        }
    }
}

impl Shown {
    /// Asks for a better place if there are more lines than expected, as they may cover something.
    fn fit(&mut self) {
        if self.card.lines() > self.room {
            self.room = (self.card.lines() + 2).min(MAX_LINES);
            (self.checked, self.unsettled) = (Instant::now() - RECHECK, true);
        }
        placement::set_answer(Some(self.area()));
    }

    /// Where the whole answer is on the screen.
    fn area(&self) -> (i32, i32, i32, i32) {
        let (scale, (w, h)) = (main_scale(), self.card.full_size());
        let (x, y) = (self.spot.x as f32, self.spot.y as f32);
        let px = |v: f32| (v * scale).round() as i32;
        (px(x), px(y), px(x + w), px(y + h))
    }

    /// Moves on. Returns whether there is more to come right away.
    fn step(&mut self, panel: &Panel, text: &str, stay: Option<Duration>, leaving: bool, ms: f32) -> bool {
        let mut changed = self.card.step(ms);
        if self.card.is_written() && self.end.is_none() {
            self.end = stay.map(|s| Instant::now() + s);
        }
        let away = if leaving || self.next.is_some() { 0. } else { 1. };
        self.veil = toward(self.veil, away, ms / FADE);
        if self.veil == 0. && let Some((spot, room)) = self.next.take() {
            (self.spot, self.room, changed) = (spot, room, true);
            self.card.settle(text, spot.width, spot.light);
            placement::set_answer(Some(self.area()));
        }
        let under = crate::input::cursor_pos().is_some_and(|(x, y)| meets((x, y, x + 1, y + 1), self.area()));
        let clear = if under { UNDER_POINTER } else { 1. };
        self.clear = toward(self.clear, clear, ms / 110.);
        let alpha = self.veil * self.clear;
        if (changed || alpha != self.alpha) && let Some(picture) = self.card.picture() {
            let margin = (MARGIN * main_scale()).round() / main_scale();
            panel.present_scaled(self.spot.x - margin as i32, self.spot.y - margin as i32, &picture, main_scale(), alpha);
            if self.alpha == 0. && alpha > 0. {
                panel.raise();
                panel.set_visible(true);
            }
            self.alpha = alpha;
        }
        changed || self.veil != away || self.clear != clear || self.next.is_some()
    }
}

fn meets(a: (i32, i32, i32, i32), b: (i32, i32, i32, i32)) -> bool {
    a.0 < b.2 && b.0 < a.2 && a.1 < b.3 && b.1 < a.3
}

fn screen() -> (i32, i32, i32, i32) {
    #[cfg(windows)]
    let area = main_work_area();
    #[cfg(unix)]
    let area = monitor_at(0, 0);
    area.unwrap_or((0, 0, 1280, 720))
}

/// The text without its last word, which may be cut in half while an answer arrives.
fn whole_words(text: &str) -> Option<String> {
    let marked = mark_thai_words(text);
    marked.rfind(|c: char| c.is_whitespace() || c == JOINT).map(|end| marked[..end].replace(JOINT, ""))
}

fn run(rx: mpsc::Receiver<Message>, news: mpsc::Sender<Message>) {
    let Ok(panel) = Panel::new("KuHuAnswerClass", TITLE) else { return };
    let (looker, jobs) = mpsc::channel::<Job>();
    let looking = std::thread::Builder::new().name("kuhu-caption-look".into()).spawn(move || {
        for job in jobs {
            if news.send(Message::Place(job.id, place(&job.text, job.arriving, job.current))).is_err() { return }
        }
    });
    if looking.is_err() {
        return;
    }
    let mut answer: Option<Answer> = None;
    // Esc was pressed while the answer was arriving, so the rest of it stays hidden.
    let mut dismissed = false;
    let (mut count, mut busy, mut last) = (0, false, Instant::now());
    loop {
        pump_messages();
        let wait = Duration::from_millis(if answer.is_some() { 25 } else { 150 });
        let first = if busy { rx.try_recv().ok() } else { rx.recv_timeout(wait).ok() };
        for message in first.into_iter().chain(rx.try_iter()) {
            let (text, stay) = match message {
                Message::Part(text) => (whole_words(&text), None),
                Message::Whole(text, stay) => (Some(text), Some(stay)),
                Message::Clear => {
                    if let Some(answer) = &mut answer { answer.leaving = true; }
                    dismissed = false;
                    continue;
                }
                Message::Place(id, place) => {
                    if let Some(answer) = answer.as_mut().filter(|a| a.id == id) { answer.placed(place); }
                    continue;
                }
            };
            let Some(text) = text else { continue };
            if dismissed {
                dismissed = stay.is_none();
                continue;
            }
            match &mut answer {
                Some(answer) if answer.stay.is_none() && !answer.leaving => answer.update(text, stay),
                _ => {
                    count += 1;
                    panel.set_visible(false);
                    answer = Some(Answer::new(count, text, stay));
                }
            }
        }
        let now = Instant::now();
        let ms = if busy { (now - last).as_secs_f32().min(0.05) * 1000. } else { 8. };
        last = now;
        busy = false;
        let Some(current) = &mut answer else { continue };
        if !current.leaving && !crate::input::is_synthetic_escape_active() && escape_down() {
            (current.leaving, dismissed) = (true, current.stay.is_none());
        }
        current.leaving |= current.shown.as_ref().is_some_and(|s| s.end.is_some_and(|end| now >= end));
        if let Some(job) = current.job() {
            let _ = looker.send(job);
        }
        let leaving = current.leaving;
        if let Some(shown) = &mut current.shown {
            busy = shown.step(&panel, &current.text, current.stay, leaving, ms);
        }
        if leaving && current.shown.as_ref().is_none_or(|s| s.veil == 0.) {
            panel.set_visible(false);
            placement::set_answer(None);
            (answer, busy) = (None, false);
        }
        #[cfg(test)]
        crate::panel::frames::note(now, busy);
        if busy {
            next_frame();
        }
    }
}

/// Where the text goes and how many lines there is room for: a blank area, or the least busy one.
/// Text already at `current` stays there unless it covers something and another place is clearly better.
fn place(text: &str, arriving: bool, current: Option<(Spot, usize)>) -> Option<(Spot, usize)> {
    let (left, top, right, bottom) = screen();
    let (cols, rows) = ((right - left) / CELL, (bottom - top) / CELL);
    let map = capture_without(Some(TITLE), (left, top, right - left, bottom - top), cols, rows)
        .ok()
        .and_then(|bgra| ScreenMap::new(&bgra, cols as usize, rows as usize));
    let Some(mut map) = map else {
        // The screen can't be read.
        return current.or_else(|| {
            let (rows, widest) = lines(text, WIDTHS[0]);
            let (w, h) = size(widest, rows.len());
            let (x, y) = (left + (right - left - w as i32) / 2, top + ((bottom - top - h as i32) / 3).max(NOTCH));
            (!rows.is_empty()).then_some((Spot { x, y, width: WIDTHS[0], light: false }, rows.len()))
        });
    };
    // Pictures of the screen leave out marks. A new answer isn't written under the pointer either.
    let pointer = crate::input::cursor_pos().filter(|_| current.is_none()).map(|(x, y)| (x - 30, y - 30, x + 30, y + 30));
    let cell = |v: i32, from: i32| ((v as f32 / main_scale()) as i32 - from).max(0) as usize / CELL as usize;
    for (l, t, r, b) in placement::marks().into_iter().chain(pointer) {
        map.block((cell(l, left), cell(t, top), cell(r, left) + 1, cell(b, top) + 1));
    }
    pick(&map, text, arriving, current.map(|(s, room)| (Spot { x: s.x - left, y: s.y - top, ..s }, room)))
        .map(|(s, room)| (Spot { x: s.x + left, y: s.y + top, ..s }, room))
}

fn pick(map: &ScreenMap, text: &str, arriving: bool, current: Option<(Spot, usize)>) -> Option<(Spot, usize)> {
    let cells = |width, room| {
        let (w, h) = size(width, room);
        ((w as i32 / CELL + 1) as usize, (h as i32 / CELL + 1) as usize)
    };
    // How wide it gets in a column.
    let wide = |column| if arriving { column } else { lines(text, column).1 };
    let now = current.and_then(|(s, room)| {
        let (w, h) = cells(wide(s.width), room);
        Some((s, room, map.at((s.x / CELL) as usize, (s.y / CELL) as usize, w, h)?))
    });
    let light = |area, (w, h)| {
        // Near the limit the colour stays as it was, so it doesn't flicker.
        let limit = match current { Some((s, _)) if s.light => 160, Some(_) => 120, None => 140 };
        map.brightness(area, w, h) <= limit
    };
    if let Some((s, room, area)) = now.filter(|n| n.2.is_blank()) {
        return Some((Spot { light: light(area, cells(wide(s.width), room)), ..s }, room));
    }
    // Wide and roomy first; a later shape is used only if it covers clearly less.
    let mut best: Option<(f32, usize, placement::Area)> = None;
    for spare in if arriving { &ROOMS[..] } else { &[0][..] } {
        for width in WIDTHS {
            let width = if arriving { width } else { even_column(text, width) };
            let (rows, widest) = lines(text, width);
            if rows.is_empty() { return None; }
            // An answer still arriving keeps some space for its next lines.
            let room = if rows.len() > *spare { rows.len() + if arriving { 2 } else { 0 } } else { *spare };
            let (w, h) = cells(if arriving { width } else { widest }, room);
            if let Some(area) = map.best(w, h) && best.as_ref().is_none_or(|b| area.beats(&b.2)) {
                best = Some((width, room, area));
            }
        }
    }
    match (best, now) {
        (Some((width, room, area)), now) if now.as_ref().is_none_or(|n| area.beats(&n.2)) => {
            let (x, y) = (area.x as i32 * CELL, area.y as i32 * CELL);
            Some((Spot { x, y, width, light: light(area, cells(wide(width), room)) }, room))
        }
        (_, Some((s, room, area))) => Some((Spot { light: light(area, cells(wide(s.width), room)), ..s }, room)),
        (_, None) => current,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "Air molecules scatter short blue wavelengths of sunlight far more than red.";

    /// How much an answer covers at a place.
    fn covered(map: &ScreenMap, spot: Spot, room: usize) -> bool {
        let (w, h) = size(spot.width, room);
        !map.at((spot.x / CELL) as usize, (spot.y / CELL) as usize, (w as i32 / CELL) as usize, (h as i32 / CELL) as usize).unwrap().is_blank()
    }

    #[test]
    fn a_narrower_column_is_used_when_only_a_margin_is_blank() {
        let (cols, rows) = (750, 490);
        // Text covers the page except for 340 points on the right.
        let mut bgra = vec![250u8; cols * rows * 4];
        for y in 0..rows {
            for x in (0..cols - 170).step_by(3) {
                if y % 9 < 5 { bgra[(y * cols + x) * 4..][..3].fill(30); }
            }
        }
        let map = ScreenMap::new(&bgra, cols, rows).unwrap();
        for arriving in [false, true] {
            let (spot, room) = pick(&map, TEXT, arriving, None).unwrap();
            assert!(!covered(&map, spot, room) && !spot.light && spot.width <= 250. && spot.x >= 1160, "{spot:?}");
            assert!(room >= lines(TEXT, spot.width).0.len());
            assert_eq!(pick(&map, TEXT, arriving, Some((spot, room))), Some((spot, room)), "it stays there");
            // From on top of the page it moves into the margin.
            let over = Spot { x: 300, y: 300, width: 400., light: false };
            let (spot, room) = pick(&map, TEXT, arriving, Some((over, 4))).unwrap();
            assert!(!covered(&map, spot, room));
        }
        assert!(pick(&map, "  ", false, None).is_none());
    }

    #[test]
    fn an_answer_gives_way_to_marks() {
        let (cols, rows) = (750, 490);
        let mut map = ScreenMap::new(&vec![20u8; cols * rows * 4], cols, rows).unwrap();
        let (spot, room) = pick(&map, TEXT, false, None).unwrap();
        assert!(spot.light, "a light shape on a dark screen");
        // A mark appears right there.
        let at = (spot.x as usize / 2 + 40, spot.y as usize / 2 + 10);
        map.block((at.0, at.1, at.0 + 60, at.1 + 20));
        assert!(covered(&map, spot, room));
        let (moved, room) = pick(&map, TEXT, false, Some((spot, room))).unwrap();
        assert!(moved != spot && !covered(&map, moved, room), "{moved:?}");
    }

    #[test]
    fn thai_answers_wrap_between_words_and_lose_nothing() {
        let text = "วิดีโอที่ยอดวิวเยอะที่สุดคือ The Little Dragon ซึ่งมียอดดูมากกว่าคลิปอื่นในช่องนี้หลายเท่าตัวเลยครับ";
        let (rows, widest) = lines(text, WIDTHS[2]);
        assert!(rows.len() > 2 && widest <= WIDTHS[2] && !rows.iter().any(|l| l.contains('…')), "{rows:?}");
        let plain = |s: &str| s.replace([' ', JOINT], "");
        assert_eq!(plain(&rows.concat()), plain(text));
        // An arriving answer doesn't have to wait for a space.
        assert_eq!(whole_words("Opened Yo").as_deref(), Some("Opened"));
        let part = whole_words("วิดีโอที่ยอดวิวเยอะ").unwrap();
        assert!(part.starts_with("วิดีโอ") && part.len() < "วิดีโอที่ยอดวิวเยอะ".len(), "{part}");
    }

    #[test]
    fn answers_wrap_within_the_width_and_long_ones_end_with_an_ellipsis() {
        assert_eq!(lines("The **total** is 42.\n\nIt adds `6` sevens.", 400.).0, ["The total is 42.", "It adds 6 sevens."]);
        let (long, widest) = lines(&"several words that need wrapping ".repeat(80), 400.);
        assert_eq!(long.len(), MAX_LINES);
        assert!(long.last().unwrap().ends_with('…') && widest <= 400.);
        assert!(lines("  ", 400.).0.is_empty());
        assert!(reading_time("42") >= Duration::from_secs(8));
    }
}
