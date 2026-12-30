//! Mobile: every screen fits a phone's width, with controls large enough
//! for a finger, and is usable without a hover, Enter or Escape.

use iced::advanced::widget::operation::{Operation, Text, TextInput};
use iced::{Point, Rectangle, Size};
use iced_test::Simulator;
use tt_core::model::{SyncState, SyncTarget, TimeEntry};
use tt_core::provider::Capabilities;
use tt_core::sync::catchup::{CatchUpPlan, Unmatched};
use tt_core::worker::CatchUpOffer;

use super::screens::{Phone, catalog_state, phone_with};
use super::*;
use crate::ui::{history, inline_edit, local_catalog as catalog, running_entry, start_form};

const LONG: &str = "Quarterly planning and documentation for the customer portal, second part";

/// The bounds of everything in a view that reports them.
#[derive(Default)]
struct Bounds {
    /// Buttons and containers.
    areas: Vec<Rectangle>,
    inputs: Vec<Rectangle>,
    texts: Vec<(String, Rectangle)>,
}

impl Operation for Bounds {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn container(
        &mut self,
        _: Option<&iced::widget::Id>,
        bounds: Rectangle,
        _viewport: &Rectangle,
    ) {
        self.areas.push(bounds);
    }

    fn text_input(
        &mut self,
        _: Option<&iced::widget::Id>,
        bounds: Rectangle,
        _: &mut dyn TextInput,
    ) {
        self.inputs.push(bounds);
    }

    fn text(&mut self, _: Option<&iced::widget::Id>, bounds: Rectangle, text: &mut dyn Text) {
        self.texts.push((text.text().to_string(), bounds));
    }
}

fn screen(p: &Phone, width: f32) -> Simulator<'_, Message> {
    // High enough that nothing is scrolled out of view.
    let size = Size::new(width, 2400.0);
    Simulator::with_size(iced::Settings::default(), size, p.app.view(p.id))
}

/// What a tap at `at` sends, apart from closing the open editor.
fn tap(ui: &mut Simulator<'_, Message>, at: Point) -> String {
    ui.tap(at);
    let mut messages: Vec<_> = ui.drain().map(|m| format!("{m:?}")).collect();
    if messages.iter().any(|m| !m.contains("Cancel(")) {
        messages.retain(|m| !m.contains("Cancel("));
    }
    messages.join(" ")
}

/// How far from `at`, to 4 px and at most 46, a tap in `direction` still
/// does the same.
fn reach(ui: &mut Simulator<'_, Message>, at: Point, direction: iced::Vector) -> f32 {
    // Not the first tap here, which may also have closed a menu.
    let same = tap(ui, at);
    let mut far = 0.0;
    while far < 46.0 && tap(ui, at + direction * (far + 4.0)) == same {
        far += 4.0;
    }
    far
}

/// Fails when something of `name`'s screen is cut off or too small.
fn check(name: &str, p: &Phone, width: f32) {
    let name = format!("{name} at {width}");
    let mut ui = screen(p, width);
    let mut bounds = Bounds::default();
    ui.operate(&mut bounds);
    let Bounds {
        areas,
        inputs,
        texts,
    } = bounds;
    let inside = |b: &Rectangle| b.x >= -0.5 && b.x + b.width <= width + 0.5;
    for (text, b) in &texts {
        assert!(inside(b), "{name}: {text:?} at {b:?}");
    }
    for b in areas.iter().chain(&inputs) {
        assert!(inside(b), "{name}: {b:?}");
    }
    let least = crate::ui::style::for_os(p.app.os);
    let wide = 44.0;
    for b in &inputs {
        assert!(
            b.height >= least.control - 0.5 && b.width >= wide,
            "{name}: input {b:?}"
        );
    }
    let mut centers = std::collections::HashSet::new();
    let mut seen = std::collections::HashSet::new();
    for b in areas {
        let at = b.center();
        if !centers.insert((at.x.to_bits(), at.y.to_bits())) {
            continue;
        }
        let message = tap(&mut ui, at);
        if message.is_empty() || !seen.insert(message.clone()) {
            continue;
        }
        let mut reach = |x, y| reach(&mut ui, at, iced::Vector::new(x, y));
        let (w, h) = (
            reach(-1.0, 0.0) + reach(1.0, 0.0),
            reach(0.0, -1.0) + reach(0.0, 1.0),
        );
        assert!(
            w >= wide - 8.0 && h >= least.line - 8.0,
            "{name}: {w}×{h} for {message}"
        );
    }
}

/// Checks the screen on both systems: a narrow phone and one turned.
fn check_all(name: &str, setup: impl Fn(&mut Phone)) {
    for os in [Os::Ios, Os::Android] {
        let mut p = phone_with(os, true);
        setup(&mut p);
        check(&format!("{name} {os:?}"), &p, 320.0);
        if os == Os::Android {
            check(&format!("{name} {os:?}"), &p, 844.0);
        }
    }
}

/// A snapshot with a running entry and a history of each kind of row.
fn busy(now: jiff::Timestamp, capabilities: Capabilities) -> AppState {
    let hours = jiff::SignedDuration::from_hours;
    let account = account_view(0, None);
    let entry = |ago: i64, description: &str| {
        let mut e = TimeEntry::started(now - hours(ago));
        e.end = Some(e.start + jiff::SignedDuration::from_mins(50));
        e.client = Some("Acme International Holding".into());
        e.project = Some("Website relaunch".into());
        e.activity = Some("Development".into());
        e.description = description.into();
        e
    };
    let link = |state| SyncTarget {
        state,
        ..SyncTarget::new(account.account.id, SyncMode::ClockInOut)
    };
    let mut synced = entry(24, LONG);
    synced.targets = vec![link(SyncState::Synced)];
    let mut failed = entry(27, "");
    failed.targets = vec![link(SyncState::Failed {
        error: "The project does not exist any more at the provider".into(),
    })];
    let mut running = entry(1, LONG);
    running.end = None;
    AppState {
        current: Some(account.account.id),
        running: Some(running),
        history: vec![entry(20, "short"), synced, failed].into(),
        capabilities,
        provider_name: "Fake".into(),
        catch_up_waiting: 12,
        connectivity: Connectivity::Offline {
            since: now,
            pending: 3,
        },
        ..state(vec![account])
    }
}

fn busy_phone(p: &mut Phone, capabilities: Capabilities) {
    p.app.settings.pomodoro.enabled = true;
    let state = busy(p.app.now, capabilities);
    core_state(&mut p.app, state);
}

fn open_editor(p: &mut Phone, target: inline_edit::Target) -> TimeEntry {
    busy_phone(p, Capabilities::default());
    let entry = p.app.core_state().history[1].clone();
    let open = inline_edit::Msg::Open(entry.id, target);
    p.app.update(Message::Inline(open));
    assert!(p.app.inline.is_some());
    entry
}

#[test]
fn main_screen_fits() {
    check_all("empty", |_| ());
    check_all("running", |p| busy_phone(p, Capabilities::default()));
    check_all("details", |p| {
        busy_phone(p, Capabilities::default());
        for i in [1, 2] {
            let id = p.app.core_state().history[i].id;
            p.app.update(Message::History(history::Msg::Select(id)));
        }
        p.app
            .update(Message::History(history::Msg::Explain(LONG.repeat(2))));
    });
    check_all("stop at", |p| {
        busy_phone(p, Capabilities::default());
        p.app
            .update(Message::Running(running_entry::Msg::StopAt(true)));
    });
}

#[test]
fn start_view_fits() {
    check_all("start", |p| {
        busy_phone(p, Capabilities::default());
        p.app.update(Message::ShowStart(true));
    });
    for (name, field) in [
        ("start project", start_form::Field::Project),
        ("start time", start_form::Field::Time),
    ] {
        check_all(name, |p| {
            p.app.update(Message::ShowStart(true));
            p.app
                .update(Message::StartForm(start_form::Msg::Open(field)));
        });
    }
}

#[test]
fn editors_fit() {
    for target in [
        inline_edit::Target::Names,
        inline_edit::Target::Description,
        inline_edit::Target::Start,
        inline_edit::Target::End,
    ] {
        check_all(&format!("editor {target:?}"), |p| {
            open_editor(p, target);
        });
    }
}

#[test]
fn dialogs_fit() {
    check_all("delete", |p| {
        busy_phone(p, Capabilities::default());
        let id = p.app.core_state().history[1].id;
        p.app.update(Message::History(history::Msg::Delete(id)));
    });
    for details in [false, true] {
        check_all(&format!("catch up {details}"), |p| {
            let mut s = busy(p.app.now, Capabilities::default());
            s.catch_up = Some(CatchUpOffer {
                provider: "Fake".into(),
                plan: CatchUpPlan {
                    account: AccountId::new(),
                    new: vec![tt_core::model::EntryId::new(); 3],
                    outdated: vec![],
                    pending_delete: vec![],
                    unmatched: vec![Unmatched {
                        entry: tt_core::model::EntryId::new(),
                        start: p.app.now,
                        names: vec![LONG.into()],
                    }],
                },
            });
            core_state(&mut p.app, s);
            p.app.catch_up_details = details;
        });
    }
}

#[test]
fn settings_fit() {
    let local = |p: &mut Phone| {
        core_state(&mut p.app, catalog_state());
        p.app.settings.pomodoro.enabled = true;
        p.app.update(Message::OpenSettings);
    };
    check_all("settings local", local);
    for (name, messages) in [
        (
            "settings project",
            vec![catalog::Msg::EditProject("website".into())],
        ),
        ("settings client", vec![catalog::Msg::Manage]),
        (
            "settings delete client",
            vec![catalog::Msg::Manage, catalog::Msg::DeleteClient],
        ),
    ] {
        check_all(name, |p| {
            local(p);
            for m in messages.clone() {
                p.app.update(Message::LocalCatalog(m));
            }
        });
    }
    for confirm in [false, true] {
        check_all(&format!("settings account {confirm}"), |p| {
            let mut account = account_view(3, Some("the key was revoked"));
            account.account.identity.warnings = vec![LONG.into()];
            account.account.identity.organization = "Acme International Holding".into();
            let id = account.account.id;
            core_state(&mut p.app, state(vec![account]));
            p.app.update(Message::OpenSettings);
            p.app.update(Message::AskRemove(confirm.then_some(id)));
        });
    }
}

#[test]
fn setup_and_about_fit() {
    let kind = ProviderKind::new("fake");
    let choose = |owner| Message::Connect(owner, connect::Msg::Choose(kind.clone()));
    check_all("add account", |p| {
        core_state(&mut p.app, state(vec![]));
        p.app.update(Message::OpenSettings);
        p.app.update(Message::AddAccount);
    });
    check_all("credentials", |p| {
        core_state(&mut p.app, state(vec![]));
        p.app.update(Message::OpenSettings);
        p.app.update(Message::AddAccount);
        p.app.update(choose(Owner::Settings));
    });
    check_all("about", |p| {
        p.app.update(Message::OpenAbout);
    });
    for goal in [false, true] {
        check_all(&format!("month, goal {goal}"), |p| {
            busy_phone(p, Capabilities::default());
            p.app.settings.experimental.this_month_goal = goal;
            p.app.update(Message::OpenMonth);
        });
    }
    for steps in [false, true] {
        for os in [Os::Ios, Os::Android] {
            let mut p = phone_with(os, false);
            core_state(&mut p.app, state(vec![]));
            assert!(find(&p.app, p.id, "Welcome to Stint"));
            if steps {
                p.app.update(choose(Owner::Welcome));
            }
            check(&format!("welcome {steps} {os:?}"), &p, 320.0);
        }
    }
}

/// Finds `text` in the screen, `width` wide.
fn at(p: &Phone, width: f32, text: &str) -> Rectangle {
    let mut ui = screen(p, width);
    ui.find(text)
        .unwrap_or_else(|_| panic!("no {text:?}"))
        .bounds()
}

#[test]
fn a_width_change_rearranges_the_rows() {
    let mut p = phone_with(Os::Ios, true);
    busy_phone(&mut p, Capabilities::default());
    let below = |width| {
        let times = p.app.options.time_format;
        let start = times.clock(p.app.core_state().history[0].start);
        at(&p, width, &start).y > at(&p, width, "short").y
    };
    assert!(below(390.0), "compact: the times under the description");
    assert!(!below(844.0), "wide: beside it");
    // The same widgets, as when the phone is turned.
    let mut ui = screen(&p, 390.0).resize(Size::new(844.0, 390.0));
    let row = ui.find("short").unwrap().bounds();
    assert!(row.x > 200.0, "the cached day is redrawn: {row:?}");
}

/// A phone with yesterday's entries, newest first: names and description, a
/// break, nothing set, long names and description.
fn grouped(os: Os, edit: bool) -> (Phone, Vec<tt_core::model::EntryId>) {
    let mut p = phone_with(os, true);
    let tz = jiff::tz::TimeZone::system();
    let yesterday = tz.to_datetime(p.app.now).date().yesterday().unwrap();
    let entry = |hour: i8, project: &str, description: &str| {
        let start = tz.to_timestamp(yesterday.at(hour, 0, 0, 0)).unwrap();
        let mut e = TimeEntry::started(start);
        e.end = Some(e.start + jiff::SignedDuration::from_mins(50));
        e.project = (!project.is_empty()).then(|| project.into());
        e.description = description.into();
        e
    };
    let mut pause = entry(15, "", "");
    pause.kind = tt_core::model::EntryKind::Break {
        break_type: Some("Lunch".into()),
    };
    let history = vec![
        entry(16, "Website", "short"),
        pause,
        entry(14, "", ""),
        entry(13, LONG, LONG),
        entry(12, "Website", "short"),
    ];
    let ids = history.iter().map(|e| e.id).collect();
    let state = AppState {
        history: history.into(),
        capabilities: Capabilities {
            edit,
            ..Capabilities::default()
        },
        ..state(vec![])
    };
    core_state(&mut p.app, state);
    (p, ids)
}

#[test]
fn lines_of_an_entry_are_closer_than_entries() {
    for os in [Os::Ios, Os::Android] {
        for (width, edit) in [(320.0, true), (390.0, true), (844.0, true), (390.0, false)] {
            let (p, ids) = grouped(os, edit);
            let mut ui = screen(&p, width);
            let mut found = Bounds::default();
            ui.operate(&mut found);
            // The lines at the left; wide, the names and description.
            let column = if width < 600.0 {
                0.0..40.0
            } else {
                200.0..300.0
            };
            let lines: Vec<Vec<Rectangle>> = ids
                .iter()
                .map(|id| {
                    let row = ui.find(history::row_id("row", *id)).unwrap().bounds();
                    let mut lines: Vec<_> = found
                        .texts
                        .iter()
                        .map(|(_, b)| *b)
                        .filter(|b| column.contains(&b.x) && row.contains(b.center()))
                        .collect();
                    lines.sort_by(|a, b| a.y.total_cmp(&b.y));
                    lines
                })
                .collect();
            let gap = |a: &Rectangle, b: &Rectangle| b.y - (a.y + a.height);
            // Not where nothing is beside the icons: the break and, read-only,
            // the entry without a description.
            let inside = [0, 2, 3, 4]
                .iter()
                .filter(|i| edit || **i != 2)
                .flat_map(|i| lines[*i].windows(2).map(|w| gap(&w[0], &w[1])))
                .fold(0.0, f32::max);
            let between = lines
                .windows(2)
                .map(|w| gap(w[0].last().unwrap(), &w[1][0]))
                .fold(f32::INFINITY, f32::min);
            assert_eq!(lines[0].len(), if width < 600.0 { 3 } else { 2 });
            assert!(
                inside > 0.0 && between >= 2.0 * inside,
                "{os:?} {width}: {inside} inside, {between} between"
            );
        }
    }
}

#[test]
fn values_of_an_entry_have_touch_areas_one_below_the_other() {
    for os in [Os::Ios, Os::Android] {
        let (p, ids) = grouped(os, true);
        let mut ui = screen(&p, 320.0);
        let row = ui.find(history::row_id("row", ids[0])).unwrap().bounds();
        // What each pixel of a line down the left side opens.
        let mut opened: Vec<(String, f32)> = Vec::new();
        let mut y = row.y;
        while y < row.y + row.height {
            let message = tap(&mut ui, Point::new(row.x + 10.0, y));
            match opened.last_mut() {
                Some((last, height)) if *last == message => *height += 1.0,
                _ => opened.push((message, 1.0)),
            }
            y += 1.0;
        }
        opened.retain(|(message, _)| !message.is_empty());
        assert_eq!(opened.len(), 3, "{os:?}: {opened:?}");
        let least = crate::ui::style::for_os(os).line;
        for ((message, height), target) in opened.iter().zip(["Names", "Description", "Start"]) {
            assert!(
                message.contains(target) && *height >= least,
                "{os:?} {target}: {opened:?}"
            );
        }
    }
}

#[test]
fn a_line_separates_the_entries_on_mobile_only() {
    let (p, ids) = grouped(Os::Ios, true);
    let mut ui = screen(&p, 390.0);
    let mut bounds = |action, id| ui.find(history::row_id(action, id)).unwrap().bounds();
    for pair in ids.windows(2) {
        let (above, line) = (bounds("row", pair[0]), bounds("line", pair[1]));
        let below = bounds("row", pair[1]);
        assert!(
            above.y + above.height <= line.y && line.y + line.height <= below.y,
            "{above:?} {line:?} {below:?}"
        );
        assert_eq!((line.x, line.width), (below.x, below.width));
    }
    drop(ui);
    ui::testing::use_style(Os::MacOs);
    let mut ui = iced_test::simulator(p.app.view(p.id));
    assert!(ui.find(history::row_id("row", ids[1])).is_ok());
    assert!(ui.find(history::row_id("line", ids[1])).is_err());
}

/// The messages for the open editor, from wherever they come.
fn editor_messages(ui: Simulator<'_, Message>) -> Vec<inline_edit::Msg> {
    ui.into_messages()
        .filter_map(|m| match m {
            Message::Inline(m) | Message::History(history::Msg::Inline(m)) => Some(m),
            _ => None,
        })
        .collect()
}

#[test]
fn save_and_cancel_are_enter_and_escape() {
    let press = |target, label: &str| {
        let mut p = phone_with(Os::Android, true);
        open_editor(&mut p, target);
        if target == inline_edit::Target::Start {
            answer_preview(&mut p.app, &mut p.rx, vec![], None);
        }
        if target == inline_edit::Target::Description {
            let typed = inline_edit::Msg::Description("new".into());
            p.app.update(Message::Inline(typed));
        }
        let mut ui = screen(&p, 390.0);
        ui.click(label).unwrap();
        let clicked = editor_messages(ui);
        let input = match target {
            inline_edit::Target::Description => inline_edit::DESCRIPTION_ID,
            _ => inline_edit::START_TIME_ID,
        };
        let mut ui = screen(&p, 390.0);
        ui.click(iced::widget::Id::new(input)).unwrap();
        ui.drain().for_each(drop);
        ui.tap_key(Key::Named(match label {
            "Save" => Named::Enter,
            _ => Named::Escape,
        }));
        let keyed = editor_messages(ui);
        assert_eq!(clicked, keyed, "{target:?} {label}");
        assert_eq!(clicked.len(), 1, "{target:?} {label}");
    };
    for target in [inline_edit::Target::Description, inline_edit::Target::Start] {
        press(target, "Save");
        press(target, "Cancel");
    }
}

#[test]
fn a_tap_elsewhere_cancels_but_a_scroll_does_not() {
    let mut p = phone_with(Os::Ios, true);
    open_editor(&mut p, inline_edit::Target::Description);
    let elsewhere = at(&p, 390.0, "Yesterday").center();
    let sent = |end: Option<Point>| {
        let mut ui = screen(&p, 390.0);
        ui.press_finger(elsewhere);
        if let Some(end) = end {
            ui.move_finger(end);
        }
        ui.lift_finger();
        editor_messages(ui)
    };
    assert!(matches!(sent(None)[..], [inline_edit::Msg::Cancel(_)]));
    assert_eq!(sent(Some(elsewhere + iced::Vector::new(0.0, 40.0))), []);
}

/// On a desktop these editors have no buttons.
#[test]
fn desktop_editors_have_no_buttons() {
    let (mut app, _dir) = app();
    let _rx = with_core(&mut app);
    let (id, done) = with_finished_entry(&mut app, Capabilities::default());
    for target in [inline_edit::Target::Names, inline_edit::Target::Description] {
        app.update(Message::Inline(inline_edit::Msg::Open(done.id, target)));
        assert!(app.inline.is_some());
        assert!(!find(&app, id, "Save") && !find(&app, id, "Cancel"));
    }
}

#[test]
fn a_tap_shows_why_something_is_off() {
    let mut p = phone_with(Os::Ios, true);
    let capabilities = Capabilities {
        edit: false,
        delete: false,
        ..Capabilities::default()
    };
    busy_phone(&mut p, capabilities);
    let id = p.app.core_state().history[0].id;
    let reason = p.app.history.edit_blocked().unwrap().to_owned();
    click(&mut p.app, p.id, "short");
    assert_eq!(p.app.notice.as_deref(), Some(reason.as_str()));
    assert!(p.app.inline.is_none());
    assert!(find(&p.app, p.id, &reason));
    p.app.update(Message::DismissNotice);
    click(&mut p.app, p.id, history::row_id("delete", id));
    assert!(p.app.notice.is_some());
    assert!(p.app.confirm_delete.is_none());
}

#[test]
fn a_tap_on_the_sync_mark_says_what_it_is() {
    let mut p = phone_with(Os::Ios, true);
    busy_phone(&mut p, Capabilities::default());
    let id = p.app.core_state().history[1].id;
    assert!(!find(&p.app, p.id, "Synced."));
    click(&mut p.app, p.id, history::row_id("sync", id));
    assert!(find(&p.app, p.id, "Synced."));
    // A pointer has the tooltip and nothing to close the line with.
    ui::testing::use_style(Os::Linux);
    assert!(!find(&p.app, p.id, "Synced."));
}

#[test]
fn a_notice_shows_over_an_edited_row() {
    let mut p = phone_with(Os::Ios, true);
    open_editor(&mut p, inline_edit::Target::Description);
    p.app
        .update(Message::History(history::Msg::Explain("why".into())));
    for size in [Size::new(402.0, 480.0), Size::new(402.0, 800.0)] {
        let mut ui = Simulator::with_size(iced::Settings::default(), size, p.app.view(p.id));
        assert!(ui.find("why").unwrap().visible_bounds().is_some());
    }
}

#[test]
fn texts_name_the_device() {
    let account = account_view(0, None);
    for (os, name) in [(Os::Ios, "this device"), (Os::Linux, "this computer")] {
        ui::testing::use_style(os);
        assert!(ui::settings::remove_question(&account).contains(name));
        assert_eq!(ui::style::this_device(), name);
    }
}

/// Focuses `input` and scrolls as iced does when the keyboard opens.
fn focus_above_keyboard(ui: &mut Simulator<'_, Message>, input: &'static str, size: Size) {
    use iced::advanced::widget::operation::{Outcome, focusable};
    let id = iced::widget::Id::new(input);
    let mut operations: Vec<Box<dyn Operation>> = vec![
        Box::new(focusable::focus(id)),
        Box::new(focusable::ensure_visible(Rectangle::with_size(size))),
    ];
    operations.reverse();
    while let Some(mut operation) = operations.pop() {
        ui.operate(&mut *operation);
        if let Outcome::Chain(next) = operation.finish() {
            operations.push(next);
        }
    }
    // The scroll is animated.
    let now = std::time::Instant::now();
    for s in 0..3 {
        let at = now + std::time::Duration::from_secs(s);
        ui.simulate([iced::Event::Window(window::Event::RedrawRequested(at))]);
    }
}

#[test]
fn an_editor_stays_above_the_keyboard() {
    // Two phones upright and one on its side, with the keyboard.
    for size in [
        Size::new(320.0, 290.0),
        Size::new(402.0, 480.0),
        Size::new(844.0, 190.0),
    ] {
        for (target, input) in [
            (
                inline_edit::Target::Description,
                inline_edit::DESCRIPTION_ID,
            ),
            (inline_edit::Target::Names, inline_edit::NAMES_ID),
        ] {
            let mut p = phone_with(Os::Ios, true);
            open_editor(&mut p, target);
            let last = p.app.core_state().history[2].id;
            p.app
                .update(Message::Inline(inline_edit::Msg::Open(last, target)));
            let mut ui = Simulator::with_size(iced::Settings::default(), size, p.app.view(p.id));
            focus_above_keyboard(&mut ui, input, size);
            for bounds in [
                ui.find(iced::widget::Id::new(input))
                    .unwrap()
                    .visible_bounds(),
                ui.find("Cancel").unwrap().visible_bounds(),
            ] {
                let bounds = bounds.unwrap_or_else(|| panic!("{target:?} at {size:?}"));
                assert!(bounds.height > 15.0, "{target:?} at {size:?}: {bounds:?}");
            }
        }
    }
}

#[test]
fn the_top_scrolls_above_the_keyboard() {
    let size = Size::new(320.0, 290.0);
    let mut p = phone_with(Os::Ios, true);
    busy_phone(&mut p, Capabilities::default());
    p.app.update(Message::ShowStart(true));
    let mut ui = Simulator::with_size(iced::Settings::default(), size, p.app.view(p.id));
    focus_above_keyboard(&mut ui, start_form::DESCRIPTION_ID, size);
    assert!(ui.find("Start").unwrap().visible_bounds().is_some());
    assert!(ui.find("short").unwrap().visible_bounds().is_none());
}
