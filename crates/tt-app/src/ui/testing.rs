//! Drives a user interface whose widget state outlives one view, which
//! `iced_test::Simulator` cannot.

use std::cell::Cell;

use iced::advanced::renderer::{Headless, Settings};
use iced::advanced::shell::{Bus, Waker};
use iced::{Event, Renderer, Theme, mouse};
use iced_test::futures::futures::executor::block_on;
use iced_test::runtime::user_interface::UserInterface;
use tt_core::os::Os;

thread_local! {
    static STYLE_OS: Cell<Os> = const { Cell::new(Os::current()) };
}

/// The OS whose [`Style`](super::style::Style) this test uses.
pub fn style_os() -> Os {
    STYLE_OS.get()
}

/// Uses the style of `os` for the rest of this test (its thread).
pub fn use_style(os: Os) {
    STYLE_OS.set(os);
}

pub fn headless_renderer() -> Renderer {
    let settings = Settings {
        font: iced::Font::new("Fira Sans"),
        ..Settings::default()
    };
    block_on(<Renderer as Headless>::new(settings, None)).unwrap()
}

/// Sends `events` with no pointer; returns the messages they caused.
pub fn send_events<'a, M: 'a>(
    ui: &mut UserInterface<'a, M, Theme, Renderer>,
    renderer: &mut Renderer,
    events: &[Event],
) -> Vec<M> {
    let mut bus = Bus::new();
    ui.update(
        &iced::window::Headless,
        &Waker::noop(),
        events,
        mouse::Cursor::Unavailable,
        renderer,
        &mut bus,
    );
    bus.into_iter().collect()
}
