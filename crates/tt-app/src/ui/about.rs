//! About dialog: version, license and third-party licenses.

use iced::widget::{button, column, container, text};
use iced::{Element, Length};

use super::APP_NAME;
use super::style::STYLE;
use crate::app::Message;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const VERSION_LABEL: &str = concat!("Version ", env!("CARGO_PKG_VERSION"));
const COPYRIGHT: &str = "© Maxim Khon, soylent.io · MIT License";

/// Main third-party components and their licenses.
const THIRD_PARTY: &[&str] = &[
    "iced — MIT",
    "tokio — MIT",
    "tracing — MIT",
    "serde — MIT OR Apache-2.0",
    "toml — MIT OR Apache-2.0",
    "directories — MIT OR Apache-2.0",
    "dark-light — MIT OR Apache-2.0",
    "auto-launch — MIT",
    "interprocess — 0BSD OR Apache-2.0",
];

pub fn dialog<'a>() -> Element<'a, Message> {
    let licenses = THIRD_PARTY.iter().fold(
        column![text("Third-party licenses").size(STYLE.text_size)].spacing(2),
        |col, line| col.push(text(*line).size(STYLE.small_text_size)),
    );
    container(
        column![
            text(APP_NAME).size(STYLE.title_size),
            text(VERSION_LABEL).size(STYLE.text_size),
            text(COPYRIGHT).size(STYLE.small_text_size),
            licenses,
            button(text("Close").size(STYLE.text_size)).on_press(Message::ShowAbout(false)),
        ]
        .spacing(STYLE.spacing),
    )
    .padding(STYLE.padding)
    .width(Length::Shrink)
    .style(container::bordered_box)
    .into()
}
