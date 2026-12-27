//! Drives a user interface whose widget state outlives one view, which
//! `iced_test::Simulator` cannot.

use iced::advanced::renderer::{Headless, Settings};
use iced::advanced::shell::{Bus, Waker};
use iced::{Event, Renderer, Theme, mouse};
use iced_test::futures::futures::executor::block_on;
use iced_test::runtime::user_interface::UserInterface;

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
