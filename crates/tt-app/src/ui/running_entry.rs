//! The running entry in the main window's top row: elapsed time, start,
//! names and description (click to edit); Stop (now or at a chosen end
//! time), and Take a break / End break.

use iced::widget::{column, container, pick_list, row, text};
use iced::{Alignment, Element, Length};
use jiff::Timestamp;
use tt_core::breaks;
use tt_core::model::{BreakType, Rgb, TimeEntry};
use tt_core::timer::{self, format_hms};
use tt_core::worker::Command;

use super::TimeFormat;
use super::inline_names::{self, InlineNames};
use super::style::{ACTION_WIDTH, STYLE, action_button, edit_surface, one_line, small};
use super::time_input::{self, TimeInput};

/// Widget id of the running entry's clickable summary.
pub const SUMMARY_ID: &str = "running";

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
    /// The inline client/project drop-down (handled by the app).
    Names(inline_names::Msg),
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
            Msg::Edit | Msg::Names(_) => {}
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
        return Some(action_button("End break", Some(wrap(Msg::EndBreak))));
    }
    Some(match types {
        [] => return None,
        [only] => action_button(
            "Take a break",
            Some(wrap(Msg::TakeBreak(only.name.clone()))),
        ),
        several => pick_list(several.to_vec(), None::<BreakType>, move |t| {
            wrap(Msg::TakeBreak(t.name))
        })
        .placeholder("Take a break…")
        .text_size(STYLE.small_text_size)
        .width(ACTION_WIDTH)
        .into(),
    })
}

/// The middle of the top row: elapsed time and start, names on one line
/// (on the project's `color`; click to change them inline) and the
/// description. A click elsewhere on it opens the edit dialog, unless
/// `edit_blocked` gives why not.
#[allow(clippy::too_many_arguments)]
pub fn summary<'a, M: Clone + 'static>(
    entry: &'a TimeEntry,
    now: Timestamp,
    time: TimeFormat,
    color: Option<Rgb>,
    edit_blocked: Option<&str>,
    editing: Option<&'a InlineNames>,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let names = inline_names::view(
        &title(entry),
        color,
        STYLE.text_size,
        (edit_blocked.is_none() && !entry.is_break()).then_some(entry.id),
        editing,
        move |m| wrap(Msg::Names(m)),
    );
    let content = row![
        column![
            text(format_hms(now.duration_since(entry.start))).size(STYLE.title_size),
            small(format!("since {}", time.clock(entry.start))),
        ],
        column![
            names,
            one_line(&entry.description, None, STYLE.small_text_size),
        ]
        .spacing(2)
        .width(Length::Fill),
    ]
    .spacing(STYLE.spacing)
    .align_y(Alignment::Center);
    let surface = edit_surface(
        content,
        editing.is_some_and(|e| e.id == entry.id),
        edit_blocked,
        wrap(Msg::Edit),
    );
    container(surface).id(SUMMARY_ID).width(Length::Fill).into()
}

/// The right of the top row: Stop over "Stop at…" and the break control;
/// while an end is being chosen, Stop (at that end) over Cancel.
pub fn actions<'a, M: Clone + 'static>(
    state: &RunningView,
    entry: &TimeEntry,
    now: Timestamp,
    break_types: &[BreakType],
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let col = if state.stop_at.is_some() {
        let ok = state.end(entry, now).is_ok();
        column![
            action_button("Stop", ok.then(|| wrap(Msg::Stop))),
            action_button("Cancel", Some(wrap(Msg::StopAt(false)))),
        ]
    } else {
        column![
            action_button("Stop", Some(wrap(Msg::Stop))),
            action_button("Stop at…", Some(wrap(Msg::StopAt(true)))),
        ]
        .push(break_control(entry, break_types, wrap))
    };
    col.spacing(STYLE.spacing / 2.0).into()
}

/// The end time input and why it is not allowed, while "Stop at…" is open.
pub fn stop_at<'a, M: Clone + 'static>(
    state: &'a RunningView,
    entry: &TimeEntry,
    now: Timestamp,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Option<Element<'a, M>> {
    let input = state.stop_at.as_ref()?;
    let mut col = column![time_input::view(input, "End", move |m| wrap(Msg::Time(m)))]
        .spacing(STYLE.spacing / 2.0);
    if let Err(problem) = state.end(entry, now) {
        col = col.push(small(problem));
    }
    Some(col.into())
}

#[cfg(test)]
mod tests {
    use iced::widget::Id;
    use jiff::SignedDuration;

    use super::*;
    use crate::tray::break_type;

    const H24: TimeFormat = TimeFormat { h24: true };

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

    /// The running entry's part of the top row, as the main window lays it out.
    fn top<'a>(
        state: &'a RunningView,
        e: &'a TimeEntry,
        now: Timestamp,
        types: &[BreakType],
    ) -> Element<'a, Msg> {
        iced::widget::column![row![
            summary(e, now, H24, None, None, None, |m| m),
            actions(state, e, now, types, |m| m)
        ]]
        .push(stop_at(state, e, now, |m| m))
        .into()
    }

    #[test]
    fn shows_names_elapsed_and_start() {
        let e = running();
        let state = RunningView::default();
        let now = at(10, 5) + SignedDuration::from_secs(3);
        let tz = jiff::tz::TimeZone::system();
        let mut ui = iced_test::simulator(top(&state, &e, now, &[]));
        assert!(ui.find("Website · Acme").is_ok());
        assert!(ui.find("01:05:03").is_ok());
        assert!(
            ui.find(format!("since {}", H24.clock_in(at(9, 0), &tz)))
                .is_ok()
        );
        assert!(ui.find("homepage").is_ok());
        ui.click("homepage").unwrap();
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            [Msg::Edit],
            "a click on it edits"
        );
        let mut ui = iced_test::simulator(top(&state, &e, now, &[]));
        ui.click("Website · Acme").unwrap();
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            [Msg::Names(inline_names::Msg::Open(e.id))],
            "the names label opens the drop-down instead"
        );
        assert_eq!(title(&TimeEntry::started(at(9, 0))), "No project");
    }

    #[test]
    fn blocked_edit_sends_nothing() {
        let e = running();
        let mut ui =
            iced_test::simulator(summary(&e, at(10, 0), H24, None, Some("No"), None, |m| m));
        ui.click(Id::new(SUMMARY_ID)).unwrap();
        ui.click("Website · Acme").unwrap();
        assert_eq!(ui.into_messages().count(), 0);
    }

    #[test]
    fn stop_now_and_buttons_of_equal_size() {
        let e = running();
        let mut state = RunningView::default();
        let mut ui = iced_test::simulator(top(&state, &e, at(17, 0), &[]));
        let stop = ui.find("Stop").unwrap().bounds();
        let stop_at = ui.find("Stop at…").unwrap().bounds();
        assert!(stop.y < stop_at.y, "Stop above Stop at…");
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
    fn action_buttons_share_one_width() {
        let mut ui = iced_test::simulator(iced::widget::column![
            action_button("Stop", Some(())),
            action_button("Stop at…", Some(())),
        ]);
        // The labels fill their buttons, so equal label boxes mean equal buttons.
        let a = ui.find("Stop").unwrap().bounds();
        let b = ui.find("Stop at…").unwrap().bounds();
        assert!(
            (a.width - b.width).abs() < 0.5 && a.width > 0.0,
            "{a:?} {b:?}"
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
            let mut ui = iced_test::simulator(top(&state, &e, now, &[]));
            assert!(ui.find("The end must be after the start.").is_ok());
            assert!(ui.find("Stop at…").is_err(), "Cancel instead");
            ui.click("Stop").unwrap();
            ui.click("Cancel").unwrap();
            let msgs: Vec<Msg> = ui.into_messages().collect();
            assert_eq!(msgs, [Msg::StopAt(false)], "Stop disabled");
        }
        state.update(Msg::StopAt(false), Some(&e), now);
        assert_eq!(state.stop_at, None, "Cancel");
    }

    #[test]
    fn break_controls_for_zero_one_and_two_types() {
        let e = running();
        let mut state = RunningView::default();
        let now = at(12, 30);
        {
            let mut ui = iced_test::simulator(top(&state, &e, now, &[]));
            assert!(ui.find("Take a break").is_err(), "no types: no control");
        }
        let lunch = break_type("Lunch", 30);
        {
            let one = [lunch.clone()];
            let mut ui = iced_test::simulator(top(&state, &e, now, &one));
            ui.click("Take a break").unwrap();
            let msgs: Vec<Msg> = ui.into_messages().collect();
            assert_eq!(msgs, [Msg::TakeBreak("Lunch".into())]);
        }
        {
            let two = [lunch, break_type("Coffee break", 15)];
            let mut ui = iced_test::simulator(top(&state, &e, now, &two));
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
        let types = [break_type("Lunch", 30)];
        let mut ui = iced_test::simulator(top(&state, &lunch_entry, at(12, 45), &types));
        assert!(ui.find("Lunch").is_ok());
        assert!(ui.find("00:15:00").is_ok());
        ui.click("End break").unwrap();
        let msgs: Vec<Msg> = ui.into_messages().collect();
        assert_eq!(msgs, [Msg::EndBreak]);
        assert_eq!(
            state.update(Msg::EndBreak, Some(&lunch_entry), at(12, 45)),
            Some(Command::EndBreak { at: None })
        );
    }
}
