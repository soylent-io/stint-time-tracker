//! About window: version, license and third-party licenses.

use iced::Element;
use iced::widget::{button, column, text};

use super::APP_NAME;
use super::style::STYLE;
use crate::app::Message;

/// Window title.
pub const TITLE: &str = "About Stint";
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

pub fn window<'a>() -> Element<'a, Message> {
    let licenses = THIRD_PARTY.iter().fold(
        column![text("Third-party licenses").size(STYLE.text_size)].spacing(2),
        |col, line| col.push(text(*line).size(STYLE.small_text_size)),
    );
    iced::widget::container(
        column![
            text(APP_NAME).size(STYLE.title_size),
            text(VERSION_LABEL).size(STYLE.text_size),
            text(COPYRIGHT).size(STYLE.small_text_size),
            licenses,
            button(text("Close").size(STYLE.text_size))
                .on_press(Message::CloseKind(crate::app::WindowKind::About)),
        ]
        .spacing(STYLE.spacing),
    )
    .padding(STYLE.padding)
    .into()
}
