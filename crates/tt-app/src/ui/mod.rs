//! Views.

pub mod about;
pub mod catch_up;
pub mod connect;
pub mod edit_entry;
pub mod history;
pub mod idle_prompt;
pub mod names;
pub mod running_entry;
pub mod settings;
pub mod start_form;
pub mod status;
pub mod style;
pub mod time_input;
pub mod welcome;

use iced::Element;
use iced::widget::{button, center, column, opaque, row, rule, space, stack, text};
use jiff::Timestamp;
use jiff::tz::TimeZone;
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
pub const APP_NAME: &str = "Stint - Time Tracking";
/// Short name where space is tight.
pub const SHORT_NAME: &str = "stint";

pub struct MainView<'a> {
    pub core: &'a AppState,
    pub show_about: bool,
    pub catch_up_details: bool,
    pub include_unmatched: bool,
    pub notice: Option<&'a str>,
    pub start_form: &'a start_form::StartForm,
    pub running_view: &'a running_entry::RunningView,
    pub history: &'a history::HistoryView,
    pub edit: Option<&'a edit_entry::EditDialog>,
    /// Label of the entry the delete question is about.
    pub confirm_delete: Option<&'a str>,
    pub now: Timestamp,
    pub time: TimeFormat,
}

/// "Delete this entry?" with Delete and Cancel.
fn confirm_delete(label: &str) -> Element<'_, Message> {
    style::dialog(
        column![
            style::body(format!("Delete {label}?")),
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

pub fn main_window<'a>(view: &MainView<'a>) -> Element<'a, Message> {
    let mut content =
        column![status::bar(&view.core.connectivity, view.time)].spacing(STYLE.spacing);
    if let Some(error) = &view.core.store_error {
        content = content.push(text(format!("⚠ {error}")).size(STYLE.text_size));
    }
    if let Some(notice) = view.notice {
        content = content.push(notice_row(notice));
    }
    let mut tracking = column![].spacing(STYLE.spacing);
    if let Some(entry) = &view.core.running {
        tracking = tracking
            .push(running_entry::view(
                view.running_view,
                entry,
                view.now,
                view.history.edit_blocked(),
                Message::Running,
            ))
            .push(rule::horizontal(1));
    }
    tracking = tracking.push(start_form::view(
        view.start_form,
        view.core,
        view.now,
        view.time,
        Message::StartForm,
    ));
    let content = content
        .push(tracking)
        .push(rule::horizontal(1))
        .push(history::view(view.history, view.core, Message::History))
        .push(
            row![
                space::horizontal(),
                button(text("Settings").size(STYLE.text_size)).on_press(Message::OpenSettings),
                button(text("About").size(STYLE.text_size)).on_press(Message::ShowAbout(true)),
                button(text("Quit").size(STYLE.text_size)).on_press(Message::Quit),
            ]
            .spacing(STYLE.spacing),
        )
        .padding(STYLE.padding);

    let dialog: Option<Element<'a, Message>> = if view.show_about {
        Some(about::dialog())
    } else if let Some(dialog) = view.edit {
        Some(edit_entry::view(
            dialog,
            view.core,
            view.now,
            view.time,
            Message::Edit,
        ))
    } else if let Some(label) = view.confirm_delete {
        Some(confirm_delete(label))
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
    match dialog {
        Some(dialog) => stack![content, opaque(center(dialog))].into(),
        None => content.into(),
    }
}
