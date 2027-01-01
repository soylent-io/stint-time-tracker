//! Update window: the result of a check, the offer, and the progress of an
//! update.

use std::fmt::Write as _;

use iced::widget::{Widget as _, column, container, text};
use iced::{Element, Length, Size};
use tt_core::Notice;
use tt_core::update::Version;

use super::MENU_NAME;
use super::about::VERSION;
use super::style::{
    LINE_GAP, STYLE, dialog_button, dialog_button_height, dialog_buttons, line_height, small, title,
};
use crate::app::{Message, Update, WindowKind};

/// In the menus and Settings.
pub const CHECK: &str = "Check for Updates…";
pub const INSTALL: &str = "Install and restart";
pub const OPEN_PAGE: &str = "Open release page";
pub const LATER: &str = "Later";
pub const SKIP: &str = "Skip this version";
pub const CLOSE: &str = "Close";
pub const CANCEL: &str = "Cancel";
pub const KEEPS_RUNNING: &str = "The running entry keeps running while Stint restarts.";
pub const ENDS_POMODORO: &str = "The restart ends the Pomodoro cycle.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Msg {
    Install,
    OpenPage,
    Skip,
}

/// What the window shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Checking,
    UpToDate,
    /// The package was upgraded while the app runs.
    Replaced,
    Unavailable,
    CheckFailed(String),
    Offer(Update),
    /// With the percentage.
    Downloading(Update, u8),
    Installing(Version),
    OpenedImage,
    Failed(String),
}

impl Phase {
    /// An update is under way.
    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Downloading(..) | Self::Installing(_))
    }
}

fn available(version: Version) -> String {
    format!("{MENU_NAME} {version} is available")
}

/// The notification for a newer version. `in_menu`: the tray menu offers it.
pub fn notice(version: Version, in_menu: bool) -> Notice {
    let mut body = format!("You have {VERSION}.");
    if in_menu {
        let _ = write!(
            body,
            " Choose “Update to {version}…” in the {MENU_NAME} menu."
        );
    }
    Notice {
        title: available(version),
        body,
    }
}

/// The notification when the installer or the new version did not start.
pub fn not_started() -> Notice {
    Notice {
        title: "The update was not finished".to_owned(),
        body: format!("Start {MENU_NAME} again by hand. The log has the details."),
    }
}

const LINES_ID: &str = "update-lines";
const WIDTH: f32 = 440.0;
/// Room for lines of small text, as the longest message needs.
const LINES: u8 = 3;

/// Window size: the title, [`LINES`] and the buttons, the spacing between
/// them, plus margins.
pub fn size() -> Size {
    Size::new(
        WIDTH,
        (line_height(STYLE.title_size)
            + body_height()
            + dialog_button_height()
            + 2.0 * STYLE.spacing
            + 2.0 * STYLE.padding)
            .ceil(),
    )
}

fn body_height() -> f32 {
    f32::from(LINES) * (line_height(STYLE.small_text_size) + LINE_GAP)
}

/// `running`: an entry is running; `pomodoro`: a cycle is.
pub fn window(phase: &Phase, running: bool, pomodoro: bool) -> Element<'_, Message> {
    let button = |label, msg| dialog_button(label, Some(Message::Update(msg)));
    let leave = |label| dialog_button(label, Some(Message::CloseKind(WindowKind::Update)));
    let close = || vec![leave(CLOSE)];
    let (heading, lines, buttons) = match phase {
        Phase::Checking => ("Checking for updates…".to_owned(), vec![], close()),
        Phase::UpToDate => (
            format!("{MENU_NAME} is up to date"),
            vec![format!("{VERSION} is the newest version.")],
            close(),
        ),
        Phase::Replaced => (
            "A new version is installed".to_owned(),
            vec![format!("Quit {MENU_NAME} and start it again to use it.")],
            close(),
        ),
        Phase::CheckFailed(error) => (
            "Checking for updates failed".to_owned(),
            vec![error.clone()],
            close(),
        ),
        Phase::Unavailable => (
            "Updates are not available".to_owned(),
            vec![format!(
                "This copy was not installed by {MENU_NAME}'s installer, or was built without updates."
            )],
            close(),
        ),
        Phase::Offer(update) => {
            let version = update.offer.version;
            let (hints, act) = if update.kind.is_package() {
                let hint = "Download the new package from the release page.";
                ([Some(hint), None], button(OPEN_PAGE, Msg::OpenPage))
            } else {
                let hints = [
                    running.then_some(KEEPS_RUNNING),
                    pomodoro.then_some(ENDS_POMODORO),
                ];
                (hints, button(INSTALL, Msg::Install))
            };
            let mut lines = vec![format!("You have {VERSION}.")];
            lines.extend(hints.into_iter().flatten().map(str::to_owned));
            (
                available(version),
                lines,
                vec![button(SKIP, Msg::Skip), leave(LATER), act],
            )
        }
        Phase::Downloading(update, percent) => (
            format!("Downloading {MENU_NAME} {}", update.offer.version),
            vec![format!("{percent}%")],
            vec![leave(CANCEL)],
        ),
        Phase::Installing(version) => (
            format!("Installing {MENU_NAME} {version}"),
            vec![format!("{MENU_NAME} restarts in a moment.")],
            vec![],
        ),
        Phase::OpenedImage => (
            "Finish the update by hand".to_owned(),
            vec![format!(
                "{MENU_NAME} may not replace itself in its folder, so the disk image was opened. \
                 Quit {MENU_NAME}, then drag the new version onto Applications."
            )],
            close(),
        ),
        Phase::Failed(error) => ("The update failed".to_owned(), vec![error.clone()], close()),
    };
    let lines = lines
        .into_iter()
        .fold(column![].spacing(LINE_GAP), |col, line| {
            col.push(small(line).boxed())
        });
    container(
        column![
            title(heading).wrapping(text::Wrapping::None),
            container(container(lines).id(LINES_ID)).height(body_height()),
            dialog_buttons(buttons),
        ]
        .spacing(STYLE.spacing),
    )
    .padding(STYLE.padding)
    .width(Length::Fill)
    .boxed()
}

#[cfg(test)]
mod tests {
    use tt_core::update::{Artifact, Offer};
    use tt_platform::update::InstallKind;

    use super::*;

    #[test]
    fn every_phase_fits_the_window() {
        let version: Version = "26.12.10-rc10".parse().unwrap();
        let update = |kind| Update {
            offer: Offer {
                version,
                notes_url: String::new(),
                artifact: Artifact {
                    url: String::new(),
                    size: 1,
                    signature: String::new(),
                },
            },
            kind,
        };
        let size = size();
        for (phase, buttons) in [
            (Phase::Checking, &[CLOSE][..]),
            (Phase::UpToDate, &[CLOSE]),
            (Phase::Unavailable, &[CLOSE]),
            (Phase::Replaced, &[CLOSE]),
            (
                Phase::CheckFailed("The update server could not be reached".into()),
                &[CLOSE],
            ),
            (
                Phase::Offer(update(InstallKind::Msi)),
                &[SKIP, LATER, INSTALL],
            ),
            (
                Phase::Offer(update(InstallKind::Deb)),
                &[SKIP, LATER, OPEN_PAGE],
            ),
            (Phase::Downloading(update(InstallKind::Msi), 100), &[CANCEL]),
            (Phase::Installing(version), &[]),
            (Phase::OpenedImage, &[CLOSE]),
            (
                Phase::Failed(tt_core::update::fetch::UNVERIFIED.into()),
                &[CLOSE],
            ),
        ] {
            let content = window(&phase, true, true);
            let mut ui = iced_test::Simulator::with_size(
                super::super::style::iced_settings(),
                size,
                content,
            );
            let found: Vec<_> = buttons
                .iter()
                .map(|b| ui.find(*b).unwrap().bounds())
                .collect();
            if let Some(last) = found.last() {
                super::super::style::tests::assert_dialog_row(
                    buttons,
                    &found,
                    size.width - STYLE.padding,
                );
                let pad = super::super::style::DIALOG_BUTTON_PADDING;
                let below = size.height - (last.y + last.height + pad.bottom);
                assert!((below - STYLE.padding).abs() < 1.0, "{phase:?}: {below}");
            }
            let lines = ui.find(iced::widget::Id::new(LINES_ID)).unwrap().bounds();
            assert!(lines.height <= body_height(), "{phase:?}: {lines:?}");
        }
    }
}
