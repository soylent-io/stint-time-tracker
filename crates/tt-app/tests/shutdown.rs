//! Quit flushes settings saved just before it.

use futures::StreamExt;
use tt_app::app::{App, Deps, Effect, Message};
use tt_core::settings::SettingsStore;
use tt_core::worker;

#[tokio::test]
async fn settings_saved_before_quit_persist() {
    let dir = tempfile::tempdir().unwrap();
    let store = SettingsStore::new(dir.path().join("settings.toml"));
    let deps = Deps::new(store.clone());
    let mut core = Box::pin(worker::run(deps.core.clone()));
    let mut app = App::new(deps);
    app.update(Message::Core(core.next().await.unwrap()));

    app.update(Message::StartAtLoginToggled(true));
    assert_eq!(app.update(Message::Quit), [Effect::StartQuitTimer]);

    // Drain the worker until it stops, feeding events back like iced does.
    let mut last = Vec::new();
    while let Some(event) = core.next().await {
        last = app.update(Message::Core(event));
    }
    assert_eq!(last, [Effect::Exit]);
    assert!(store.load().start_at_login);
}
