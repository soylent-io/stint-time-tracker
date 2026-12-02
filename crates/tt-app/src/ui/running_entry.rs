//! The running entry: its names, description and elapsed time, Stop (now
//! or at a chosen end time), and Take a break / End break.

use iced::widget::{button, column, pick_list, row, text};
use iced::{Alignment, Element};
use jiff::Timestamp;
use tt_core::breaks;
use tt_core::model::{BreakType, TimeEntry};
use tt_core::timer;
use tt_core::worker::Command;

use super::style::{STYLE, body, small};
use super::time_input::{self, TimeInput};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// Stop now, or at the chosen end when one is set.
    Stop,
    /// Choose an end time (`true`) or go back to now.
    StopAt(bool),
    Time(time_input::Msg),
    /// Open the edit dialog (handled by the app).
    Edit,
    /// Take a break of this type now.
    TakeBreak(String),
    EndBreak,
}

/// "Stop at" input while the user picks an earlier end.
#[derive(Debug, Default)]
pub struct RunningView {
    pub stop_at: Option<TimeInput>,
}

/// "Project · Client · Activity", "No project", or the break's name.
pub fn title(entry: &TimeEntry) -> String {
    if entry.is_break() {
        return breaks::name(entry).to_owned();
    }
    let names = tt_core::edit::entry_names(entry, true);
    if names.is_empty() {
        "No project".to_owned()
    } else {
        names
    }
}

impl RunningView {
    /// Drops a half-entered end (the running entry changed).
    pub fn reset(&mut self) {
        self.stop_at = None;
    }

    /// The chosen end, or why it is not allowed.
    fn end(&self, entry: &TimeEntry, now: Timestamp) -> Result<Option<Timestamp>, String> {
        let Some(input) = &self.stop_at else {
            return Ok(None);
        };
        let end = input.parse("end")?;
        timer::validate_stop(entry.start, end, now).map_err(|e| e.to_string())?;
        Ok(Some(end))
    }

    pub fn update(
        &mut self,
        msg: Msg,
        entry: Option<&TimeEntry>,
        now: Timestamp,
    ) -> Option<Command> {
        match msg {
            Msg::StopAt(on) => time_input::toggle(&mut self.stop_at, on, now),
            Msg::Time(m) => time_input::edit(&mut self.stop_at, m),
            Msg::Edit => {}
            Msg::TakeBreak(break_type) => {
                entry.filter(|e| !e.is_break())?;
                return Some(Command::TakeBreak {
                    break_type,
                    at: None,
                });
            }
            Msg::EndBreak => {
                entry.filter(|e| e.is_break())?;
                return Some(Command::EndBreak { at: None });
            }
            Msg::Stop => {
                let end = self.end(entry?, now).ok()?;
                self.reset();
                return Some(Command::Stop { end });
            }
        }
        None
    }
}

/// "End break" on a break (even with breaks off), else "Take a break" (a
/// pick list when there are several types); nothing without break types.
fn break_control<'a, M: Clone + 'static>(
    entry: &TimeEntry,
    types: &[BreakType],
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Option<Element<'a, M>> {
    if entry.is_break() {
        return Some(
            button(body("End break"))
                .on_press(wrap(Msg::EndBreak))
                .into(),
        );
    }
    if types.is_empty() {
        return None;
    }
    Some(match types {
        [only] => button(small("Take a break"))
            .on_press(wrap(Msg::TakeBreak(only.name.clone())))
            .into(),
        several => pick_list(several.to_vec(), None::<BreakType>, move |t| {
            wrap(Msg::TakeBreak(t.name))
        })
        .placeholder("Take a break…")
        .text_size(STYLE.small_text_size)
        .into(),
    })
}

pub fn view<'a, M: Clone + 'static>(
    state: &'a RunningView,
    entry: &'a TimeEntry,
    now: Timestamp,
    edit_blocked: Option<&str>,
    break_types: &[BreakType],
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let mut col = column![
        row![
            body(title(entry)),
            iced::widget::space::horizontal(),
            text(timer::format_elapsed(entry.start, now)).size(STYLE.title_size),
        ]
        .spacing(STYLE.spacing)
        .align_y(Alignment::Center),
    ]
    .spacing(STYLE.spacing / 2.0);
    if !entry.description.is_empty() {
        col = col.push(small(entry.description.as_str()));
    }
    let Some(input) = &state.stop_at else {
        return col
            .push(
                row![
                    button(body("Stop")).on_press(wrap(Msg::Stop)),
                    button(small("Stop at…")).on_press(wrap(Msg::StopAt(true))),
                ]
                .push(break_control(entry, break_types, wrap))
                .push(super::history::action(
                    "Edit",
                    edit_blocked,
                    wrap(Msg::Edit),
                ))
                .spacing(STYLE.spacing)
                .align_y(Alignment::Center),
            )
            .into();
    };
    let end = state.end(entry, now);
    col = col.push(time_input::view(input, "End", move |m| wrap(Msg::Time(m))));
    if let Err(problem) = &end {
        col = col.push(small(problem.clone()));
    }
    col.push(
        row![
            button(body("Stop")).on_press_maybe(end.is_ok().then(|| wrap(Msg::Stop))),
            button(small("Cancel")).on_press(wrap(Msg::StopAt(false))),
        ]
        .spacing(STYLE.spacing),
    )
    .into()
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;

    use super::*;

    fn at(h: u32, m: u32) -> Timestamp {
        format!("2026-11-02T{h:02}:{m:02}:00Z").parse().unwrap()
    }

    fn running() -> TimeEntry {
        let mut e = TimeEntry::started(at(9, 0));
        e.project = Some("Website".into());
        e.client = Some("Acme".into());
        e.description = "homepage".into();
        e
    }

    #[test]
    fn shows_names_and_elapsed() {
        let e = running();
        let state = RunningView::default();
        let now = at(10, 5) + SignedDuration::from_secs(3);
        let mut ui = iced_test::simulator(view(&state, &e, now, None, &[], |m| m));
        assert!(ui.find("Website · Acme").is_ok());
        assert!(ui.find("1:05:03").is_ok());
        assert!(ui.find("homepage").is_ok());
        assert_eq!(title(&TimeEntry::started(at(9, 0))), "No project");
    }

    #[test]
    fn stop_now() {
        let e = running();
        let mut state = RunningView::default();
        let mut ui = iced_test::simulator(view(&state, &e, at(17, 0), None, &[], |m| m));
        ui.click("Stop").unwrap();
        let msgs: Vec<Msg> = ui.into_messages().collect();
        assert_eq!(msgs, [Msg::Stop]);
        assert_eq!(
            state.update(Msg::Stop, Some(&e), at(17, 0)),
            Some(Command::Stop { end: None })
        );
        assert_eq!(
            state.update(Msg::Stop, None, at(17, 0)),
            None,
            "nothing running"
        );
    }

    #[test]
    fn stop_earlier_and_invalid_end() {
        let e = running();
        let mut state = RunningView::default();
        let now = at(18, 30);
        state.update(Msg::StopAt(true), Some(&e), now);
        assert_eq!(
            state.stop_at,
            Some(TimeInput::local(now)),
            "Stop at starts at now"
        );
        state.stop_at = Some(TimeInput::local(at(17, 0)));
        assert_eq!(
            state.update(Msg::Stop, Some(&e), now),
            Some(Command::Stop {
                end: Some(at(17, 0))
            })
        );
        assert_eq!(state.stop_at, None, "input closed after stopping");
        // End before the start: Stop disabled with the reason.
        state.stop_at = Some(TimeInput::local(at(8, 0)));
        assert_eq!(state.update(Msg::Stop, Some(&e), now), None);
        {
            let mut ui = iced_test::simulator(view(&state, &e, now, None, &[], |m| m));
            assert!(ui.find("The end must be after the start.").is_ok());
        }
        state.update(Msg::StopAt(false), Some(&e), now);
        assert_eq!(state.stop_at, None, "Cancel");
    }

    use crate::tray::break_type;

    #[test]
    fn break_controls_for_zero_one_and_two_types() {
        let e = running();
        let mut state = RunningView::default();
        let now = at(12, 30);
        {
            let mut ui = iced_test::simulator(view(&state, &e, now, None, &[], |m| m));
            assert!(ui.find("Take a break").is_err(), "no types: no control");
        }
        let lunch = break_type("Lunch", 30);
        {
            let one = [lunch.clone()];
            let mut ui = iced_test::simulator(view(&state, &e, now, None, &one, |m| m));
            ui.click("Take a break").unwrap();
            let msgs: Vec<Msg> = ui.into_messages().collect();
            assert_eq!(msgs, [Msg::TakeBreak("Lunch".into())]);
        }
        {
            let two = [lunch, break_type("Coffee break", 15)];
            let mut ui = iced_test::simulator(view(&state, &e, now, None, &two, |m| m));
            // A pick list (its placeholder is not searchable), not a button.
            assert!(ui.click("Take a break").is_err());
            assert!(ui.find("Stop").is_ok());
        }
        assert_eq!(
            state.update(Msg::TakeBreak("Lunch".into()), Some(&e), now),
            Some(Command::TakeBreak {
                break_type: "Lunch".into(),
                at: None
            })
        );
        assert_eq!(state.update(Msg::EndBreak, Some(&e), now), None);
        // On break: the name, End break.
        let lunch_entry = breaks::entry("Lunch", at(12, 30), at(12, 30));
        let mut ui = iced_test::simulator(view(
            &state,
            &lunch_entry,
            at(12, 45),
            None,
            &[break_type("Lunch", 30)],
            |m| m,
        ));
        assert!(ui.find("Lunch").is_ok());
        assert!(ui.find("0:15:00").is_ok());
        ui.click("End break").unwrap();
        let msgs: Vec<Msg> = ui.into_messages().collect();
        assert_eq!(msgs, [Msg::EndBreak]);
        assert_eq!(
            state.update(Msg::EndBreak, Some(&lunch_entry), at(12, 45)),
            Some(Command::EndBreak { at: None })
        );
    }
}
