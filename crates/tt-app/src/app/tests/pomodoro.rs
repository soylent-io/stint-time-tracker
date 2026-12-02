//! Pomodoro: controls, phase ends, tracking and the tray.

use jiff::{SignedDuration, Timestamp};
use tt_core::pomodoro::{BreakBehavior, PhaseKind};
use tt_platform::tray::ItemKind;

use super::tray::{Setup, last_menu, linux, pick, shown};
use super::*;
use crate::ui::pomodoro::Msg;

fn enable(s: &mut Setup) {
    s.app.update(Message::Pomodoro(Msg::Enabled(true)));
}

#[test]
fn off_until_enabled_then_start_opens_the_dialog_with_nothing_running() {
    let mut s = linux();
    let mut rx = with_core(&mut s.app);
    let main = open_kind(&mut s.app, WindowKind::Main);
    assert!(!find(&s.app, main, ui::pomodoro::START));
    assert!(!last_menu(&s).items[4].visible, "tray item hidden");

    enable(&mut s);
    assert!(s.app.settings().pomodoro.enabled);
    assert!(matches!(
        commands(&mut rx).as_slice(),
        [Command::SaveSettings(_)]
    ));
    assert_eq!(last_menu(&s).items[4].label, ui::pomodoro::START);
    assert!(find(&s.app, main, ui::pomodoro::START));

    pick(&mut s.app, "pomodoro-start");
    assert_eq!(s.app.dialog, Some(ui::MainDialog::Start));
    assert!(s.app.pomodoro.phase().is_none(), "nothing runs yet");
    // The dialog's Start Pomodoro starts the entry and the first phase.
    s.app
        .update(Message::StartForm(ui::start_form::Msg::StartPomodoro));
    assert!(matches!(next_command(&mut rx), Command::Start { .. }));
    assert_eq!(s.app.dialog, None);
    let phase = s.app.pomodoro.phase().unwrap();
    assert_eq!((phase.kind, phase.number), (PhaseKind::Work, 1));
}

#[test]
fn start_with_an_entry_counts_down_in_window_and_tray() {
    let mut s = linux();
    let _rx = with_core(&mut s.app);
    enable(&mut s);
    core_state(&mut s.app, running_since(Timestamp::now(), "Website"));
    pick(&mut s.app, "pomodoro-start");
    assert!(s.app.pomodoro.phase().is_some());
    assert_eq!(shown(&s.app).tooltip, "Work 1/4 — 25 min left");
    let item = &last_menu(&s).items[4];
    assert!(matches!(&item.kind, ItemKind::Submenu(c) if c.len() == 2));
    assert!(s.app.pomodoro.due().is_some(), "phase timer runs");
    let main = open_kind(&mut s.app, WindowKind::Main);
    assert!(find(&s.app, main, ui::pomodoro::SKIP));

    pick(&mut s.app, "pomodoro-stop");
    assert!(s.app.pomodoro.phase().is_none());
    assert_eq!(shown(&s.app).tooltip, "Website — 00:00");
}

#[test]
fn phase_end_notifies_and_pause_tracking_stops_the_entry() {
    let mut s = linux();
    let mut rx = with_core(&mut s.app);
    enable(&mut s);
    s.app.update(Message::Pomodoro(Msg::Behavior(
        BreakBehavior::PauseTracking,
    )));
    // The timer fires on time (a phase end found much later was slept
    // through and leaves tracking alone).
    let start = Timestamp::now() - SignedDuration::from_secs(25 * 60 + 10);
    core_state(&mut s.app, running_since(start, "Website"));
    s.app.pomodoro.start(start, &s.app.settings.pomodoro);
    commands(&mut rx);

    let effects = s.app.update(Message::PomodoroDue);
    assert_eq!(
        effects,
        [Effect::Notify {
            title: "Break — 5 min".into(),
            body: "Work 1/4 done.".into()
        }]
    );
    assert_eq!(
        next_command(&mut rx),
        Command::Stop {
            end: Some(start + SignedDuration::from_mins(25))
        }
    );
    assert_eq!(s.app.pomodoro.phase().unwrap().kind, PhaseKind::ShortBreak);
    // Nothing runs during the break: the tray still counts down.
    core_state(&mut s.app, AppState::default());
    assert!(s.app.status_tick().is_some());
    assert!(shown(&s.app).tooltip.starts_with("Break — "));
    // Not due again until the break ends.
    assert_eq!(s.app.update(Message::PomodoroDue), []);
}

#[test]
fn turning_pomodoro_off_stops_it() {
    let mut s = linux();
    let _rx = with_core(&mut s.app);
    enable(&mut s);
    core_state(&mut s.app, running_since(Timestamp::now(), "Website"));
    pick(&mut s.app, "pomodoro-start");
    s.app.update(Message::Pomodoro(Msg::Enabled(false)));
    assert!(s.app.pomodoro.phase().is_none());
    assert!(!last_menu(&s).items[4].visible);
}
