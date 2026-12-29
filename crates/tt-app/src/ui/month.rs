//! Month window: the time tracked this month; with the experimental goal
//! also as full working days, and what today takes to get to full ones.

use iced::widget::{Widget as _, column, container, row, space};
use iced::{Element, Length, Size};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tt_core::month::{Summary, WorkDay};
use tt_core::timer::format_hms;
use tt_core::worker::AppState;

use super::style::{STYLE, body, line_height, small, title};

/// Name of the window, its tray item and its footer button.
pub const NAME: &str = "This month";
pub const TOTAL: &str = "Total";
pub const DAYS: &str = "Days with tracked time";
pub const GOAL: &str = "Today's goal";
pub const DONE: &str = "Today: done";
pub const LEFT: &str = "Today: left";
/// Only once the goal is passed.
pub const OVER: &str = "Today: over";

pub const LOADING: &str = "Loading this month's entries…";
pub const INCOMPLETE: &str = "Not all entries are loaded: the total may be too low.";

/// Fits [`INCOMPLETE`] and the longest line on one line each.
const WIDTH: f32 = 340.0;
/// Lines of numbers.
const LINES: u8 = 2;
/// More lines with the goal, counting [`OVER`].
const GOAL_LINES: u8 = 5;

fn full_days(work_day: WorkDay) -> String {
    format!("Full working days ({work_day})")
}

/// Why the numbers are not final, if they are not.
fn note(core: &AppState) -> Option<&'static str> {
    match &core.month {
        Some(month) if month.complete => None,
        Some(month) if !month.loading => Some(INCOMPLETE),
        _ => Some(LOADING),
    }
}

/// `goal`: the working day to plan with, if the goal is on.
pub fn window<'a, M: 'a>(core: &AppState, goal: Option<WorkDay>, now: Timestamp) -> Element<'a, M> {
    let entries = core.month.as_ref().map(|m| m.entries.as_slice());
    let summary = Summary::new(
        entries.unwrap_or_default(),
        core.running.as_ref(),
        now,
        &TimeZone::system(),
    );
    let line = |label: String, value: String| {
        row![body(label), space::horizontal(), body(value)]
            .width(Length::Fill)
            .boxed()
    };
    let mut lines = vec![
        line(TOTAL.to_owned(), format_hms(summary.work)),
        line(DAYS.to_owned(), summary.days.to_string()),
    ];
    if let Some(work_day) = goal {
        let plan = work_day.plan(&summary);
        lines.extend([
            line(full_days(work_day), plan.full.to_string()),
            line(GOAL.to_owned(), format_hms(plan.goal)),
            line(DONE.to_owned(), format_hms(plan.done)),
            line(LEFT.to_owned(), format_hms(plan.left)),
        ]);
        if plan.over.is_positive() {
            lines.push(line(OVER.to_owned(), format_hms(plan.over)));
        }
    }
    container(
        column![title(summary.month.strftime("%B %Y").to_string())]
            .extend(lines)
            .push(note(core).map(small).boxed())
            .spacing(STYLE.spacing),
    )
    .padding(STYLE.padding)
    .boxed()
}

/// Window size that fits [`window`]'s content (with or without the `goal`),
/// with room for the time over and the note.
pub fn size(goal: bool) -> Size {
    let lines = LINES + if goal { GOAL_LINES } else { 0 };
    let height = line_height(STYLE.title_size)
        + f32::from(lines) * (STYLE.spacing + line_height(STYLE.text_size))
        + STYLE.spacing
        + line_height(STYLE.small_text_size);
    Size::new(WIDTH, (height + 2.0 * STYLE.padding).ceil())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use jiff::SignedDuration;
    use tt_core::model::TimeEntry;
    use tt_core::worker::MonthEntries;

    use super::*;

    /// 14:00 local time on the 20th.
    fn now() -> Timestamp {
        at(20, 14)
    }

    fn at(day: i8, hour: i8) -> Timestamp {
        jiff::civil::date(2026, 11, day)
            .at(hour, 0, 0, 0)
            .to_zoned_datetime(TimeZone::system())
            .unwrap()
            .timestamp()
    }

    /// Five days of 8:30 (42:30 in all), nothing running.
    fn core() -> AppState {
        let entries = (9..14).rev().map(|day| {
            let mut e = TimeEntry::started(at(day, 9));
            e.end = Some(e.start + SignedDuration::from_mins(510));
            e
        });
        AppState {
            month: Some(MonthEntries {
                entries: Arc::new(entries.collect()),
                complete: true,
                loading: false,
            }),
            ..AppState::default()
        }
    }

    fn shows(core: &AppState, work_day: WorkDay, now: Timestamp, texts: &[&str]) {
        let mut ui = iced_test::Simulator::with_size(
            crate::ui::style::iced_settings(),
            size(true),
            window::<()>(core, Some(work_day), now),
        );
        for text in texts {
            assert!(ui.find(*text).is_ok(), "{text}");
        }
    }

    #[test]
    fn numbers_grow_while_an_entry_runs() {
        let mut core = core();
        let day = WorkDay::default();
        shows(
            &core,
            day,
            now(),
            &[
                "November 2026",
                "42:30:00",
                "5",
                "Full working days (8h)",
                "00:00:00",
                "05:30:00",
            ],
        );
        core.running = Some(TimeEntry::started(at(20, 13)));
        shows(
            &core,
            day,
            now(),
            &["43:30:00", "6", "5", "05:30:00", "01:00:00", "04:30:00"],
        );
        let later = now() + SignedDuration::from_secs(1);
        shows(
            &core,
            day,
            later,
            &["43:30:01", "05:30:00", "01:00:01", "04:29:59"],
        );
    }

    #[test]
    fn time_over_shows_once_the_goal_is_passed() {
        let mut core = core();
        core.running = Some(TimeEntry::started(at(20, 8)));
        let over = |now| {
            iced_test::simulator(window::<()>(&core, Some(WorkDay::default()), now))
                .find(OVER)
                .is_ok()
        };
        let reached = at(20, 13) + SignedDuration::from_mins(30);
        assert!(!over(reached), "exactly at the goal");
        assert!(over(reached + SignedDuration::from_secs(1)));
        shows(
            &core,
            WorkDay::default(),
            at(20, 14),
            &["48:30:00", "05:30:00", "06:00:00", "00:00:00", "00:30:00"],
        );
    }

    #[test]
    fn working_day_length_is_used() {
        shows(
            &core(),
            WorkDay(450),
            now(),
            &["Full working days (7h 30min)", "42:30:00", "10:00:00"],
        );
    }

    #[test]
    fn says_when_entries_may_be_missing() {
        let mut core = core();
        assert_eq!(note(&core), None);
        let month = core.month.as_mut().unwrap();
        month.complete = false;
        month.loading = true;
        assert_eq!(note(&core), Some(LOADING));
        core.month.as_mut().unwrap().loading = false;
        shows(&core, WorkDay::default(), now(), &[INCOMPLETE]);
        core.month = None;
        shows(&core, WorkDay::default(), now(), &[LOADING, "00:00:00"]);
    }

    #[test]
    fn without_the_goal_only_total_and_days() {
        let core = core();
        let mut ui = iced_test::Simulator::with_size(
            crate::ui::style::iced_settings(),
            size(false),
            window::<()>(&core, None, now()),
        );
        for text in ["November 2026", TOTAL, "42:30:00", DAYS, "5"] {
            assert!(ui.find(text).is_ok(), "{text}");
        }
        for text in [&*full_days(WorkDay::default()), GOAL, DONE, LEFT, OVER] {
            assert!(ui.find(text).is_err(), "{text}");
        }
    }

    #[test]
    fn window_fits_its_content() {
        let mut core = core();
        core.month.as_mut().unwrap().complete = false;
        // Eleven hours today, over the goal of 10:00.
        core.running = Some(TimeEntry::started(at(20, 3)));
        let day = WorkDay(450);
        let label = full_days(day);
        let goal = [&*label, GOAL, DONE, LEFT, OVER];
        for (work_day, more) in [(None, &[][..]), (Some(day), &goal[..])] {
            let size = size(work_day.is_some());
            let mut ui = iced_test::Simulator::with_size(
                crate::ui::style::iced_settings(),
                size,
                window::<()>(&core, work_day, now()),
            );
            for line in [TOTAL, DAYS, INCOMPLETE].iter().chain(more) {
                let bounds = ui.find(*line).unwrap().bounds();
                assert!(bounds.height < 1.5 * STYLE.title_size, "{line} on one line");
            }
            let note = ui.find(INCOMPLETE).unwrap().bounds();
            let below = size.height - (note.y + note.height);
            assert!((below - STYLE.padding).abs() < 1.0, "bottom margin {below}");
        }
    }
}
