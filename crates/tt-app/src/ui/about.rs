//! About window: version, license and third-party licenses.

use iced::widget::Widget as _;
use iced::widget::{column, text};
use iced::{Element, Size};

use super::APP_NAME;
use super::style::{
    LINE_GAP, STYLE, dialog_button, dialog_button_height, dialog_buttons, line_height,
};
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
    "auto-launch — MIT",
    "interprocess — 0BSD OR Apache-2.0",
];

/// Window width: the longest line plus margins.
const WIDTH: f32 = 300.0;
const LICENSES_HEADING: &str = "Third-party licenses";

/// The lines above the licenses, with their text sizes.
fn header() -> [(&'static str, f32); 3] {
    [
        (APP_NAME, STYLE.title_size),
        (VERSION_LABEL, STYLE.text_size),
        (COPYRIGHT, STYLE.small_text_size),
    ]
}

/// `close`: with a Close button (a screen has its back button).
pub fn window<'a>(close: bool) -> Element<'a, Message> {
    let licenses = THIRD_PARTY.iter().fold(
        column![text(LICENSES_HEADING).size(STYLE.text_size)].spacing(LINE_GAP),
        |col, line| col.push(text(*line).size(STYLE.small_text_size).boxed()),
    );
    let close = close.then(|| {
        dialog_buttons([dialog_button(
            "Close",
            Some(Message::CloseKind(crate::app::WindowKind::About)),
        )])
    });
    let lines = header().map(|(line, size)| text(line).size(size).boxed());
    iced::widget::container(
        column(lines)
            .push(licenses.boxed())
            .push(close.boxed())
            .spacing(STYLE.spacing),
    )
    .padding(STYLE.padding)
    .boxed()
}

/// Window size that fits [`window`]'s content: the header lines, the
/// licenses and Close, the spacing between them, plus margins.
pub fn size() -> Size {
    let licenses = line_height(STYLE.text_size)
        + THIRD_PARTY
            .iter()
            .map(|_| LINE_GAP + line_height(STYLE.small_text_size))
            .sum::<f32>();
    let mut rows = header()
        .map(|(_, size)| line_height(size))
        .into_iter()
        .chain([licenses, dialog_button_height()]);
    let first = rows.next().unwrap_or_default();
    // Each row after the first adds the spacing above it.
    let height = first + rows.map(|r| STYLE.spacing + r).sum::<f32>();
    Size::new(WIDTH, (height + 2.0 * STYLE.padding).ceil())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_fits_its_content() {
        let size = size();
        let mut ui =
            iced_test::Simulator::with_size(crate::ui::style::iced_settings(), size, window(true));
        let close = ui.find("Close").unwrap().bounds();
        let pad = crate::ui::style::DIALOG_BUTTON_PADDING;
        let below = size.height - (close.y + close.height + pad.bottom);
        assert!(
            (below - STYLE.padding).abs() < 1.0,
            "Close ends one margin above the bottom, got {below}"
        );
        crate::ui::style::tests::assert_dialog_row(
            &["Close"],
            &[close],
            size.width - STYLE.padding,
        );
        for line in [APP_NAME, VERSION_LABEL, COPYRIGHT]
            .into_iter()
            .chain(THIRD_PARTY.iter().copied())
        {
            let bounds = ui.find(line).unwrap().bounds();
            assert!(bounds.height < 1.5 * STYLE.title_size, "{line} on one line");
        }
    }
}
