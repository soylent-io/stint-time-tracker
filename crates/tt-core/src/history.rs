//! History of finished entries: grouped by the local day of their end, day
//! totals split at midnight, loaded in 14-day pages.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ToSpan};

use crate::model::{AccountId, TimeEntry};
use crate::provider::DateRange;

/// Days per page.
pub const PAGE_DAYS: i64 = 14;
/// Paging stops after this many empty pages in a row.
pub const EMPTY_PAGES_AT_END: usize = 3;
/// Rows (entries and day headers) kept loaded; beyond it the oldest pages
/// are dropped once the user scrolls back to the top.
pub const ROW_CAP: usize = 1_000;

/// The local day of `t`.
pub fn local_date(t: Timestamp, tz: &TimeZone) -> Date {
    t.to_zoned_datetime(tz.clone()).date()
}

/// The first instant of `d` in `tz` (after a DST gap at midnight, the
/// first instant that exists).
pub fn start_of_day(d: Date, tz: &TimeZone) -> Timestamp {
    d.to_zoned_datetime(tz.clone())
        .and_then(|z| z.start_of_day())
        .map_or(Timestamp::MIN, |z| z.timestamp())
}

/// The first instant after `d` in `tz`.
fn end_of_day(d: Date, tz: &TimeZone) -> Timestamp {
    d.tomorrow()
        .map_or(Timestamp::MAX, |next| start_of_day(next, tz))
}

/// The newest `pages` pages: from the first day of the oldest page to the
/// end of today.
pub fn page_range(pages: usize, now: Timestamp, tz: &TimeZone) -> DateRange {
    let today = local_date(now, tz);
    DateRange::new(
        start_of_day(first_day(pages, today), tz),
        end_of_day(today, tz),
    )
}

/// The first day of the oldest of `pages` pages.
pub fn first_day(pages: usize, today: Date) -> Date {
    let pages = i64::try_from(pages.max(1)).unwrap_or(i64::MAX / PAGE_DAYS);
    today
        .checked_sub((PAGE_DAYS * pages - 1).days())
        .unwrap_or(Date::MIN)
}

/// The page (0 = newest) of `date`.
fn page_of(date: Date, today: Date) -> usize {
    let days = (today - date).get_days().max(0);
    usize::try_from(i64::from(days) / PAGE_DAYS).unwrap_or(usize::MAX)
}

/// Work and break time, summed separately.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    pub work: SignedDuration,
    pub breaks: SignedDuration,
}

impl Totals {
    /// Adds `time` spent on `entry`.
    fn add(&mut self, entry: &TimeEntry, time: SignedDuration) {
        if entry.is_break() {
            self.breaks += time;
        } else {
            self.work += time;
        }
    }

    /// Today's totals so far: these plus the `running` entry's time since
    /// the start of `today` (none if it starts after `now`, e.g. once the
    /// clock was set back).
    #[must_use]
    pub fn with_running(
        mut self,
        running: &TimeEntry,
        now: Timestamp,
        today: Date,
        tz: &TimeZone,
    ) -> Self {
        let from = running.start.max(start_of_day(today, tz));
        // Whole seconds from its start, to step together with its elapsed time.
        let elapsed = |at: Timestamp| at.duration_since(running.start).as_secs();
        let secs = (elapsed(now) - elapsed(from)).max(0);
        self.add(running, SignedDuration::from_secs(secs));
        self
    }
}

/// A day header with the entries that ended that day, newest first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Day<'a> {
    pub date: Date,
    /// Time inside this day (entries split at midnight).
    pub totals: Totals,
    pub entries: Vec<&'a TimeEntry>,
}

/// Groups finished entries, given newest end first, by the local day of
/// their end, newest day first. Every day an entry covers gets a header,
/// also one where no entry ends (the start day of an overnight entry), but
/// none before `first` (the oldest loaded day). Totals count only each
/// entry's time inside the day; work and break time are summed separately.
///
/// The `running` entry is listed under no day, but the days it covers up to
/// `today` get headers too, and those before `today` count its time. Its
/// time today grows with the clock: see [`Totals::with_running`].
pub fn days<'a>(
    entries: &'a [TimeEntry],
    running: Option<&'a TimeEntry>,
    tz: &TimeZone,
    first: Date,
    today: Date,
) -> Vec<Day<'a>> {
    let mut days: std::collections::BTreeMap<Date, Day<'a>> = std::collections::BTreeMap::new();
    let finished = entries.iter().filter_map(|e| Some((e, e.end?)));
    // Up to the start of today: a header for today, but no time.
    let running = running.map(|e| (e, start_of_day(today, tz)));
    for (entry, end) in finished.chain(running) {
        let end_date = local_date(end, tz);
        let start_date = local_date(entry.start, tz);
        let mut date = start_date.max(first).min(end_date);
        loop {
            let day = days.entry(date).or_insert_with(|| Day {
                date,
                totals: Totals::default(),
                entries: Vec::new(),
            });
            // Day bounds only for an entry that crosses midnight.
            let (from, to) = if start_date == end_date {
                (entry.start, end)
            } else {
                (
                    entry.start.max(start_of_day(date, tz)),
                    end.min(end_of_day(date, tz)),
                )
            };
            if to > from {
                day.totals.add(entry, to.duration_since(from));
            }
            if date >= end_date {
                if entry.end.is_some() {
                    day.entries.push(entry);
                }
                break;
            }
            let Ok(next) = date.tomorrow() else { break };
            date = next;
        }
    }
    days.into_values().rev().collect()
}

/// How many days after its start an entry ends (0 = same local day).
pub fn days_spanned(entry: &TimeEntry, tz: &TimeZone) -> i32 {
    entry.end.map_or(0, |end| {
        (local_date(end, tz) - local_date(entry.start, tz)).get_days()
    })
}

/// Rows (a header per day plus its entries) on each of the `pages` pages.
pub fn rows_per_page(days: &[Day<'_>], pages: usize, today: Date) -> Vec<usize> {
    let mut rows = vec![0; pages.max(1)];
    for day in days {
        if let Some(n) = rows.get_mut(page_of(day.date, today)) {
            *n += day.entries.len() + 1;
        }
    }
    rows
}

/// The most pages (at least 1) whose rows fit in `cap`.
pub fn pages_within_cap(rows_per_page: &[usize], cap: usize) -> usize {
    let mut total = 0;
    rows_per_page
        .iter()
        .take_while(|rows| {
            total += **rows;
            total <= cap
        })
        .count()
        .max(1)
}

/// The oldest of `days` with time tracked, for [`end_reached`]. A header for
/// `today` without entries (only the running one) does not count.
pub fn oldest_day(days: &[Day<'_>], today: Date) -> Option<Date> {
    days.last()
        .filter(|d| d.date != today || !d.entries.is_empty())
        .map(|d| d.date)
}

/// Whether the oldest [`EMPTY_PAGES_AT_END`] of the `pages` loaded pages
/// are empty, given the [`oldest_day`]: nothing older to load.
pub fn end_reached(oldest: Option<Date>, pages: usize, today: Date) -> bool {
    oldest.map_or(pages >= EMPTY_PAGES_AT_END, |d| {
        page_of(d, today) + EMPTY_PAGES_AT_END < pages
    })
}

/// What a row shows about the entry's sync with the current provider.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SyncMark {
    /// Local-only mode: nothing to show.
    None,
    Synced,
    /// Pending, failed (with the error), outdated or never sent.
    NotSynced {
        error: Option<String>,
    },
}

pub fn sync_mark(entry: &TimeEntry, current: Option<AccountId>) -> SyncMark {
    let Some(account) = current else {
        return SyncMark::None;
    };
    match entry.target(account).map(|t| &t.state) {
        Some(state) if state.is_synced() => SyncMark::Synced,
        state => SyncMark::NotSynced {
            error: state.and_then(|s| s.error()).map(str::to_owned),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn berlin() -> TimeZone {
        TimeZone::get("Europe/Berlin").unwrap()
    }

    /// `2026-11-dd hh:mm` in UTC.
    fn t(day: i8, h: i8, m: i8) -> Timestamp {
        jiff::civil::date(2026, 11, day)
            .at(h, m, 0, 0)
            .to_zoned_datetime(TimeZone::UTC)
            .unwrap()
            .timestamp()
    }

    use crate::store::tests::finished as entry;
    use crate::timer::format_hms;

    /// The days of `entries`, with nothing running.
    fn grouped<'a>(entries: &'a [TimeEntry], tz: &TimeZone, first: Date) -> Vec<Day<'a>> {
        days(entries, None, tz, first, jiff::civil::date(2026, 11, 30))
    }

    #[test]
    fn groups_by_end_day_with_totals() {
        let tz = TimeZone::UTC;
        let entries = [
            entry(t(2, 13, 0), t(2, 15, 0)),
            entry(t(2, 9, 30), t(2, 11, 0)),
            entry(t(1, 9, 0), t(1, 10, 0)),
        ];
        let days = grouped(&entries, &tz, Date::MIN);
        assert_eq!(days.len(), 2);
        assert_eq!(days[0].date, jiff::civil::date(2026, 11, 2));
        assert_eq!(days[0].entries.len(), 2);
        assert_eq!(format_hms(days[0].totals.work), "03:30:00");
        assert_eq!(format_hms(days[1].totals.work), "01:00:00");
        assert_eq!(rows_per_page(&days, 1, jiff::civil::date(2026, 11, 2)), [5]);
    }

    #[test]
    fn day_with_lunch_sums_work_and_breaks_separately() {
        let tz = TimeZone::UTC;
        let mut lunch = entry(t(2, 12, 30), t(2, 13, 5));
        lunch.kind = crate::model::EntryKind::Break {
            break_type: Some("Lunch".into()),
        };
        let entries = [
            entry(t(2, 13, 5), t(2, 17, 0)),
            lunch,
            entry(t(2, 9, 0), t(2, 12, 30)),
        ];
        let days = grouped(&entries, &tz, Date::MIN);
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].entries.len(), 3);
        assert_eq!(format_hms(days[0].totals.work), "07:25:00");
        assert_eq!(format_hms(days[0].totals.breaks), "00:35:00");
    }

    #[test]
    fn overnight_entry_splits_totals() {
        let tz = TimeZone::UTC;
        let entries = [
            entry(t(2, 8, 0), t(2, 9, 0)),
            entry(t(1, 23, 30), t(2, 1, 15)),
            entry(t(1, 10, 0), t(1, 11, 0)),
        ];
        let days = grouped(&entries, &tz, Date::MIN);
        assert_eq!(days[0].entries.len(), 2, "listed under the end day");
        assert_eq!(format_hms(days[0].totals.work), "02:15:00");
        assert_eq!(format_hms(days[1].totals.work), "01:30:00");
        assert_eq!(days_spanned(&entries[1], &tz), 1);
        assert_eq!(days_spanned(&entries[0], &tz), 0);
    }

    /// Dates and totals per day, newest first; rows as their count.
    fn summary(days: &[Day<'_>]) -> Vec<(i8, usize, String, String)> {
        days.iter()
            .map(|d| {
                (
                    d.date.day(),
                    d.entries.len(),
                    format_hms(d.totals.work),
                    format_hms(d.totals.breaks),
                )
            })
            .collect()
    }

    fn s(v: &str) -> String {
        v.to_owned()
    }

    #[test]
    fn overnight_entry_alone_gets_its_start_day() {
        let entries = [entry(t(1, 22, 0), t(2, 1, 0))];
        assert_eq!(
            summary(&grouped(&entries, &TimeZone::UTC, Date::MIN)),
            [
                (2, 1, s("01:00:00"), s("00:00:00")),
                (1, 0, s("02:00:00"), s("00:00:00")),
            ],
            "a header without rows for the start day"
        );
    }

    #[test]
    fn multi_day_entry_covers_every_day() {
        let entries = [
            entry(t(1, 20, 0), t(4, 2, 0)),
            entry(t(2, 9, 0), t(2, 10, 0)),
        ];
        assert_eq!(
            summary(&grouped(&entries, &TimeZone::UTC, Date::MIN)),
            [
                (4, 1, s("02:00:00"), s("00:00:00")),
                (3, 0, s("24:00:00"), s("00:00:00")),
                (2, 1, s("25:00:00"), s("00:00:00")),
                (1, 0, s("04:00:00"), s("00:00:00")),
            ]
        );
        assert_eq!(
            summary(&grouped(
                &entries[..1],
                &TimeZone::UTC,
                jiff::civil::date(2026, 11, 3)
            )),
            [
                (4, 1, s("02:00:00"), s("00:00:00")),
                (3, 0, s("24:00:00"), s("00:00:00")),
            ],
            "no headers before the oldest loaded day"
        );
        assert_eq!(
            summary(&grouped(
                &entries[..1],
                &TimeZone::UTC,
                jiff::civil::date(2026, 11, 4)
            )),
            [(4, 1, s("02:00:00"), s("00:00:00"))],
            "only its time inside the oldest loaded day"
        );
    }

    #[test]
    fn break_across_midnight_counts_as_break_on_both_days() {
        let mut lunch = entry(t(1, 23, 0), t(2, 0, 30));
        lunch.kind = crate::model::EntryKind::Break {
            break_type: Some("Night".into()),
        };
        assert_eq!(
            summary(&grouped(&[lunch], &TimeZone::UTC, Date::MIN)),
            [
                (2, 1, s("00:00:00"), s("00:30:00")),
                (1, 0, s("00:00:00"), s("01:00:00")),
            ]
        );
    }

    /// The `running` entry's work time today, at `now`.
    fn time_today(running: &TimeEntry, now: Timestamp, today: Date) -> String {
        let totals = Totals::default().with_running(running, now, today, &TimeZone::UTC);
        format_hms(totals.work)
    }

    #[test]
    fn running_entry_counts_in_every_day_it_covers() {
        let tz = TimeZone::UTC;
        let today = jiff::civil::date(2026, 11, 3);
        let entries = [entry(t(1, 9, 0), t(1, 10, 0))];
        let running = TimeEntry::started(t(1, 22, 0));
        assert_eq!(
            summary(&days(&entries, Some(&running), &tz, Date::MIN, today)),
            [
                (3, 0, s("00:00:00"), s("00:00:00")),
                (2, 0, s("24:00:00"), s("00:00:00")),
                (1, 1, s("03:00:00"), s("00:00:00")),
            ],
            "today's header without its time, which grows"
        );
        assert_eq!(
            time_today(&running, t(3, 1, 15), today),
            "01:15:00",
            "since midnight"
        );
    }

    #[test]
    fn running_entry_started_today() {
        let tz = TimeZone::UTC;
        let today = jiff::civil::date(2026, 11, 3);
        let running = TimeEntry::started(t(3, 9, 0));
        assert_eq!(
            summary(&days(&[], Some(&running), &tz, Date::MIN, today)),
            [(3, 0, s("00:00:00"), s("00:00:00"))]
        );
        assert_eq!(time_today(&running, t(3, 10, 30), today), "01:30:00");
        assert_eq!(
            time_today(&running, t(3, 8, 0), today),
            "00:00:00",
            "clock set back"
        );
    }

    #[test]
    fn running_total_steps_once_per_tick() {
        let tz = TimeZone::UTC;
        let today = jiff::civil::date(2026, 11, 3);
        let ms = SignedDuration::from_millis;
        let finished = Totals {
            work: ms(3_600_993),
            ..Totals::default()
        };
        // Ticks land a few ms late, by varying amounts.
        let steps = |start: Timestamp, first: Timestamp| {
            [(0, 5), (1, 9), (2, 6), (3, 5)].map(|(second, late)| {
                let now = first + SignedDuration::from_secs(second) + ms(late);
                finished
                    .with_running(&TimeEntry::started(start), now, today, &tz)
                    .work
                    .as_secs()
            })
        };
        let start = t(3, 9, 0);
        assert_eq!(steps(start, start), [3600, 3601, 3602, 3603]);
        // Since yesterday, at a fraction of a second.
        let start = t(2, 22, 0) + ms(993);
        let first = t(3, 1, 0) + ms(993);
        assert_eq!(steps(start, first), [7201, 7202, 7203, 7204]);
    }

    #[test]
    fn overnight_across_a_23_hour_dst_day() {
        let tz = berlin();
        // Berlin's clocks went forward on 2026-03-29: that day lasts 23 hours.
        let local = |d: i8, h: i8| {
            jiff::civil::date(2026, 3, d)
                .at(h, 0, 0, 0)
                .to_zoned_datetime(tz.clone())
                .unwrap()
                .timestamp()
        };
        let entries = [entry(local(28, 22), local(30, 1))];
        assert_eq!(
            summary(&grouped(&entries, &tz, Date::MIN)),
            [
                (30, 1, s("01:00:00"), s("00:00:00")),
                (29, 0, s("23:00:00"), s("00:00:00")),
                (28, 0, s("02:00:00"), s("00:00:00")),
            ]
        );
    }

    #[test]
    fn days_follow_the_time_zone() {
        // 23:30 UTC on Nov 1 is 00:30 on Nov 2 in Berlin.
        let entries = [entry(t(1, 22, 0), t(1, 23, 30))];
        assert_eq!(
            grouped(&entries, &TimeZone::UTC, Date::MIN)[0].date.day(),
            1
        );
        let berlin = grouped(&entries, &berlin(), Date::MIN);
        assert_eq!(berlin[0].date.day(), 2);
        assert_eq!(format_hms(berlin[0].totals.work), "00:30:00");
    }

    #[test]
    fn dst_change_day_has_25_hours() {
        let tz = berlin();
        // Berlin's clocks went back on 2026-10-25: that day lasts 25 hours.
        let start = start_of_day(jiff::civil::date(2026, 10, 25), &tz);
        let end = start_of_day(jiff::civil::date(2026, 10, 26), &tz);
        let entries = [entry(start, end - SignedDuration::from_secs(60))];
        let days = grouped(&entries, &tz, Date::MIN);
        assert_eq!(format_hms(days[0].totals.work), "24:59:00");
        assert_eq!(days_spanned(&entries[0], &tz), 0);
    }

    #[test]
    fn page_boundaries() {
        let tz = TimeZone::UTC;
        let now = t(30, 12, 0);
        let one = page_range(1, now, &tz);
        assert_eq!(
            (one.start, one.end),
            (t(17, 0, 0), t(30, 0, 0) + SignedDuration::from_hours(24))
        );
        let two = page_range(2, now, &tz);
        assert_eq!(two.start, t(3, 0, 0));
        assert_eq!(
            page_of(
                jiff::civil::date(2026, 11, 17),
                jiff::civil::date(2026, 11, 30)
            ),
            0
        );
        assert_eq!(
            page_of(
                jiff::civil::date(2026, 11, 16),
                jiff::civil::date(2026, 11, 30)
            ),
            1
        );
    }

    #[test]
    fn end_after_three_empty_pages() {
        let today = jiff::civil::date(2026, 11, 30);
        let recent = Some(jiff::civil::date(2026, 11, 29));
        assert!(!end_reached(recent, 1, today));
        assert!(!end_reached(recent, 3, today), "2 empty pages");
        assert!(end_reached(recent, 4, today));
        assert!(end_reached(None, 3, today));
        assert!(!end_reached(None, 2, today));
        // An entry on the oldest page keeps paging going.
        assert!(!end_reached(Some(jiff::civil::date(2026, 11, 1)), 3, today));
    }

    #[test]
    fn row_cap_keeps_the_newest_pages() {
        let tz = TimeZone::UTC;
        // Page 0: 2 entries on one day (3 rows); page 1: 1 entry (2 rows).
        let entries = [
            entry(t(29, 9, 0), t(29, 10, 0)),
            entry(t(29, 8, 0), t(29, 9, 0)),
            entry(t(10, 9, 0), t(10, 10, 0)),
        ];
        let rows = rows_per_page(
            &grouped(&entries, &tz, Date::MIN),
            3,
            jiff::civil::date(2026, 11, 30),
        );
        assert_eq!(rows, [3, 2, 0]);
        assert_eq!(pages_within_cap(&rows, 5), 3);
        assert_eq!(pages_within_cap(&rows, 4), 1);
        assert_eq!(pages_within_cap(&rows, 1), 1, "never below one page");
    }

    #[test]
    fn sync_marks() {
        use crate::model::{SyncMode, SyncState, SyncTarget};
        let account = AccountId::new();
        let mut e = entry(t(2, 9, 0), t(2, 10, 0));
        assert_eq!(sync_mark(&e, None), SyncMark::None);
        assert_eq!(
            sync_mark(&e, Some(account)),
            SyncMark::NotSynced { error: None }
        );
        let mut target = SyncTarget::new(account, SyncMode::Timer);
        target.state = SyncState::Synced;
        e.targets.push(target);
        assert_eq!(sync_mark(&e, Some(account)), SyncMark::Synced);
        for state in [
            SyncState::Pending,
            SyncState::Outdated,
            SyncState::PendingDelete,
        ] {
            e.targets[0].state = state;
            assert_eq!(
                sync_mark(&e, Some(account)),
                SyncMark::NotSynced { error: None }
            );
        }
        e.targets[0].state = SyncState::Failed {
            error: "locked".into(),
        };
        assert_eq!(
            sync_mark(&e, Some(account)),
            SyncMark::NotSynced {
                error: Some("locked".into())
            }
        );
    }
}
