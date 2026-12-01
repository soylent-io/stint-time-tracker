//! Spacing and font sizes per OS, close to each platform's defaults.

use tt_core::os::Os;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub spacing: f32,
    pub padding: f32,
    pub text_size: f32,
    pub small_text_size: f32,
    pub title_size: f32,
}

pub const fn for_os(os: Os) -> Style {
    match os {
        // AppKit: 13 pt system font, 20 pt window margins.
        Os::MacOs => Style {
            spacing: 8.0,
            padding: 20.0,
            text_size: 13.0,
            small_text_size: 11.0,
            title_size: 20.0,
        },
        // Fluent: 14 px body, 12 px caption.
        Os::Windows => Style {
            spacing: 8.0,
            padding: 16.0,
            text_size: 14.0,
            small_text_size: 12.0,
            title_size: 20.0,
        },
        // GNOME/KDE: ~14.7 px (11 pt) body.
        Os::Linux => Style {
            spacing: 6.0,
            padding: 18.0,
            text_size: 14.0,
            small_text_size: 12.0,
            title_size: 20.0,
        },
    }
}

pub const STYLE: Style = for_os(Os::current());

/// Body text.
pub fn body<'a>(s: impl iced::widget::text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    iced::widget::text(s).size(STYLE.text_size)
}

/// Secondary text (hints, details, errors next to controls).
pub fn small<'a>(s: impl iced::widget::text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    iced::widget::text(s).size(STYLE.small_text_size)
}

/// Window and section titles.
pub fn title<'a>(s: impl iced::widget::text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    iced::widget::text(s).size(STYLE.title_size)
}

/// The frame of a dialog shown over the main window.
pub fn dialog<'a, M: 'a>(
    content: impl Into<iced::Element<'a, M>>,
) -> iced::widget::Container<'a, M> {
    iced::widget::container(content)
        .padding(STYLE.padding)
        .width(iced::Length::Shrink)
        .style(iced::widget::container::bordered_box)
}

/// "1 change", "3 changes".
pub fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}
