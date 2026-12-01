//! Views.

pub mod about;
pub mod catch_up;
pub mod connect;
pub mod running_entry;
pub mod settings;
pub mod start_form;
pub mod status;
pub mod style;
pub mod time_input;
pub mod welcome;

use iced::widget::{button, center, column, opaque, row, rule, scrollable, space, stack, text};
use iced::{Element, Length};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tt_core::worker::AppState;

use crate::app::Message;
use style::STYLE;

/// `t` in the system time zone, formatted with `strftime` directives.
pub fn local_time(t: Timestamp, format: &str) -> String {
    t.to_zoned_datetime(TimeZone::system())
        .strftime(format)
        .to_string()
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
    pub now: Timestamp,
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
    let mut content = column![status::bar(&view.core.connectivity)].spacing(STYLE.spacing);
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
                Message::Running,
            ))
            .push(rule::horizontal(1));
    }
    tracking = tracking.push(start_form::view(
        view.start_form,
        view.core,
        view.now,
        Message::StartForm,
    ));
    let content = content
        .push(
            scrollable(tracking)
                .width(Length::Fill)
                .height(Length::Fill),
        )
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

    if view.show_about {
        stack![content, opaque(center(about::dialog()))].into()
    } else if let Some(offer) = &view.core.catch_up {
        stack![
            content,
            opaque(center(catch_up::dialog(
                offer,
                view.catch_up_details,
                view.include_unmatched
            )))
        ]
        .into()
    } else {
        content.into()
    }
}
