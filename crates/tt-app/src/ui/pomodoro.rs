//! Pomodoro: the row under the main window's toolbar and the settings section.

use iced::widget::Widget as _;
use iced::widget::{Column, button, checkbox, column, row, space};
use iced::{Alignment, Element};
use jiff::Timestamp;
use tt_core::pomodoro::{BreakBehavior, Phase, PhaseKind, PomodoroSettings};

use super::settings::{Minutes, minute_choices};
use super::style::{STYLE, body, drop_down, labeled, small, title};
use crate::status;

pub const START: &str = "Start Pomodoro";
pub const SKIP: &str = "Skip";
pub const STOP: &str = "Stop Pomodoro";
pub const ENABLE: &str = "Use Pomodoro";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Msg {
    /// Start a work phase (with nothing running: open the Start view).
    Start,
    Skip,
    Stop,
    Enabled(bool),
    Minutes(PhaseKind, u32),
    Every(u32),
    Behavior(BreakBehavior),
}

/// "Start Pomodoro", or "Work 1/4 — 12:20" with Skip and Stop Pomodoro.
pub fn view<'a, M: Clone + 'a>(
    phase: Option<&Phase>,
    every: u32,
    now: Timestamp,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let Some(phase) = phase else {
        return row![button(small(START)).on_press(wrap(Msg::Start))].boxed();
    };
    let mut status = format!(
        "{} — {}",
        phase.label(every),
        status::remaining(phase.remaining(now), true)
    );
    if phase.frozen.is_some() {
        status.push_str(" (paused while away)");
    }
    row![
        body(status),
        space::horizontal(),
        button(small(SKIP)).on_press(wrap(Msg::Skip)),
        button(small(STOP)).on_press(wrap(Msg::Stop)),
    ]
    .spacing(STYLE.spacing)
    .align_y(Alignment::Center)
    .boxed()
}

const DURATIONS: [u32; 13] = [1, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 60, 90];

/// "Every 4 work phases".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Every(pub u32);

impl std::fmt::Display for Every {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            1 => f.write_str("Every work phase"),
            n => write!(f, "Every {n} work phases"),
        }
    }
}

/// The Pomodoro settings; `breaks` = "record as break" is possible.
pub fn settings<'a, M: Clone + 'a>(
    s: &PomodoroSettings,
    breaks: bool,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let mut col: Column<iced::Element<'a, M>> = column![
        title("Pomodoro"),
        checkbox(s.enabled)
            .label(ENABLE)
            .on_toggle(move |on| wrap(Msg::Enabled(on)))
            .text_size(STYLE.text_size),
    ]
    .spacing(STYLE.spacing);
    if !s.enabled {
        return col.boxed();
    }
    for (label, kind) in [
        ("Work", PhaseKind::Work),
        ("Short break", PhaseKind::ShortBreak),
        ("Long break", PhaseKind::LongBreak),
    ] {
        let current = s.minutes(kind);
        col = col.push(
            labeled(
                label,
                drop_down(
                    minute_choices(&DURATIONS, current),
                    Some(Minutes(current)),
                    move |m| wrap(Msg::Minutes(kind, m.0)),
                ),
            )
            .boxed(),
        );
    }
    let every: Vec<Every> = tt_core::pomodoro::EVERY.map(Every).collect();
    col = col.push(
        labeled(
            "Long break interval",
            drop_down(every, Some(Every(s.every())), move |e| {
                wrap(Msg::Every(e.0))
            }),
        )
        .boxed(),
    );
    let behaviors: Vec<BreakBehavior> = BreakBehavior::ALL
        .into_iter()
        .filter(|b| breaks || *b != BreakBehavior::RecordAsBreak || *b == s.break_behavior)
        .collect();
    col = col.push(
        labeled(
            "During breaks",
            drop_down(behaviors, Some(s.break_behavior), move |b| {
                wrap(Msg::Behavior(b))
            }),
        )
        .boxed(),
    );
    col = col.push(
        small(match s.break_behavior {
            BreakBehavior::KeepTracking => "The running entry continues through breaks.",
            BreakBehavior::PauseTracking => {
                "The entry stops at each break and a copy starts after it. With Jibble, each \
             break is a clock-out and clock-in."
            }
            BreakBehavior::RecordAsBreak if breaks => "Breaks are recorded as provider breaks.",
            BreakBehavior::RecordAsBreak => {
                "Needs \"Use breaks\" and a provider with breaks; until then tracking continues."
            }
        })
        .boxed(),
    );
    col.boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(h: u32, m: u32, s: u32) -> Timestamp {
        format!("2026-11-02T{h:02}:{m:02}:{s:02}Z").parse().unwrap()
    }

    #[test]
    fn row_shows_start_or_the_phase_with_controls() {
        let mut ui = iced_test::simulator(view(None, 4, at(10, 0, 0), |m| m));
        ui.click(START).unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Msg::Start]);
        let phase = Phase {
            kind: PhaseKind::Work,
            number: 1,
            ends_at: at(10, 25, 0),
            frozen: None,
        };
        let mut ui = iced_test::simulator(view(Some(&phase), 4, at(10, 12, 40), |m| m));
        assert!(ui.find("Work 1/4 — 12:20").is_ok());
        ui.click(SKIP).unwrap();
        ui.click(STOP).unwrap();
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            [Msg::Skip, Msg::Stop]
        );
    }

    #[test]
    fn settings_hidden_until_enabled() {
        let s = PomodoroSettings::default();
        let mut ui = iced_test::simulator(settings(&s, false, |m| m));
        assert!(ui.find("Work").is_err());
        ui.click(ENABLE).unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Msg::Enabled(true)]);
        let on = PomodoroSettings { enabled: true, ..s };
        let mut ui = iced_test::simulator(settings(&on, false, |m| m));
        assert!(ui.find("During breaks").is_ok());
        assert!(ui.find("Long break interval").is_ok());
    }
}
