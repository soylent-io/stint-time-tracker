//! Views.

pub mod about;
pub mod catch_up;
pub mod connect;
pub mod edit_entry;
pub mod history;
pub mod icons;
pub mod idle_prompt;
pub mod inline_names;
pub mod names;
pub mod pomodoro;
pub mod running_entry;
pub mod settings;
pub mod start_form;
pub mod status;
pub mod style;
pub mod time_input;
pub mod welcome;

use iced::widget::{button, column, row, rule, space, text};
use iced::{Alignment, Element};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tt_core::model::TimeEntry;
use tt_core::worker::AppState;

use crate::app::Message;
use style::STYLE;

/// How times are shown: 24-hour or with AM/PM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeFormat {
    pub h24: bool,
}

impl Default for TimeFormat {
    fn default() -> Self {
        Self { h24: true }
    }
}

impl TimeFormat {
    /// The user's clock setting (read once at startup).
    pub fn system() -> Self {
        Self {
            h24: tt_platform::clock_format::uses_24_hour_clock(),
        }
    }

    /// Hours and minutes of `t` in `tz`.
    pub fn clock_in(self, t: Timestamp, tz: &TimeZone) -> String {
        let format = if self.h24 { "%H:%M" } else { "%-I:%M %p" };
        t.to_zoned_datetime(tz.clone()).strftime(format).to_string()
    }

    /// Hours and minutes of `t` in the system time zone.
    pub fn clock(self, t: Timestamp) -> String {
        self.clock_in(t, &TimeZone::system())
    }

    /// Like [`Self::clock`]; "now" for a running entry's end.
    pub fn clock_or_now(self, t: Option<Timestamp>) -> String {
        t.map_or_else(|| "now".to_owned(), |t| self.clock(t))
    }

    /// `YYYY-MM-DD` and the time of `t` in the system time zone.
    pub fn date_time(self, t: Timestamp) -> String {
        let tz = TimeZone::system();
        let date = t.to_zoned_datetime(tz.clone()).date();
        format!("{date} {}", self.clock_in(t, &tz))
    }
}

/// Full app name: window title, About dialog.
pub const APP_NAME: &str = "Stint - Time Tracker";
/// Short name where space is tight.
pub const SHORT_NAME: &str = "stint";

pub struct MainView<'a> {
    pub core: &'a AppState,
    /// Settings, About and Quit in the footer (no tray menu to offer them).
    pub app_commands: bool,
    pub catch_up_details: bool,
    pub include_unmatched: bool,
    pub notice: Option<&'a str>,
    /// The Start dialog's form, while it is open.
    pub start_form: Option<&'a start_form::StartForm>,
    pub running_view: &'a running_entry::RunningView,
    /// Break types to offer (empty unless breaks are in use).
    pub break_types: Vec<tt_core::model::BreakType>,
    /// The Pomodoro row: `Some` while Pomodoro is on, with the current
    /// phase and the long-break interval.
    pub pomodoro: Option<(Option<&'a tt_core::pomodoro::Phase>, u32)>,
    pub history: &'a history::HistoryView,
    /// The open inline client/project drop-down.
    pub inline_names: Option<&'a inline_names::InlineNames>,
    /// The running entry's label color (resolved once per snapshot).
    pub running_color: Option<tt_core::model::Rgb>,
    pub edit: Option<&'a edit_entry::EditDialog>,
    /// The entry the delete question is about.
    pub confirm_delete: Option<&'a TimeEntry>,
    pub now: Timestamp,
    pub time: TimeFormat,
}

/// "Delete this entry?" with its start, end and duration, Delete and Cancel.
fn confirm_delete(entry: &TimeEntry, time: TimeFormat) -> Element<'_, Message> {
    let end = entry.end.unwrap_or(entry.start);
    style::dialog(
        column![
            style::body(format!("Delete {}?", tt_core::edit::entry_label(entry))),
            style::body(format!("Start: {}", time.date_time(entry.start))),
            style::body(format!("End: {}", time.date_time(end))),
            style::body(format!(
                "Duration: {}",
                tt_core::timer::format_hms(end.duration_since(entry.start))
            )),
            style::small("It is removed here at once and at the provider when it syncs."),
            row![
                button(style::body("Delete")).on_press(Message::ConfirmDelete(true)),
                button(style::body("Cancel")).on_press(Message::ConfirmDelete(false)),
            ]
            .spacing(STYLE.spacing),
        ]
        .spacing(STYLE.spacing),
    )
    .into()
}

/// A refused command or failure, with a Dismiss button.
pub fn notice_row(notice: &str) -> Element<'_, Message> {
    row![
        style::small(notice),
        space::horizontal(),
        button(style::small("Dismiss")).on_press(Message::DismissNotice),
    ]
    .spacing(STYLE.spacing)
    .into()
}

/// Top-row button that opens the Start dialog.
pub const START_BUTTON: &str = "Start…";
/// Widget id of the reload icon.
pub const REFRESH_ID: &str = "refresh";

/// Reload icon at the left; the running entry in the middle; at the right
/// Stop and Stop at… while it runs, else Start… (off while the store is
/// unreadable).
fn top_row<'a>(view: &MainView<'a>) -> Element<'a, Message> {
    let refresh = icons::button(
        icons::Icon::Refresh,
        "Refresh",
        REFRESH_ID,
        Message::Refresh,
        None,
    );
    let (middle, actions) = match &view.core.running {
        Some(entry) => (
            running_entry::summary(
                entry,
                view.now,
                view.time,
                view.running_color,
                view.history.edit_blocked(),
                view.inline_names,
                Message::Running,
            ),
            running_entry::actions(
                view.running_view,
                entry,
                view.now,
                &view.break_types,
                Message::Running,
            ),
        ),
        None => (
            space::horizontal().into(),
            style::action_button(
                START_BUTTON,
                view.core
                    .store_error
                    .is_none()
                    .then_some(Message::ShowStart(true)),
            ),
        ),
    };
    row![refresh, middle, actions]
        .spacing(STYLE.spacing)
        .align_y(Alignment::Center)
        .into()
}

/// "N entries not in <provider>" after a dismissed catch-up question;
/// clicking asks it again.
pub fn catch_up_waiting(core: &AppState) -> Option<String> {
    (core.catch_up.is_none() && core.catch_up_waiting > 0).then(|| {
        format!(
            "{} not in {}",
            style::plural(core.catch_up_waiting, "entry", "entries"),
            core.provider_name
        )
    })
}

/// Connection status and entries waiting for catch-up; Settings, About and
/// Quit only when there is no tray menu.
fn footer<'a>(view: &MainView<'a>) -> Element<'a, Message> {
    let mut footer = row![status::bar(&view.core.connectivity, view.time)]
        .push(catch_up_waiting(view.core).map(|label| {
            button(style::small(label))
                .style(button::text)
                .on_press(Message::SyncEntries)
        }))
        .spacing(STYLE.spacing)
        .align_y(Alignment::Center);
    if view.app_commands {
        footer = footer.extend([
            button(style::small("Settings"))
                .on_press(Message::OpenSettings)
                .into(),
            button(style::small("About"))
                .on_press(Message::OpenAbout)
                .into(),
            button(style::small("Quit")).on_press(Message::Quit).into(),
        ]);
    }
    footer.into()
}

/// The start form with Cancel, as a dialog.
fn start_dialog<'a>(view: &MainView<'a>, form: &'a start_form::StartForm) -> Element<'a, Message> {
    style::form_dialog(
        column![
            start_form::view(
                form,
                view.core,
                view.now,
                view.time,
                // Not while a cycle is active: it would restart.
                matches!(view.pomodoro, Some((None, _))),
                Message::StartForm,
            ),
            button(style::body("Cancel")).on_press(Message::ShowStart(false)),
        ]
        .spacing(STYLE.spacing),
    )
    .into()
}

pub fn main_window<'a>(view: &MainView<'a>) -> Element<'a, Message> {
    let mut content = column![top_row(view)]
        .push(view.core.running.as_ref().and_then(|entry| {
            running_entry::stop_at(view.running_view, entry, view.now, Message::Running)
        }))
        .spacing(STYLE.spacing);
    if let Some(error) = &view.core.store_error {
        content = content.push(text(format!("⚠ {error}")).size(STYLE.text_size));
    }
    if let Some(notice) = view.notice {
        content = content.push(notice_row(notice));
    }
    if let Some((phase, every)) = view.pomodoro {
        content = content.push(pomodoro::view(phase, every, view.now, Message::Pomodoro));
    }
    let content = content
        .push(rule::horizontal(1))
        .push(history::view(
            view.history,
            view.core,
            view.inline_names,
            Message::History,
        ))
        .push(rule::horizontal(1))
        .push(footer(view))
        .padding(STYLE.padding);

    let dialog: Option<Element<'a, Message>> = if let Some(dialog) = view.edit {
        Some(edit_entry::view(
            dialog,
            view.core,
            view.now,
            view.time,
            Message::Edit,
        ))
    } else if let Some(entry) = view.confirm_delete {
        Some(confirm_delete(entry, view.time))
    } else if let Some(form) = view.start_form {
        Some(start_dialog(view, form))
    } else {
        view.core.catch_up.as_ref().map(|offer| {
            catch_up::dialog(
                offer,
                view.catch_up_details,
                view.include_unmatched,
                view.time,
            )
        })
    };
    style::modal(content, dialog)
}
