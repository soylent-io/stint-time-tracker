//! Views.

pub mod about;
pub mod style;

use iced::widget::{
    button, center, checkbox, column, container, opaque, pick_list, row, space, stack, text,
};
use iced::{Element, Length};
use tt_core::settings::{Settings, ThemePreference};

use crate::app::Message;
use style::STYLE;

/// Full app name: window title, About dialog.
pub const APP_NAME: &str = "Stint - Time Tracking";
/// Short name where space is tight.
pub const SHORT_NAME: &str = "stint";

pub struct MainView<'a> {
    pub settings: &'a Settings,
    pub start_at_login_error: Option<&'a str>,
    pub save_error: Option<&'a str>,
    pub show_about: bool,
}

pub fn main_window<'a>(view: &MainView<'a>) -> Element<'a, Message> {
    let mut settings = column![
        checkbox(view.settings.start_at_login)
            .label("Start at login")
            .on_toggle(Message::StartAtLoginToggled)
            .text_size(STYLE.text_size),
        row![
            text("Theme").size(STYLE.text_size),
            pick_list(
                ThemePreference::ALL,
                Some(view.settings.theme),
                Message::ThemeChanged
            )
            .text_size(STYLE.text_size),
        ]
        .spacing(STYLE.spacing)
        .align_y(iced::Alignment::Center),
    ]
    .spacing(STYLE.spacing / 2.0);
    if let Some(error) = view.save_error {
        settings = settings
            .push(text(format!("Could not save settings: {error}")).size(STYLE.small_text_size));
    }
    if let Some(error) = view.start_at_login_error {
        settings = settings.push(
            text(format!("Could not update login items: {error}")).size(STYLE.small_text_size),
        );
    }

    let content = column![
        text(APP_NAME).size(STYLE.title_size),
        // Empty content area; later changes add tracking and history here.
        container(space()).width(Length::Fill).height(Length::Fill),
        settings,
        row![
            space::horizontal(),
            button(text("About").size(STYLE.text_size)).on_press(Message::ShowAbout(true)),
            button(text("Quit").size(STYLE.text_size)).on_press(Message::Quit),
        ]
        .spacing(STYLE.spacing),
    ]
    .spacing(STYLE.spacing)
    .padding(STYLE.padding);

    if view.show_about {
        stack![content, opaque(center(about::dialog()))].into()
    } else {
        content.into()
    }
}
