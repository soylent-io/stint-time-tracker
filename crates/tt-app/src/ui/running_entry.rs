//! The running entry in the main window's top row: elapsed time, start,
//! names and description (click to edit); Stop (now or at a chosen end
//! time), and Take a break / End break.

use iced::widget::Widget as _;
use iced::widget::{column, container, row, text};
use iced::{Alignment, Element, Length, Padding};
use jiff::{SignedDuration, Timestamp};
use tt_core::breaks;
use tt_core::model::{BreakType, Rgb, TimeEntry};
use tt_core::timer::{self, format_hms};
use tt_core::worker::{AppState, Command};

use super::TimeFormat;
use super::inline_edit::{self, InlineEdit, Target};
use super::style::{self, STYLE, action_button, small};
use super::time_input::{self, TimeInput};

/// Widget id of the running entry's summary.
pub const SUMMARY_ID: &str = "running";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// Stop now, or at the chosen end when one is set.
    Stop,
    /// Choose an end time (`true`) or go back to now.
    StopAt(bool),
    Time(time_input::Msg),
    /// Take a break of this type now.
    TakeBreak(String),
    EndBreak,
    /// The in-place editor (handled by the app).
    Inline(inline_edit::Msg),
    /// Show why something is not possible (handled by the app).
    Explain(String),
}

/// "Stop at" input while the user picks an earlier end.
#[derive(Debug, Default)]
pub struct RunningView {
    pub stop_at: Option<TimeInput>,
}

/// "Client / Project · Activity", "No project", or the break's name.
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
            Msg::Inline(_) | Msg::Explain(_) => {}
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
        several => style::drop_down_sized(
            several.to_vec(),
            None::<BreakType>,
            move |t: BreakType| wrap(Msg::TakeBreak(t.name)),
            STYLE.small_text_size,
        )
        .placeholder("Take a break…")
        .width(Length::Fill)
        .boxed(),
    })
}

/// The elapsed time over `since` (when it started), opening `open` on a
/// click.
pub fn elapsed<'a, M: Clone + 'a>(
    elapsed: SignedDuration,
    since: String,
    open: Option<M>,
) -> Element<'a, M> {
    inline_edit::value(
        column![
            text(format_hms(elapsed)).size(STYLE.title_size),
            small(since),
        ],
        open,
    )
}

/// The middle of the top row: the start at the left, the names over the
/// description filling the rest; `compact`: one under the other.
pub fn layout<'a, M: 'a>(
    start: impl iced::widget::Widget<M> + 'a,
    names: impl iced::widget::Widget<M> + 'a,
    description: impl iced::widget::Widget<M> + 'a,
    compact: bool,
) -> Element<'a, M> {
    if compact {
        return column![start.boxed(), names.boxed(), description.boxed()]
            .width(Length::Fill)
            .boxed();
    }
    row![
        start.boxed(),
        column![names.boxed(), description.boxed()]
            .spacing(super::style::LINE_GAP)
            .width(Length::Fill),
    ]
    .spacing(STYLE.spacing)
    .align_y(Alignment::Center)
    .boxed()
}

/// The middle of the top row: elapsed time and start, names on one line
/// (on the project's `color`) and the description, each edited in place on
/// a click (the elapsed time and start open the start), unless
/// `edit_blocked` gives why not; the open editor's notice below them.
#[allow(clippy::too_many_arguments)]
pub fn summary<'a, M: Clone + 'static>(
    entry: &'a TimeEntry,
    now: Timestamp,
    time: TimeFormat,
    color: Option<Rgb>,
    edit_blocked: Option<&str>,
    editing: Option<&'a InlineEdit>,
    core: &AppState,
    compact: bool,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let inline = move |m| wrap(Msg::Inline(m));
    let open = edit_blocked.is_none().then_some(entry.id);
    let since = inline_edit::times_editor(
        entry.id,
        editing,
        &core.capabilities.sync_modes,
        now,
        inline,
    )
    .unwrap_or_else(|| {
        elapsed(
            now.duration_since(entry.start),
            format!("since {}", time.clock(entry.start)),
            open.map(|id| inline(inline_edit::Msg::Open(id, Target::Start))),
        )
    });
    let content = layout(
        since,
        inline_edit::names(
            &title(entry),
            color,
            STYLE.text_size,
            open,
            editing,
            Padding::ZERO,
            inline,
        ),
        inline_edit::description(
            &entry.description,
            open.filter(|_| !entry.is_break()),
            editing,
            inline,
        ),
        compact,
    );
    let content = style::blocked(content, edit_blocked, |reason| wrap(Msg::Explain(reason)));
    let col = column![content]
        .push(inline_edit::notice(entry.id, editing, core, now, time, inline).boxed())
        .spacing(STYLE.spacing / 2.0);
    let summary = container(col).id(SUMMARY_ID).width(Length::Fill);
    inline_edit::area(
        summary,
        editing.filter(|e| e.id == entry.id).map(|e| &e.dismissal),
    )
}

/// The right of the top row: Stop over "Stop at…" and the break control;
/// while an end is being chosen, Stop (at that end) over Cancel. Side by
/// side when `compact`.
pub fn actions<'a, M: Clone + 'static>(
    state: &RunningView,
    entry: &TimeEntry,
    now: Timestamp,
    break_types: &[BreakType],
    compact: bool,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let mut buttons = Vec::new();
    if state.stop_at.is_some() {
        let ok = state.end(entry, now).is_ok();
        buttons.push(action_button("Stop", ok.then(|| wrap(Msg::Stop))));
        buttons.push(action_button("Cancel", Some(wrap(Msg::StopAt(false)))));
    } else {
        buttons.push(action_button("Stop", Some(wrap(Msg::Stop))));
        buttons.push(action_button("Stop at…", Some(wrap(Msg::StopAt(true)))));
        buttons.extend(break_control(entry, break_types, wrap));
    }
    style::actions(buttons, compact)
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
        col = col.push(small(problem).boxed());
    }
    Some(col.boxed())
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
        // Leaked: lives as long as the test's widgets.
        let core: &'static AppState = Box::leak(Box::default());
        iced::widget::column![row![
            summary(e, now, H24, None, None, None, core, false, |m| m),
            actions(state, e, now, types, false, |m| m)
        ]]
        .push(stop_at(state, e, now, |m| m).boxed())
        .boxed()
    }

    #[test]
    fn shows_names_elapsed_and_start() {
        let e = running();
        let state = RunningView::default();
        let now = at(10, 5) + SignedDuration::from_secs(3);
        let tz = jiff::tz::TimeZone::system();
        let mut ui = iced_test::simulator(top(&state, &e, now, &[]));
        assert!(ui.find("Acme / Website").is_ok(), "client first");
        assert!(ui.find("01:05:03").is_ok());
        let since = format!("since {}", H24.clock_in(at(9, 0), &tz));
        assert!(ui.find(since.as_str()).is_ok());
        assert!(ui.find("homepage").is_ok());
        let open = |target| Msg::Inline(inline_edit::Msg::Open(e.id, target));
        let msgs = |label: &str| {
            let mut ui = iced_test::simulator(top(&state, &e, now, &[]));
            ui.click(label).unwrap();
            ui.into_messages().collect::<Vec<_>>()
        };
        assert_eq!(msgs("homepage"), [open(Target::Description)]);
        assert_eq!(msgs("Acme / Website"), [open(Target::Names)]);
        assert_eq!(
            msgs("01:05:03"),
            [open(Target::Start)],
            "elapsed opens the start"
        );
        assert_eq!(msgs(&since), [open(Target::Start)]);
        assert_eq!(title(&TimeEntry::started(at(9, 0))), "No project");
    }

    #[test]
    fn start_editor_in_place_without_end() {
        let e = running();
        let core = AppState::default();
        let edit = InlineEdit::open(1, e.clone(), Target::Start, &core);
        let mut ui = iced_test::simulator(summary(
            &e,
            at(10, 0),
            H24,
            None,
            None,
            Some(&edit),
            &core,
            false,
            |m| m,
        ));
        assert!(ui.find(Id::new(inline_edit::START_TIME_ID)).is_ok());
        assert!(
            ui.find(Id::new(inline_edit::END_TIME_ID)).is_err(),
            "no end while running"
        );
        assert!(ui.find("Acme / Website").is_ok(), "names stay");
    }

    #[test]
    fn blocked_edit_sends_nothing() {
        let e = running();
        let core = AppState::default();
        let mut ui = iced_test::simulator(summary(
            &e,
            at(10, 0),
            H24,
            None,
            Some("No"),
            None,
            &core,
            false,
            |m| m,
        ));
        ui.click(Id::new(SUMMARY_ID)).unwrap();
        ui.click("Acme / Website").unwrap();
        ui.click("homepage").unwrap();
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
        let mut ui = iced_test::simulator(style::actions(
            vec![
                action_button("Stop", Some(())),
                action_button("Stop at…", Some(())),
            ],
            false,
        ));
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
