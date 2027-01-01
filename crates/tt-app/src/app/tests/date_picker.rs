//! The calendar of the in-place date fields, in a window that keeps its
//! widgets' state (focus) from one event to the next.

use iced::advanced::widget::operation::{self, Operation, focusable};
use iced::widget::Id;
use iced::{Event, Point, Rectangle, Size, mouse, touch};
use iced_test::runtime::user_interface::{Cache, UserInterface};
use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use tt_core::model::TimeEntry;
use tt_core::provider::Capabilities;

use super::screens::{Phone, phone_with};
use super::*;
use crate::ui::calendar::{self, day_id};
use crate::ui::inline_edit::{END_DATE_ID, START_DATE_ID, START_TIME_ID, Target};
use crate::ui::{inline_edit, running_entry, start_form, style};

/// A window of `app`.
struct Screen {
    id: window::Id,
    size: Size,
    renderer: iced::Renderer,
    cache: Cache,
}

impl Screen {
    fn new(id: window::Id, size: Size) -> Self {
        Self {
            id,
            size,
            renderer: ui::testing::headless_renderer(),
            cache: Cache::default(),
        }
    }

    fn with<T>(
        &mut self,
        app: &App,
        f: impl FnOnce(
            &mut UserInterface<'_, Message, iced::Theme, iced::Renderer>,
            &mut iced::Renderer,
        ) -> T,
    ) -> T {
        let cache = std::mem::take(&mut self.cache);
        let mut ui = UserInterface::build(app.view(self.id), self.size, cache, &mut self.renderer);
        let result = f(&mut ui, &mut self.renderer);
        self.cache = ui.into_cache();
        result
    }

    /// Sends one event like the shell: its messages, then the focus or
    /// the scroll they ask for.
    fn send(&mut self, app: &mut App, event: Event, at: Option<Point>) -> Vec<Message> {
        let cursor = at.map_or(mouse::Cursor::Unavailable, mouse::Cursor::Available);
        let messages = self.with(app, |ui, renderer| {
            ui::testing::send_events(ui, renderer, &[event], cursor)
        });
        for message in messages.clone() {
            for effect in app.update(message) {
                let mut next: Option<Box<dyn Operation>> = match effect {
                    Effect::Focus(id) => Some(Box::new(ui::focus_at_end(id))),
                    Effect::Reveal(id) => Some(Box::new(ui::reveal(id))),
                    _ => None,
                };
                while let Some(mut operation) = next.take() {
                    self.with(app, |ui, renderer| ui.operate(renderer, &mut *operation));
                    if let operation::Outcome::Chain(chained) = operation.finish() {
                        next = Some(chained);
                    }
                }
            }
        }
        messages
    }

    fn press(&mut self, app: &mut App, at: Point) {
        for event in iced_test::simulator::click() {
            self.send(app, event, Some(at));
        }
    }

    fn tap(&mut self, app: &mut App, position: Point) {
        let id = touch::Finger(0);
        for event in [
            touch::Event::FingerPressed {
                id,
                position,
                time: None,
            },
            touch::Event::FingerLifted {
                id,
                position,
                time: None,
            },
        ] {
            self.send(app, Event::Touch(event), Some(position));
        }
    }

    fn key(&mut self, app: &mut App, key: Named) {
        for event in iced_test::simulator::tap_key(Key::Named(key), None) {
            self.send(app, event, None);
        }
    }

    fn typed(&mut self, app: &mut App, text: &str) {
        for event in iced_test::simulator::typewrite(text) {
            self.send(app, event, None);
        }
    }

    /// Of the part in sight.
    fn bounds(&mut self, app: &App, id: impl Into<Id>) -> Option<Rectangle> {
        use iced_test::selector::Selector as _;
        let mut find = id.into().find();
        self.with(app, |ui, renderer| {
            ui.operate(renderer, &mut operation::black_box(&mut find));
        });
        match find.finish() {
            operation::Outcome::Some(found) => found?.visible_bounds(),
            _ => None,
        }
    }

    fn center(&mut self, app: &App, id: impl Into<Id>) -> Point {
        let id = id.into();
        self.bounds(app, id.clone())
            .unwrap_or_else(|| panic!("no {id:?}"))
            .center()
    }

    fn click(&mut self, app: &mut App, id: impl Into<Id>) {
        let at = self.center(app, id);
        self.press(app, at);
    }

    fn touch(&mut self, app: &mut App, id: impl Into<Id>) {
        let at = self.center(app, id);
        self.tap(app, at);
    }

    fn is_open(&mut self, app: &App) -> bool {
        self.bounds(app, Id::new(calendar::NEXT_ID)).is_some()
    }

    fn is_focused(&mut self, app: &App, id: &'static str) -> bool {
        self.with(app, |ui, renderer| {
            let mut focused = focusable::is_focused(Id::new(id));
            ui.operate(renderer, &mut operation::black_box(&mut focused));
            matches!(focused.finish(), operation::Outcome::Some(true))
        })
    }
}

/// 9:30 local time on `day`.
fn at(day: Date) -> jiff::Timestamp {
    let time = jiff::civil::time(9, 30, 0, 0);
    let local = day.to_datetime(time).to_zoned_datetime(TimeZone::system());
    local.unwrap().timestamp()
}

fn day_of(t: jiff::Timestamp) -> Date {
    tt_core::history::local_date(t, &TimeZone::system())
}

/// A neighbouring day of the same month.
fn near(day: Date) -> Date {
    if day.day() > 1 {
        day.yesterday().unwrap()
    } else {
        day.tomorrow().unwrap()
    }
}

/// The text of the start's date field.
fn start_text(app: &App) -> String {
    app.inline.as_ref().expect("an open editor").start_date()
}

struct Editor {
    app: App,
    screen: Screen,
    entry: TimeEntry,
    rx: tokio::sync::mpsc::UnboundedReceiver<Command>,
    _dir: tempfile::TempDir,
}

/// The app on a desktop with the start of an entry of two days ago open.
fn editor() -> Editor {
    let (mut app, dir) = app();
    let rx = with_core(&mut app);
    let two = jiff::Span::new().days(2);
    let day = day_of(app.now).checked_sub(two).unwrap();
    let (id, entry) = with_finished_entry_at(&mut app, Capabilities::default(), at(day));
    app.update(Message::Inline(inline_edit::Msg::Open(
        entry.id,
        Target::Start,
    )));
    Editor {
        screen: Screen::new(id, Size::new(520.0, 560.0)),
        app,
        entry,
        rx,
        _dir: dir,
    }
}

#[test]
fn a_click_on_the_date_opens_it_and_a_pick_is_saved_by_enter() {
    let mut e = editor();
    let (app, screen) = (&mut e.app, &mut e.screen);
    assert!(!screen.is_open(app));
    screen.click(app, Id::new(START_TIME_ID));
    assert!(!screen.is_open(app), "only from a date");
    screen.click(app, Id::new(START_DATE_ID));
    assert!(screen.is_open(app));
    let day = day_of(e.entry.start);
    let pick = day.yesterday().unwrap();
    if pick.month() != day.month() {
        screen.click(app, Id::new(calendar::PREVIOUS_ID));
    }
    screen.click(app, day_id(pick));
    assert!(!screen.is_open(app), "closed by the pick");
    assert_eq!(start_text(app), pick.to_string());
    assert!(screen.is_focused(app, START_DATE_ID), "Enter still saves");
    // The pick only asked for a preview.
    let asked = answer_preview(app, &mut e.rx, vec![], None);
    assert_eq!(asked.start, at(pick), "the same time on the picked day");
    assert!(app.inline.is_some());
    screen.key(app, Named::Enter);
    let Command::Change(Change::Edit { entry, .. }) = next_command(&mut e.rx) else {
        panic!("not saved")
    };
    assert_eq!((entry.start, entry.end), (asked.start, e.entry.end));
    assert!(app.inline.is_none());
}

#[test]
fn escape_closes_the_calendar_then_the_editor() {
    let mut e = editor();
    let (app, screen) = (&mut e.app, &mut e.screen);
    screen.click(app, Id::new(START_DATE_ID));
    screen.key(app, Named::Escape);
    assert!(!screen.is_open(app) && app.inline.is_some());
    assert!(screen.is_focused(app, START_DATE_ID));
    screen.key(app, Named::Escape);
    assert!(app.inline.is_none());
    for c in commands(&mut e.rx) {
        assert!(matches!(c, Command::PreviewEdit { .. }), "{c:?}");
    }
}

#[test]
fn clicks_in_the_calendar_keep_the_editor_and_elsewhere_close_it() {
    let mut e = editor();
    let (app, screen) = (&mut e.app, &mut e.screen);
    screen.click(app, Id::new(START_DATE_ID));
    let text = start_text(app);
    for id in [
        calendar::NEXT_ID,
        calendar::PREVIOUS_ID,
        calendar::PREVIOUS_ID,
    ] {
        screen.click(app, Id::new(id));
        assert!(screen.is_open(app), "{id}");
    }
    // The frame and the month's name.
    let button = screen.bounds(app, Id::new(calendar::PREVIOUS_ID)).unwrap();
    for at in [
        Point::new(button.x - 2.0, button.y - 2.0),
        Point::new(button.x + button.width + 20.0, button.center_y()),
    ] {
        screen.press(app, at);
        assert!(screen.is_open(app), "{at:?}");
    }
    assert_eq!(start_text(app), text, "browsing changes nothing");
    assert!(screen.is_focused(app, START_DATE_ID));
    // Elsewhere in the entry: only the calendar closes.
    screen.click(app, Id::new(START_TIME_ID));
    assert!(!screen.is_open(app) && app.inline.is_some());
    screen.click(app, Id::new(START_DATE_ID));
    assert!(screen.is_open(app));
    screen.press(app, Point::new(260.0, 500.0));
    assert!(app.inline.is_none(), "elsewhere: rolled back");
}

#[test]
fn one_calendar_at_a_time() {
    let mut e = editor();
    let (app, screen) = (&mut e.app, &mut e.screen);
    screen.click(app, Id::new(START_DATE_ID));
    screen.key(app, Named::Escape);
    screen.click(app, Id::new(END_DATE_ID));
    let end = near(day_of(e.entry.start));
    let start = start_text(app);
    screen.click(app, day_id(end));
    assert_eq!(start_text(app), start, "the end's calendar sets the end");
    assert!(app.inline.is_some() && !screen.is_open(app));
}

#[test]
fn typing_goes_on_with_the_calendar_open() {
    let mut e = editor();
    let (app, screen) = (&mut e.app, &mut e.screen);
    screen.click(app, Id::new(START_DATE_ID));
    screen.with(app, |ui, renderer| {
        ui.operate(
            renderer,
            &mut operation::text_input::select_all::<()>(Id::new(START_DATE_ID)),
        );
    });
    screen.typed(app, "2024-02-29");
    assert_eq!(start_text(app), "2024-02-29");
    assert!(screen.is_open(app));
    assert!(screen.bounds(app, day_id(date(2024, 2, 1))).is_some());
    // Left and Right move the text cursor while no day is marked.
    screen.key(app, Named::ArrowLeft);
    screen.key(app, Named::Backspace);
    assert_eq!(start_text(app), "2024-02-9");
}

#[test]
fn the_keyboard_picks_a_day() {
    let mut e = editor();
    let (app, screen) = (&mut e.app, &mut e.screen);
    let day = day_of(e.entry.start);
    screen.click(app, Id::new(START_TIME_ID));
    screen.key(app, Named::ArrowDown);
    assert!(!screen.is_open(app), "the time has the focus");
    screen.click(app, Id::new(START_DATE_ID));
    screen.key(app, Named::Escape);
    screen.key(app, Named::ArrowDown);
    assert!(screen.is_open(app), "opened by Down");
    screen.key(app, Named::ArrowRight);
    screen.key(app, Named::ArrowUp);
    screen.key(app, Named::Enter);
    assert!(!screen.is_open(app));
    let week = jiff::Span::new().days(6);
    let picked = day.checked_sub(week).unwrap();
    assert_eq!(start_text(app), picked.to_string());
    assert!(app.inline.is_some(), "Enter picked, it did not save");
    // Without a marked day Enter saves; a future start does not.
    screen.click(app, Id::new(START_DATE_ID));
    screen.key(app, Named::PageDown);
    screen.key(app, Named::ArrowDown);
    screen.key(app, Named::PageDown);
    screen.key(app, Named::Enter);
    let future = start_text(app).parse::<Date>().unwrap();
    assert!(future > day_of(app.now));
    screen.key(app, Named::Enter);
    assert!(app.inline.is_some());
    assert!(find(app, screen.id, "The time cannot be in the future."));
}

/// A desktop's touch screen: a tap opens it, a finger that scrolled not.
#[test]
fn only_a_tap_of_a_finger_opens_it_on_a_desktop() {
    let mut e = editor();
    let (app, screen) = (&mut e.app, &mut e.screen);
    let date = screen.center(app, Id::new(START_DATE_ID));
    let id = touch::Finger(0);
    let drag = |from| {
        [
            (
                touch::Event::FingerPressed {
                    id,
                    position: from,
                    time: None,
                },
                from,
            ),
            (
                touch::Event::FingerMoved {
                    id,
                    position: date,
                    time: None,
                },
                date,
            ),
            (
                touch::Event::FingerLifted {
                    id,
                    position: date,
                    time: None,
                },
                date,
            ),
        ]
    };
    for (event, at) in drag(date + iced::Vector::new(0.0, 60.0)) {
        screen.send(app, Event::Touch(event), Some(at));
    }
    assert!(!screen.is_open(app));
    // Pressed there and lifted elsewhere: forgotten.
    let away = date + iced::Vector::new(0.0, 60.0);
    let (press, lift) = (
        touch::Event::FingerPressed {
            id,
            position: date,
            time: None,
        },
        |position| touch::Event::FingerLifted {
            id,
            position,
            time: None,
        },
    );
    screen.send(app, Event::Touch(press), Some(date));
    screen.send(app, Event::Touch(lift(away)), Some(away));
    screen.send(app, Event::Touch(lift(date)), Some(date));
    assert!(!screen.is_open(app));
    screen.tap(app, date);
    assert!(screen.is_open(app));
}

#[test]
fn it_closes_when_its_row_is_scrolled_away() {
    let mut e = editor();
    let (app, screen) = (&mut e.app, &mut e.screen);
    let mut history = vec![e.entry.clone()];
    for n in 1..40 {
        let start = e.entry.start - jiff::SignedDuration::from_hours(n);
        let mut older = TimeEntry::started(start);
        older.end = Some(start + jiff::SignedDuration::from_mins(30));
        history.push(older);
    }
    core_state(
        app,
        AppState {
            history: history.into(),
            ..state(vec![])
        },
    );
    screen.click(app, Id::new(START_DATE_ID));
    assert!(screen.is_open(app));
    // The list moves with the next frame.
    let scroll = |screen: &mut Screen, app: &mut App, y| {
        let delta = mouse::ScrollDelta::Pixels { x: 0.0, y };
        let now = std::time::Instant::now();
        for event in [
            Event::Mouse(mouse::Event::WheelScrolled { delta }),
            Event::Window(window::Event::RedrawRequested(now)),
        ] {
            screen.send(app, event, Some(Point::new(400.0, 400.0)));
        }
    };
    scroll(screen, app, -400.0);
    assert!(!screen.is_open(app), "out of sight");
    scroll(screen, app, 400.0);
    assert!(!screen.is_open(app) && app.inline.is_some(), "closed");
    screen.key(app, Named::Escape);
    assert!(app.inline.is_none(), "Escape is the editor's again");
}

/// The top of the screen comes back when the keyboard hides, and moves the
/// rows below it down.
#[test]
fn it_stays_open_when_the_keyboard_hides() {
    let (mut p, screen) = phone(Os::Ios, Size::new(375.0, 599.0));
    let app = &mut p.app;
    let day = day_of(app.now).yesterday().unwrap();
    let mut history = Vec::new();
    for n in 0..12 {
        let mut entry = TimeEntry::started(at(day) - jiff::SignedDuration::from_hours(n));
        entry.end = Some(entry.start + jiff::SignedDuration::from_mins(30));
        history.push(entry);
    }
    let open = inline_edit::Msg::Open(history[3].id, Target::Start);
    let running = TimeEntry::started(app.now);
    core_state(
        app,
        AppState {
            history: history.into(),
            running: Some(running),
            ..state(vec![])
        },
    );
    let now = std::time::Instant::now();
    let mut frames = (0..).map(|s| now + std::time::Duration::from_secs(s));
    let mut settle = |screen: &mut Screen, app: &mut App| {
        for frame in frames.by_ref().take(5) {
            let redraw = Event::Window(window::Event::RedrawRequested(frame));
            screen.send(app, redraw, None);
        }
    };
    // The date right over the keyboard, then half behind it.
    for in_sight in [1.0, 0.5] {
        app.update(Message::Inline(open.clone()));
        let mut screen = Screen::new(screen.id, Size::new(375.0, 599.0));
        let date = screen.bounds(app, Id::new(START_DATE_ID)).unwrap();
        let below = style::STYLE.padding;
        screen.size.height = date.y + date.height * in_sight + below;
        screen.touch(app, Id::new(START_DATE_ID));
        settle(&mut screen, app);
        assert!(screen.is_open(app));
        screen.size.height = 600.0;
        settle(&mut screen, app);
        assert!(screen.is_open(app));
        let field = screen.bounds(app, Id::new(START_DATE_ID));
        assert_eq!(field.map(|b| b.height), Some(date.height), "in sight");
    }
}

/// A key held down goes on in the editor once the calendar is closed.
#[test]
fn held_keys_do_not_reach_the_editor() {
    let mut e = editor();
    let (app, screen) = (&mut e.app, &mut e.screen);
    let held = |key| {
        let mut event = iced_test::simulator::press_key(Key::Named(key), None);
        if let Event::Keyboard(iced::keyboard::Event::KeyPressed { repeat, .. }) = &mut event {
            *repeat = true;
        }
        event
    };
    screen.click(app, Id::new(START_DATE_ID));
    screen.key(app, Named::ArrowDown);
    screen.key(app, Named::Enter);
    assert!(!screen.is_open(app));
    assert!(screen.send(app, held(Named::Enter), None).is_empty());
    screen.click(app, Id::new(START_DATE_ID));
    screen.key(app, Named::Escape);
    assert!(screen.send(app, held(Named::Escape), None).is_empty());
    assert!(screen.is_focused(app, START_DATE_ID));
    assert!(app.inline.is_some());
}

#[test]
fn the_running_entry_and_the_start_view_have_it_but_not_stop_at() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    let id = open(&mut app);
    let screen_size = Size::new(400.0, 420.0);
    let mut screen = Screen::new(id, screen_size);
    app.update(Message::ShowStart(true));
    app.update(Message::StartForm(start_form::Msg::Open(
        start_form::Field::Time,
    )));
    screen.click(&mut app, Id::new(START_DATE_ID));
    assert!(screen.is_open(&app));
    let day = near(day_of(app.now)).min(day_of(app.now));
    screen.key(&mut app, Named::Escape);
    assert!(!screen.is_open(&app) && app.start_open);
    screen.click(&mut app, Id::new(START_DATE_ID));
    screen.click(&mut app, day_id(day));
    assert!(!screen.is_open(&app));
    screen.key(&mut app, Named::Enter);
    let custom = app.start_form.custom.clone().unwrap();
    assert_eq!(custom.date, day.to_string());

    let start = app.now - jiff::SignedDuration::from_mins(90);
    core_state(&mut app, running_since(start, "Website"));
    app.update(Message::ShowStart(false));
    let entry = app.core_state().running.clone().unwrap();
    app.update(Message::Inline(inline_edit::Msg::Open(
        entry.id,
        Target::Start,
    )));
    screen.click(&mut app, Id::new(START_DATE_ID));
    assert!(screen.is_open(&app));
    // All of it is inside the smallest window.
    let days = 6 * 7;
    let shown = (0..70)
        .filter_map(|n| {
            let first = day_of(start).first_of_month();
            let day = first.checked_add(jiff::Span::new().days(n - 7)).unwrap();
            screen.bounds(&app, day_id(day))
        })
        .filter(|b| b.is_within(&Rectangle::with_size(screen_size)))
        .count();
    assert_eq!(shown, days);
    app.update(Message::Inline(app.inline.as_ref().unwrap().cancel(|m| m)));
    app.update(Message::Running(running_entry::Msg::StopAt(true)));
    assert!(!screen.is_open(&app));
}

/// A phone with the start of a history entry open.
fn phone(os: Os, size: Size) -> (Phone, Screen) {
    let mut p = phone_with(os, true);
    let day = day_of(p.app.now).yesterday().unwrap();
    let mut done = TimeEntry::started(at(day));
    done.end = Some(done.start + jiff::SignedDuration::from_mins(30));
    let open = inline_edit::Msg::Open(done.id, Target::Start);
    let history = vec![done].into();
    core_state(
        &mut p.app,
        AppState {
            history,
            ..state(vec![])
        },
    );
    p.app.update(Message::Inline(open));
    let screen = Screen::new(p.id, size);
    (p, screen)
}

#[test]
fn by_touch_the_calendar_and_the_keyboard_take_turns() {
    let (mut p, mut screen) = phone(Os::Ios, Size::new(320.0, 568.0));
    let app = &mut p.app;
    screen.touch(app, Id::new(START_TIME_ID));
    assert!(screen.is_focused(app, START_TIME_ID));
    screen.touch(app, Id::new(START_DATE_ID));
    assert!(screen.is_open(app));
    for id in [START_DATE_ID, START_TIME_ID] {
        assert!(!screen.is_focused(app, id), "{id}: no keyboard");
    }
    // An empty spot, a month and a day of the calendar.
    let button = screen.bounds(app, Id::new(calendar::NEXT_ID)).unwrap();
    screen.tap(app, Point::new(button.x - 10.0, button.center_y()));
    screen.touch(app, Id::new(calendar::NEXT_ID));
    screen.touch(app, Id::new(calendar::PREVIOUS_ID));
    assert!(screen.is_open(app));
    let day = near(day_of(app.now).yesterday().unwrap());
    screen.touch(app, day_id(day));
    assert_eq!(start_text(app), day.to_string());
    assert!(!screen.is_open(app));
    // Again, then to type.
    screen.touch(app, Id::new(START_DATE_ID));
    assert!(screen.is_open(app));
    screen.touch(app, Id::new(START_DATE_ID));
    assert!(!screen.is_open(app));
    assert!(screen.is_focused(app, START_DATE_ID));
    screen.typed(app, "1");
    assert_eq!(start_text(app), format!("{day}1"), "typed at the end");
    screen.touch(app, Id::new(START_DATE_ID));
    assert!(!screen.is_open(app), "a tap moves the text cursor");
    // With a hardware keyboard.
    screen.key(app, Named::ArrowDown);
    assert!(screen.is_open(app) && screen.is_focused(app, START_DATE_ID));
    screen.key(app, Named::Escape);
    screen.touch(app, Id::new(START_DATE_ID));
    screen.touch(app, Id::new(START_DATE_ID));
    // Also after a refused Enter: the keyboard is still up.
    screen.key(app, Named::Enter);
    screen.touch(app, Id::new(START_DATE_ID));
    assert!(!screen.is_open(app));
    assert!(app.inline.is_some());
}

#[test]
fn back_closes_the_calendar_first() {
    let (mut p, mut screen) = phone(Os::Android, Size::new(360.0, 640.0));
    screen.touch(&mut p.app, Id::new(START_DATE_ID));
    assert!(screen.is_open(&p.app));
    screen.key(&mut p.app, Named::BrowserBack);
    assert!(!screen.is_open(&p.app) && p.app.inline.is_some());
    screen.key(&mut p.app, Named::BrowserBack);
    assert!(p.app.inline.is_none());

    p.app.update(Message::ShowStart(true));
    let open = start_form::Msg::Open(start_form::Field::Time);
    p.app.update(Message::StartForm(open));
    screen.touch(&mut p.app, Id::new(START_DATE_ID));
    assert!(screen.is_open(&p.app));
    screen.key(&mut p.app, Named::BrowserBack);
    assert!(!screen.is_open(&p.app));
    assert!(screen.bounds(&p.app, Id::new(START_DATE_ID)).is_some());
    screen.key(&mut p.app, Named::BrowserBack);
    assert!(p.app.start_open);
    assert!(screen.bounds(&p.app, Id::new(START_DATE_ID)).is_none());
}

#[test]
fn it_fits_phones_with_days_for_a_finger() {
    for os in [Os::Ios, Os::Android] {
        for size in [Size::new(320.0, 568.0), Size::new(667.0, 330.0)] {
            let (mut p, mut screen) = phone(os, size);
            let app = &mut p.app;
            // Six weeks, the most a month has.
            let text = ui::time_input::Msg::Date("2026-11-15".into());
            app.update(Message::Inline(inline_edit::Msg::Start(text)));
            screen.touch(app, Id::new(START_DATE_ID));
            let screen_bounds = Rectangle::with_size(size);
            for n in 1..=30 {
                let day = date(2026, 11, n);
                let b = screen.bounds(app, day_id(day)).expect("a day");
                assert!(b.width >= 44.0 && b.height > 35.9, "{os:?}: {b:?}");
                assert!(b.is_within(&screen_bounds), "{os:?} {size:?} {day}: {b:?}");
            }
            for id in [calendar::PREVIOUS_ID, calendar::NEXT_ID] {
                let b = screen.bounds(app, Id::new(id)).unwrap();
                assert!(b.width >= 44.0 && b.height > 35.9, "{os:?}: {b:?}");
                assert!(b.is_within(&screen_bounds));
            }
        }
    }
}

/// The narrow and the wide arrangement have different widgets.
#[test]
fn turning_the_phone_keeps_the_focus() {
    let (portrait, landscape) = (Size::new(390.0, 800.0), Size::new(800.0, 390.0));
    let (mut p, mut screen) = phone(Os::Ios, portrait);
    let app = &mut p.app;
    let mut entry = TimeEntry::started(at(day_of(app.now).yesterday().unwrap()));
    entry.end = Some(entry.start + jiff::SignedDuration::from_mins(30));
    entry.description = "a".into();
    core_state(
        app,
        AppState {
            history: vec![entry.clone()].into(),
            ..state(vec![])
        },
    );
    app.update(Message::Inline(inline_edit::Msg::Open(
        entry.id,
        Target::Description,
    )));
    let id = inline_edit::DESCRIPTION_ID;
    screen.touch(app, Id::new(id));
    for (size, text) in [(landscape, "b"), (portrait, "c"), (landscape, "d")] {
        assert!(screen.is_focused(app, id));
        screen.size = size;
        assert!(screen.is_focused(app, id), "{size:?}");
        screen.typed(app, text);
    }
    screen.key(app, Named::Enter);
    assert!(app.inline.is_none());
    let sent = commands(&mut p.rx);
    assert!(format!("{sent:?}").contains("abcd"), "{sent:?}");
    // Without a focus none appears.
    screen.size = portrait;
    assert!(!screen.is_focused(&p.app, id));
}
