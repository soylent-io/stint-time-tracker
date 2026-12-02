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

/// Width limit of dialogs holding a form.
pub const FORM_DIALOG_WIDTH: f32 = 460.0;

/// [`dialog`] that fills the window up to [`FORM_DIALOG_WIDTH`].
pub fn form_dialog<'a, M: 'a>(
    content: impl Into<iced::Element<'a, M>>,
) -> iced::widget::Container<'a, M> {
    dialog(content)
        .width(iced::Length::Fill)
        .max_width(FORM_DIALOG_WIDTH)
}

/// `content` with `dialog`, if any, centered over it; the content cannot be
/// used while the dialog shows.
pub fn modal<'a, M: 'a>(
    content: impl Into<iced::Element<'a, M>>,
    dialog: Option<iced::Element<'a, M>>,
) -> iced::Element<'a, M> {
    use iced::widget::{center, opaque, stack};
    match dialog {
        Some(dialog) => stack![
            content.into(),
            opaque(center(dialog).padding(STYLE.padding))
        ]
        .into(),
        None => content.into(),
    }
}

/// Black or white text, whichever contrasts more with `c` (WCAG).
pub fn ink(c: tt_core::model::Rgb) -> iced::Color {
    let lin = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.039_28 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let l = 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
    // Contrast with black (l + 0.05) / 0.05 against white 1.05 / (l + 0.05).
    if (l + 0.05) * (l + 0.05) > 0.0525 {
        iced::Color::BLACK
    } else {
        iced::Color::WHITE
    }
}

/// `content` with `text` as its tooltip, at `position`.
pub fn tooltip_at<'a, M: 'a>(
    content: impl Into<iced::Element<'a, M>>,
    text: impl Into<String>,
    position: iced::widget::tooltip::Position,
) -> iced::Element<'a, M> {
    use iced::widget::container;
    iced::widget::tooltip(
        content,
        container(small(text.into()))
            .padding(4)
            .style(container::bordered_box),
        position,
    )
    .into()
}

/// `content` with `text` as its tooltip above it.
pub fn with_tooltip<'a, M: 'a>(
    content: impl Into<iced::Element<'a, M>>,
    text: impl Into<String>,
) -> iced::Element<'a, M> {
    tooltip_at(content, text, iced::widget::tooltip::Position::Top)
}

/// Width of the buttons at the right of the main window's top row.
pub const ACTION_WIDTH: f32 = 110.0;

/// A top-row button: fixed width, centered label.
pub fn action_button<'a, M: Clone + 'a>(label: &'a str, msg: Option<M>) -> iced::Element<'a, M> {
    iced::widget::button(
        body(label)
            .width(iced::Length::Fill)
            .align_x(iced::alignment::Horizontal::Center),
    )
    .width(ACTION_WIDTH)
    .on_press_maybe(msg)
    .into()
}

/// A surface that acts on a click anywhere outside its own buttons (a
/// history row, the running entry): transparent, the weak background on
/// hover, a pointer cursor while `msg` is set.
pub fn clickable<'a, M: Clone + 'a>(
    content: impl Into<iced::Element<'a, M>>,
    msg: Option<M>,
) -> iced::widget::Button<'a, M> {
    use iced::widget::button;
    button(content)
        .padding([2.0, 4.0])
        .width(iced::Length::Fill)
        .style(|theme: &iced::Theme, status| {
            let palette = theme.extended_palette();
            button::Style {
                background: matches!(status, button::Status::Hovered)
                    .then(|| palette.background.weak.color.into()),
                text_color: palette.background.base.text,
                border: iced::border::rounded(4),
                ..button::Style::default()
            }
        })
        .on_press_maybe(msg)
}

/// A history row or the running entry: a click opens the edit dialog, with
/// "Edit entry" below it (or why editing is `blocked`). While its inline
/// drop-down is open (`editing_here`) it is a plain surface: no tooltip
/// over the list, and a click elsewhere only closes the drop-down.
pub fn edit_surface<'a, M: Clone + 'a>(
    content: impl Into<iced::Element<'a, M>>,
    editing_here: bool,
    blocked: Option<&str>,
    on_edit: M,
) -> iced::Element<'a, M> {
    if editing_here {
        return clickable(content, None).into();
    }
    tooltip_at(
        clickable(content, blocked.is_none().then_some(on_edit)),
        blocked.unwrap_or("Edit entry").to_owned(),
        iced::widget::tooltip::Position::Bottom,
    )
}

/// Client, project and activity names on one line that never wraps: cut
/// off at the available width, full text as a tooltip, drawn on the
/// provider's `color` (with black or white text, whichever contrasts more).
pub fn one_line<'a, M: 'a>(
    names: &str,
    color: Option<tt_core::model::Rgb>,
    size: f32,
) -> iced::Element<'a, M> {
    use iced::widget::{container, text};
    use iced::{Color, Length, border};
    if names.is_empty() {
        return iced::widget::space().into();
    }
    let label = text(names.to_owned())
        .size(size)
        .wrapping(text::Wrapping::None);
    let pill = match color {
        None => container(label),
        Some(c) => {
            let background = Color::from_rgb8(c.r, c.g, c.b);
            container(label.color(ink(c)))
                .padding([1.0, 6.0])
                .style(move |_| container::Style {
                    background: Some(background.into()),
                    border: border::rounded(4),
                    ..container::Style::default()
                })
        }
    };
    // Shrink: the rest of the line stays free (a row clicked there edits).
    with_tooltip(container(pill).width(Length::Shrink).clip(true), names)
}

/// "1 change", "3 changes".
pub fn plural(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ink_contrasts() {
        let dark = |s| ink(tt_core::model::Rgb::parse(s).unwrap()) == iced::Color::BLACK;
        assert!(dark("#ffffff") && dark("#ffeb3b") && dark("#8bc34a"));
        assert!(!dark("#000000") && !dark("#1565c0") && !dark("#7b1fa2"));
        assert!(dark("#808080"), "mid gray: black contrasts more");
    }

    #[test]
    fn long_names_stay_on_one_line() {
        let long = "Website relaunch for the northern region · Acme Corporation International";
        for color in [None, tt_core::model::Rgb::parse("#2da608")] {
            let mut ui = iced_test::Simulator::with_size(
                iced::Settings::default(),
                iced::Size::new(200.0, 100.0),
                one_line::<()>(long, color, STYLE.text_size),
            );
            let line = ui.find(long).unwrap().bounds();
            assert!(
                line.height < STYLE.text_size * 2.0,
                "one line, got {line:?}"
            );
        }
    }
}
