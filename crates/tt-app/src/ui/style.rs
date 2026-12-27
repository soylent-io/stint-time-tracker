//! Spacing and font sizes per OS, close to each platform's defaults.

use iced::widget::Widget as _;
use tt_core::os::Os;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub spacing: f32,
    pub padding: f32,
    pub text_size: f32,
    pub small_text_size: f32,
    pub title_size: f32,
    /// Main window: gap above the top row, between the footer divider and
    /// the status line, and below the status line.
    pub edge: f32,
    /// Main window: gap between the window's left edge and the content,
    /// and between the content and the right edge (or the history's
    /// scrollbar, which then sits at the window's right edge).
    pub side: f32,
}

pub const fn for_os(os: Os) -> Style {
    match os {
        // AppKit: 13 pt system font, 20 pt window margins.
        // iOS and Android: desktop sizes until the touch layout.
        Os::MacOs | Os::Ios => Style {
            spacing: 8.0,
            padding: 20.0,
            text_size: 13.0,
            small_text_size: 11.0,
            title_size: 20.0,
            edge: 6.0,
            side: 16.0,
        },
        // Fluent: 14 px body, 12 px caption.
        Os::Windows => Style {
            spacing: 8.0,
            padding: 16.0,
            text_size: 14.0,
            small_text_size: 12.0,
            title_size: 20.0,
            edge: 6.0,
            side: 12.0,
        },
        // GNOME/KDE: ~14.7 px (11 pt) body.
        Os::Linux | Os::Android => Style {
            spacing: 6.0,
            padding: 18.0,
            text_size: 14.0,
            small_text_size: 12.0,
            title_size: 20.0,
            edge: 5.0,
            side: 14.0,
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

/// Gap between tightly grouped lines (a label and its field, a value and
/// its detail).
pub const LINE_GAP: f32 = 2.0;

/// Small text as a link: no frame and no padding, so it lines up and is as
/// tall as plain small text (footer, status bar); off without `msg`.
pub fn link<'a, M: 'a>(
    label: impl iced::widget::text::IntoFragment<'a>,
    msg: Option<M>,
) -> iced::widget::Button<'a, M, iced::Element<'a, M>> {
    iced::widget::button(small(label).boxed())
        .style(iced::widget::button::text)
        .padding(0)
        .on_press_maybe(msg)
}

/// Line height of all text (iced 0.14's default; later versions use 1.375).
const LINE_HEIGHT: iced::widget::text::LineHeight = iced::widget::text::LineHeight::Relative(1.3);

/// iced's settings with the app's line height.
pub fn iced_settings() -> iced::Settings {
    iced::Settings {
        line_height: LINE_HEIGHT,
        ..iced::Settings::default()
    }
}

/// Height of a line of text of `size`.
pub fn line_height(size: f32) -> f32 {
    LINE_HEIGHT.to_absolute(iced::Pixels(size)).0
}

/// The font text is drawn with: the renderer's default (the OS's own
/// sans-serif font, so widths differ per OS), which `iced_test` replaces
/// with its bundled Fira Sans.
const FONT: iced::Font = if cfg!(test) {
    iced::Font::new("Fira Sans")
} else {
    iced::Font::DEFAULT
};

/// Width of `s` on one line at `size`, in the font it is drawn with.
pub fn text_width(s: &str, size: f32) -> f32 {
    use iced::advanced::text::{self, Paragraph as _};
    <iced::Renderer as text::Renderer>::Paragraph::with_text(text::Text {
        content: s,
        bounds: iced::Size::INFINITE,
        size: size.into(),
        line_height: LINE_HEIGHT,
        font: FONT,
        align_x: text::Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: text::Shaping::default(),
        wrapping: text::Wrapping::None,
        ellipsis: text::Ellipsis::None,
        hint_factor: None,
    })
    .min_width()
}

/// Width of a [`drop_down`] with these options: iced's pick list is its
/// widest option, a handle as wide as the text size and its padding.
pub fn drop_down_width<T: ToString>(options: &[T]) -> f32 {
    let pad = iced::widget::button::DEFAULT_PADDING;
    widest(options.iter().map(ToString::to_string)) + STYLE.text_size + pad.left + pad.x()
}

/// Width of the widest of `texts` in body text.
pub fn widest(texts: impl IntoIterator<Item = impl AsRef<str>>) -> f32 {
    texts
        .into_iter()
        .map(|t| text_width(t.as_ref(), STYLE.text_size))
        .fold(0.0, f32::max)
}

/// Every label of a [`labeled`] line.
pub const LABELS: [&str; 16] = [
    "Theme",
    "Idle",
    "Screen lock",
    "Sleep",
    "Work",
    "Short break",
    "Long break",
    "Long break interval",
    "During breaks",
    "Account",
    "Default sync mode",
    "Client",
    "Projects",
    "Name",
    "Provider",
    "Organization",
];

/// Width of the label column of label/control lines: the widest of
/// [`LABELS`] and a pixel to spare (text laid out in exactly its width may
/// wrap), so every control starts right after it, in one column.
pub fn label_width() -> f32 {
    static WIDTH: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *WIDTH.get_or_init(|| (widest(LABELS) + 1.0).ceil())
}

/// A label in the label column, then its control.
pub fn labeled<'a, M: 'a>(
    label: &'a str,
    control: impl iced::widget::Widget<M> + 'a,
) -> iced::widget::Row<iced::Element<'a, M>> {
    debug_assert!(LABELS.contains(&label), "{label:?} not in LABELS");
    iced::widget::row![body(label).width(label_width()), control.boxed()]
        .spacing(STYLE.spacing)
        .align_y(iced::Alignment::Center)
}

/// Most rows an open drop-down list shows; it scrolls beyond them.
pub const MENU_ROWS: usize = 5;

/// Height of an open drop-down list of `options` in `text_size` with the
/// default padding (at most [`MENU_ROWS`] rows). Short enough to fit above or below its selector anywhere in a
/// window of the smallest size: iced 0.14 lays out a taller list into the
/// window, where it can cover its own selector.
pub fn menu_height(options: usize, text_size: f32) -> f32 {
    #[allow(clippy::cast_precision_loss)] // at most MENU_ROWS
    let rows = options.min(MENU_ROWS) as f32;
    // iced's row: the line plus the pick list's padding (a button's).
    rows * (line_height(text_size) + iced::widget::button::DEFAULT_PADDING.y())
}

/// A drop-down with body text whose open list is [`menu_height`] tall.
pub fn drop_down<'a, T, L, V, M>(
    options: L,
    selected: Option<V>,
    on_select: impl Fn(T) -> M + 'a,
) -> iced::widget::PickList<'a, T, L, V, M>
where
    T: ToString + PartialEq + Clone + 'a,
    L: std::borrow::Borrow<[T]> + 'a,
    V: std::borrow::Borrow<T> + 'a,
    M: Clone,
{
    let height = menu_height(options.borrow().len(), STYLE.text_size);
    iced::widget::pick_list(selected, options, T::to_string)
        .on_select(on_select)
        .text_size(STYLE.text_size)
        .menu_height(height)
}

/// The look of a drop-down that cannot be used (see [`disabled`]).
pub fn dimmed_drop_down(
    theme: &iced::Theme,
    _: iced::widget::pick_list::Status,
) -> iced::widget::pick_list::Style {
    use iced::widget::pick_list;
    let style = pick_list::default(theme, pick_list::Status::Active);
    let dim = |c: iced::Color| c.scale_alpha(0.5);
    pick_list::Style {
        text_color: dim(style.text_color),
        handle_color: dim(style.handle_color),
        border: iced::Border {
            color: dim(style.border.color),
            ..style.border
        },
        ..style
    }
}

/// `content` laid out and drawn as usual, but it cannot be used: a layer
/// over it takes the pointer (iced 0.14 widgets have no disabled state).
pub fn disabled<'a, M: Clone + 'a>(
    content: impl iced::widget::Widget<M> + 'a,
) -> iced::Element<'a, M> {
    use iced::widget::{mouse_area, space, stack};
    stack![
        content.boxed(),
        mouse_area(space().width(iced::Length::Fill).height(iced::Length::Fill))
            .interaction(iced::mouse::Interaction::NotAllowed),
    ]
    .boxed()
}

/// Padding of every dialog button.
pub const DIALOG_BUTTON_PADDING: iced::Padding = iced::Padding {
    top: 5.0,
    right: 10.0,
    bottom: 5.0,
    left: 10.0,
};

/// Height of every dialog button.
pub fn dialog_button_height() -> f32 {
    line_height(STYLE.text_size) + DIALOG_BUTTON_PADDING.top + DIALOG_BUTTON_PADDING.bottom
}

/// A dialog's action button: body text and [`DIALOG_BUTTON_PADDING`], so
/// every dialog button is [`dialog_button_height`] tall; off without `msg`.
pub fn dialog_button<'a, M: Clone + 'a>(
    label: impl iced::widget::text::IntoFragment<'a>,
    msg: Option<M>,
) -> iced::widget::Button<'a, M, iced::Element<'a, M>> {
    iced::widget::button(body(label).boxed())
        .padding(DIALOG_BUTTON_PADDING)
        .on_press_maybe(msg)
}

/// A dialog's [`dialog_button`]s: one row at the right edge of its content.
/// The row fills the width its parent gives it, so a parent that shrinks
/// to its content must be wider than the buttons (see [`dialog`]).
pub fn dialog_buttons<'a, M: Clone + 'a>(
    buttons: impl IntoIterator<Item = iced::widget::Button<'a, M, iced::Element<'a, M>>>,
) -> iced::Element<'a, M> {
    iced::widget::container(
        iced::widget::Row::with_children(buttons.into_iter().map(iced::Widget::boxed))
            .spacing(STYLE.spacing),
    )
    .width(iced::Length::Fill)
    .align_x(iced::alignment::Horizontal::Right)
    .boxed()
}

/// Width of dialogs shown over a window (less when the window is narrower).
pub const DIALOG_WIDTH: f32 = 460.0;

/// The frame of a dialog shown over a window: [`DIALOG_WIDTH`] wide, so
/// its [`dialog_buttons`] row always has room.
pub fn dialog<'a, M: 'a>(
    content: impl iced::widget::Widget<M> + 'a,
) -> iced::widget::Container<'a, iced::Element<'a, M>> {
    iced::widget::container(content.boxed())
        .padding(STYLE.padding)
        .width(iced::Length::Fill.max(DIALOG_WIDTH))
        .style(iced::widget::container::bordered_box)
}

/// `content` with `dialog`, if any, centered over it; the content cannot be
/// used while the dialog shows.
pub fn modal<'a, M: 'a>(
    content: impl iced::widget::Widget<M> + 'a,
    dialog: Option<iced::Element<'a, M>>,
) -> iced::Element<'a, M> {
    use iced::widget::{center, opaque, stack};
    match dialog {
        Some(dialog) => stack![
            content.boxed(),
            opaque(center(dialog).padding(STYLE.padding))
        ]
        .boxed(),
        None => content.boxed(),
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
    content: impl iced::widget::Widget<M> + 'a,
    text: impl Into<String>,
    position: iced::widget::tooltip::Position,
) -> iced::Element<'a, M> {
    use iced::widget::container;
    iced::widget::tooltip(
        content,
        container(small(text.into()))
            .padding(4)
            .style(container::bordered_box),
    )
    .position(position)
    .boxed()
}

/// `content`, with `reason` (why it is read-only) as its tooltip below it.
pub fn blocked<'a, M: 'a>(
    content: impl iced::widget::Widget<M> + 'a,
    reason: Option<&str>,
) -> iced::Element<'a, M> {
    match reason {
        Some(reason) => tooltip_at(content, reason, iced::widget::tooltip::Position::Bottom),
        None => content.boxed(),
    }
}

/// `content` with `text` as its tooltip above it.
pub fn with_tooltip<'a, M: 'a>(
    content: impl iced::widget::Widget<M> + 'a,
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
    .boxed()
}

/// A value that opens its in-place editor on a click: transparent, the
/// weak background on hover, a pointer cursor.
pub fn field<'a, M: Clone + 'a>(
    content: impl iced::widget::Widget<M> + 'a,
) -> iced::widget::Button<'a, M, iced::Element<'a, M>> {
    use iced::widget::button;
    button(content.boxed())
        .padding([1.0, 2.0])
        .style(|theme: &iced::Theme, status| {
            let palette = theme.palette();
            button::Style {
                background: matches!(status, button::Status::Hovered)
                    .then(|| palette.background.weak.color.into()),
                text_color: palette.background.base.text,
                border: iced::border::rounded(4),
                ..button::Style::default()
            }
        })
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
        return iced::widget::Void.boxed();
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
    // Shrink: as wide as the text, at most the space left.
    with_tooltip(container(pill).width(Length::Fit).clip(true), names)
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
pub(crate) mod tests {
    use super::*;

    #[test]
    fn ink_contrasts() {
        let dark = |s| ink(tt_core::model::Rgb::parse(s).unwrap()) == iced::Color::BLACK;
        assert!(dark("#ffffff") && dark("#ffeb3b") && dark("#8bc34a"));
        assert!(!dark("#000000") && !dark("#1565c0") && !dark("#7b1fa2"));
        assert!(dark("#808080"), "mid gray: black contrasts more");
    }

    /// Asserts that the `labels` of dialog buttons (their text bounds
    /// `found`) sit in one row, in this order, with the shared text size,
    /// the last button ending at `content_right`.
    pub(crate) fn assert_dialog_row(
        labels: &[&str],
        found: &[iced::Rectangle],
        content_right: f32,
    ) {
        for (label, b) in labels.iter().zip(found) {
            assert!(
                (b.height - line_height(STYLE.text_size)).abs() < 0.5,
                "{label}: dialog button text size, {b:?}"
            );
        }
        for pair in found.windows(2) {
            assert!(pair[0].x < pair[1].x, "{labels:?} in order: {found:?}");
            assert!(
                (pair[0].center_y() - pair[1].center_y()).abs() < 1.0,
                "{labels:?} in one row: {found:?}"
            );
        }
        // Cancel (or "Not now") first, so the action is rightmost.
        if let Some(i) = labels
            .iter()
            .position(|l| ["Cancel", "Not now"].contains(l))
        {
            assert_eq!(i, 0, "{labels:?}: Cancel first");
        }
        let last = found.last().unwrap();
        let right = last.x + last.width + DIALOG_BUTTON_PADDING.right;
        assert!(
            (right - content_right).abs() < 1.0,
            "{labels:?} end at {right}, content ends at {content_right}"
        );
    }

    #[test]
    fn dialog_buttons_are_not_squeezed() {
        use iced::widget::column;
        let window = iced::Size::new(600.0, 300.0);
        let mut ui = iced_test::Simulator::with_size(
            iced_settings(),
            window,
            modal::<()>(
                iced::widget::space()
                    .width(iced::Length::Fill)
                    .height(iced::Length::Fill),
                Some(
                    dialog(column![
                        body("Short?"),
                        dialog_buttons([
                            dialog_button("Cancel", None),
                            dialog_button("A wide first button", None),
                            dialog_button("Another wide button", None),
                        ]),
                    ])
                    .boxed(),
                ),
            ),
        );
        let question = ui.find("Short?").unwrap().bounds();
        let labels = ["Cancel", "A wide first button", "Another wide button"];
        let found: Vec<_> = labels
            .iter()
            .map(|l| ui.find(*l).unwrap().bounds())
            .collect();
        // The dialog is centered; its content spans DIALOG_WIDTH less padding.
        assert_dialog_row(
            &labels,
            &found,
            question.x + DIALOG_WIDTH - 2.0 * STYLE.padding,
        );
        assert!(found[1].width > question.width, "not squeezed: {found:?}");
    }

    #[test]
    fn long_names_stay_on_one_line() {
        let long = "Website relaunch for the northern region · Acme Corporation International";
        for color in [None, tt_core::model::Rgb::parse("#2da608")] {
            let mut ui = iced_test::Simulator::with_size(
                iced_settings(),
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
