//! Full-redraw time of the main window with the tiny-skia renderer (headless,
//! scale factor 2, including pixel readback). Manual measurement for
//! `docs/footprint.md`:
//!
//! `cargo test --release -p tt-app --test render_bench -- --ignored --nocapture`

use std::time::{Duration, Instant};

use iced::{Size, Theme};
use tt_app::app::{App, Deps, Message, WindowKind};
use tt_core::settings::SettingsStore;

#[test]
#[ignore = "manual benchmark"]
fn main_window_redraw_time() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::new(Deps::new(SettingsStore::new(
        dir.path().join("settings.toml"),
    )));
    let id = iced::window::Id::unique();
    app.update(Message::WindowOpened(WindowKind::Main, id));

    for (label, size) in [
        ("480x360 @2x", Size::new(480.0, 360.0)),
        ("1920x1080 @2x (4K)", Size::new(1920.0, 1080.0)),
    ] {
        let mut ui = iced_test::Simulator::with_size(iced::Settings::default(), size, app.view(id));
        let mut times: Vec<Duration> = (0..30)
            .map(|_| {
                let start = Instant::now();
                ui.snapshot(&Theme::Light).unwrap();
                start.elapsed()
            })
            .collect();
        times.sort();
        println!(
            "{label}: median {:.1} ms, max {:.1} ms",
            times[times.len() / 2].as_secs_f64() * 1e3,
            times[times.len() - 1].as_secs_f64() * 1e3
        );
    }
}
