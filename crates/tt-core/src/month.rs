//! Month summary: the work time of the current month, and how many full
//! working days it makes up.

use std::fmt;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::history::{self, local_date, start_of_day};
use crate::model::TimeEntry;

/// The first day of the month of `now`.
pub fn first_day(now: Timestamp, tz: &TimeZone) -> Date {
    local_date(now, tz).first_of_month()
}

/// The first instant of the month of `now`.
pub fn start(now: Timestamp, tz: &TimeZone) -> Timestamp {
    start_of_day(first_day(now, tz), tz)
}

/// Work time of one month (breaks are left out, as in the day totals).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    /// The first day of the month.
    pub month: Date,
    pub work: SignedDuration,
    /// The part of `work` since midnight.
    pub today: SignedDuration,
    /// Days of the month with work time.
    pub days: usize,
}

impl Summary {
    /// The month of `now` so far. `entries` are finished entries, newest end
    /// first, at least all that end in the month; the `running` entry counts
    /// up to `now`. Entries crossing the month's start count only their time
    /// inside the month, and days after today (entered ahead, or ahead of the
    /// clock after a change of time zone) do not count yet.
    pub fn new(
        entries: &[TimeEntry],
        running: Option<&TimeEntry>,
        now: Timestamp,
        tz: &TimeZone,
    ) -> Self {
        let today = local_date(now, tz);
        let month = today.first_of_month();
        let mut summary = Self {
            month,
            work: SignedDuration::ZERO,
            today: SignedDuration::ZERO,
            days: 0,
        };
        for day in history::days(entries, running, tz, month, today) {
            if day.date < month || day.date > today {
                continue;
            }
            let totals = match running {
                Some(entry) if day.date == today => day.totals.with_running(entry, now, today, tz),
                _ => day.totals,
            };
            if totals.work.is_positive() {
                summary.work += totals.work;
                summary.days += 1;
                if day.date == today {
                    summary.today = totals.work;
                }
            }
        }
        summary
    }
}

/// Length of a working day in minutes, at least 1 and at most 24 hours. In
/// the settings file it is in hours, e.g. `8` or `7.5`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkDay(pub u32);

impl Serialize for WorkDay {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let minutes = self.minutes();
        if minutes.is_multiple_of(60) {
            s.serialize_u32(minutes / 60)
        } else {
            s.serialize_f64(f64::from(minutes) / 60.0)
        }
    }
}

impl<'de> Deserialize<'de> for WorkDay {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let minutes = (f64::deserialize(d)? * 60.0).round();
        if !(f64::from(*Self::MINUTES.start())..=f64::from(*Self::MINUTES.end())).contains(&minutes)
        {
            return Err(D::Error::custom("a working day has up to 24 hours"));
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // checked above
        Ok(Self(minutes as u32))
    }
}

impl Default for WorkDay {
    fn default() -> Self {
        Self(8 * 60)
    }
}

impl WorkDay {
    pub const MINUTES: std::ops::RangeInclusive<u32> = 1..=24 * 60;

    pub fn minutes(self) -> u32 {
        self.0.clamp(*Self::MINUTES.start(), *Self::MINUTES.end())
    }

    /// The month's full working days and today's goal: a working day, less
    /// the time over or plus the time short before today. Which of the two it
    /// is, and how much, is told by the nearest whole number of working days,
    /// so more than half a day over or short counts the other way round.
    pub fn plan(self, month: &Summary) -> Plan {
        let day = i64::from(self.minutes()) * 60;
        // Whole seconds, as shown; the time before today does not grow, so
        // the goal stays put while an entry runs.
        let before = (month.work - month.today).as_secs().max(0);
        let done = month.today.as_secs().max(0);
        let rest = before % day;
        let goal = if rest * 2 > day {
            // Short of the next full day: that is missing too.
            day + (day - rest)
        } else {
            day - rest
        };
        Plan {
            full: (before + done) / day,
            goal: SignedDuration::from_secs(goal),
            done: SignedDuration::from_secs(done),
            left: SignedDuration::from_secs((goal - done).max(0)),
            over: SignedDuration::from_secs((done - goal).max(0)),
        }
    }
}

/// "8h", "7h 30min" or "45min".
impl fmt::Display for WorkDay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.minutes() / 60, self.minutes() % 60) {
            (0, m) => write!(f, "{m}min"),
            (h, 0) => write!(f, "{h}h"),
            (h, m) => write!(f, "{h}h {m}min"),
        }
    }
}

/// The month's work time as full working days, and today's part in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub full: i64,
    /// Work today that brings the month to full working days. Fixed from
    /// midnight to midnight.
    pub goal: SignedDuration,
    /// Work time today.
    pub done: SignedDuration,
    /// Time until the goal, zero once it is reached.
    pub left: SignedDuration,
    /// Time beyond the goal; it lowers tomorrow's.
    pub over: SignedDuration,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::EntryKind;
    use crate::store::tests::finished as entry;
    use crate::timer::format_hms;

    /// Local time in `tz` in 2026.
    fn local(tz: &TimeZone, month: i8, day: i8, h: i8, m: i8) -> Timestamp {
        jiff::civil::date(2026, month, day)
            .at(h, m, 0, 0)
            .to_zoned_datetime(tz.clone())
            .unwrap()
            .timestamp()
    }

    fn t(month: i8, day: i8, h: i8, m: i8) -> Timestamp {
        local(&TimeZone::UTC, month, day, h, m)
    }

    /// The month's work time and days with work, in UTC.
    fn sum(entries: &[TimeEntry], running: Option<&TimeEntry>, now: Timestamp) -> (String, usize) {
        let s = Summary::new(entries, running, now, &TimeZone::UTC);
        (format_hms(s.work), s.days)
    }

    fn total(s: &str, days: usize) -> (String, usize) {
        (s.to_owned(), days)
    }

    fn hms(h: i64, m: i64, s: i64) -> SignedDuration {
        SignedDuration::from_secs(h * 3600 + m * 60 + s)
    }

    #[test]
    fn empty_month() {
        let now = t(11, 15, 12, 0);
        assert_eq!(sum(&[], None, now), total("00:00:00", 0));
        assert_eq!(
            Summary::new(&[], None, now, &TimeZone::UTC).month,
            jiff::civil::date(2026, 11, 1)
        );
        let october = [entry(t(10, 30, 9, 0), t(10, 30, 17, 0))];
        assert_eq!(sum(&october, None, now), total("00:00:00", 0));
    }

    #[test]
    fn sums_every_day_of_the_month_once() {
        let entries = [
            entry(t(11, 20, 13, 0), t(11, 20, 17, 30)),
            entry(t(11, 20, 9, 0), t(11, 20, 12, 0)),
            entry(t(11, 2, 9, 0), t(11, 2, 10, 0)),
        ];
        assert_eq!(
            sum(&entries, None, t(11, 20, 18, 0)),
            total("08:30:00", 2),
            "two entries on one day are one day"
        );
    }

    #[test]
    fn first_and_last_day_belong_to_the_month() {
        let entries = [
            entry(t(12, 1, 0, 0), t(12, 1, 2, 0)),
            entry(t(11, 30, 22, 0), t(12, 1, 0, 0)),
            entry(t(11, 1, 0, 0), t(11, 1, 1, 0)),
            entry(t(10, 31, 20, 0), t(11, 1, 0, 0)),
        ];
        let november = &entries[1..];
        assert_eq!(sum(november, None, t(11, 1, 5, 0)), total("01:00:00", 1));
        assert_eq!(
            sum(november, None, t(11, 30, 23, 59)),
            total("03:00:00", 2),
            "the entry ending as the month starts is not in it"
        );
        assert_eq!(
            sum(&entries, None, t(12, 1, 3, 0)),
            total("02:00:00", 1),
            "a new month starts from zero"
        );
    }

    #[test]
    fn entry_crossing_the_months_start_counts_from_midnight() {
        let entries = [entry(t(10, 31, 22, 0), t(11, 1, 1, 30))];
        assert_eq!(sum(&entries, None, t(11, 5, 0, 0)), total("01:30:00", 1));
        assert_eq!(
            sum(&entries, None, t(10, 31, 23, 0)),
            total("02:00:00", 1),
            "and its first part in the month before"
        );
    }

    #[test]
    fn days_after_today_do_not_count_yet() {
        let entries = [
            entry(t(11, 5, 9, 0), t(11, 5, 10, 0)),
            entry(t(11, 3, 22, 0), t(11, 4, 2, 0)),
            entry(t(11, 2, 9, 0), t(11, 2, 17, 0)),
        ];
        let s = Summary::new(&entries, None, t(11, 3, 12, 0), &TimeZone::UTC);
        assert_eq!((format_hms(s.work), s.days), total("10:00:00", 2));
        assert_eq!(s.today, hms(2, 0, 0));
        assert_eq!(
            WorkDay::default().plan(&s).goal,
            hms(8, 0, 0),
            "from the time before today only"
        );
    }

    #[test]
    fn running_entry_grows() {
        let entries = [entry(t(11, 2, 9, 0), t(11, 2, 10, 0))];
        let running = TimeEntry::started(t(11, 3, 9, 0));
        let at = |now| sum(&entries, Some(&running), now);
        assert_eq!(at(t(11, 3, 9, 0)), total("01:00:00", 1));
        assert_eq!(at(t(11, 3, 10, 30)), total("02:30:00", 2));
        assert_eq!(
            at(t(11, 3, 10, 30) + SignedDuration::from_secs(1)),
            total("02:30:01", 2)
        );
        assert_eq!(
            at(t(11, 4, 1, 0)),
            total("17:00:00", 3),
            "past midnight: both days"
        );
    }

    #[test]
    fn running_across_the_months_start() {
        let running = TimeEntry::started(t(10, 31, 22, 0));
        assert_eq!(
            sum(&[], Some(&running), t(11, 1, 0, 0)),
            total("00:00:00", 0)
        );
        assert_eq!(
            sum(&[], Some(&running), t(11, 1, 1, 15)),
            total("01:15:00", 1)
        );
        assert_eq!(
            sum(&[], Some(&running), t(11, 2, 1, 0)),
            total("25:00:00", 2)
        );
    }

    #[test]
    fn breaks_are_left_out() {
        let mut lunch = entry(t(11, 3, 12, 0), t(11, 3, 12, 30));
        lunch.kind = EntryKind::Break {
            break_type: Some("Lunch".into()),
        };
        let entries = [lunch.clone(), entry(t(11, 2, 9, 0), t(11, 2, 10, 0))];
        assert_eq!(sum(&entries, None, t(11, 3, 13, 0)), total("01:00:00", 1));
        lunch.end = None;
        assert_eq!(
            sum(&entries[1..], Some(&lunch), t(11, 3, 13, 0)),
            total("01:00:00", 1),
            "a running break too"
        );
    }

    #[test]
    fn month_follows_the_time_zone() {
        let tz = TimeZone::get("Europe/Berlin").unwrap();
        // 23:30 UTC on Oct 31 is 00:30 on Nov 1 in Berlin.
        let now = t(10, 31, 23, 30);
        assert_eq!(first_day(now, &tz), jiff::civil::date(2026, 11, 1));
        assert_eq!(start(now, &tz), local(&tz, 11, 1, 0, 0));
        let entries = [entry(t(10, 31, 22, 0), t(10, 31, 23, 15))];
        let s = Summary::new(&entries, None, now, &tz);
        assert_eq!((format_hms(s.work), s.days), total("00:15:00", 1));
    }

    /// The plan of a month with this work time `before` today and `today`.
    fn plan(day: WorkDay, before: SignedDuration, today: SignedDuration) -> Plan {
        day.plan(&Summary {
            month: jiff::civil::date(2026, 11, 1),
            work: before + today,
            today,
            days: 0,
        })
    }

    #[test]
    fn time_over_before_today_lowers_the_goal() {
        let at = |today| plan(WorkDay::default(), hms(41, 20, 0), today);
        assert_eq!(
            at(hms(2, 10, 0)),
            Plan {
                full: 5,
                goal: hms(6, 40, 0),
                done: hms(2, 10, 0),
                left: hms(4, 30, 0),
                over: SignedDuration::ZERO,
            }
        );
        assert_eq!(at(hms(6, 39, 59)).left, hms(0, 0, 1));
        assert_eq!(at(hms(6, 39, 59)).full, 5);
        let reached = at(hms(6, 40, 0));
        assert_eq!((reached.full, reached.left), (6, SignedDuration::ZERO));
        assert_eq!(reached.over, SignedDuration::ZERO);
        assert_eq!(
            at(hms(7, 0, 0)),
            Plan {
                full: 6,
                goal: hms(6, 40, 0),
                done: hms(7, 0, 0),
                left: SignedDuration::ZERO,
                over: hms(0, 20, 0),
            },
            "the goal stays once it is reached"
        );
        let tomorrow = plan(WorkDay::default(), hms(48, 20, 0), SignedDuration::ZERO);
        assert_eq!(tomorrow.goal, hms(7, 40, 0), "less the time over");
    }

    #[test]
    fn time_short_before_today_raises_the_goal() {
        let at = |today| plan(WorkDay::default(), hms(39, 20, 0), today);
        let morning = at(SignedDuration::ZERO);
        assert_eq!((morning.full, morning.goal), (4, hms(8, 40, 0)));
        assert_eq!(morning.left, hms(8, 40, 0));
        // Passing a full day on the way does not reach the goal.
        let p = at(hms(0, 40, 0));
        assert_eq!((p.full, p.left), (5, hms(8, 0, 0)));
        let p = at(hms(8, 40, 0));
        assert_eq!((p.full, p.left), (6, SignedDuration::ZERO));
        // Worked past midnight: the day before is short of that time.
        let p = plan(WorkDay::default(), hms(7, 30, 0), hms(0, 30, 0));
        assert_eq!((p.goal, p.left), (hms(8, 30, 0), hms(8, 0, 0)));
    }

    #[test]
    fn half_a_day_decides_between_over_and_short() {
        let goal = |before| plan(WorkDay::default(), before, SignedDuration::ZERO).goal;
        assert_eq!(goal(hms(43, 59, 59)), hms(4, 0, 1));
        assert_eq!(goal(hms(44, 0, 0)), hms(4, 0, 0), "exactly half: over");
        assert_eq!(goal(hms(44, 0, 1)), hms(11, 59, 59));
    }

    #[test]
    fn goal_is_a_whole_day_after_full_days_and_in_an_empty_month() {
        for before in [hms(0, 0, 0), hms(40, 0, 0)] {
            let p = plan(WorkDay::default(), before, SignedDuration::ZERO);
            assert_eq!((p.goal, p.left), (hms(8, 0, 0), hms(8, 0, 0)));
        }
        assert_eq!(
            plan(WorkDay::default(), hms(40, 0, 0), SignedDuration::ZERO).full,
            5
        );
    }

    #[test]
    fn goal_does_not_flicker_with_fractions_of_a_second() {
        let before = SignedDuration::from_millis(1_700);
        for ms in [0, 200, 400, 900, 1_300] {
            let p = plan(WorkDay::default(), before, SignedDuration::from_millis(ms));
            assert_eq!(p.goal, hms(7, 59, 59), "{ms} ms");
            assert_eq!(p.done + p.left, p.goal, "{ms} ms");
        }
    }

    #[test]
    fn working_day_length_changes_the_plan() {
        let of = |minutes| plan(WorkDay(minutes), hms(43, 30, 0), SignedDuration::ZERO);
        assert_eq!((of(450).full, of(450).goal), (5, hms(9, 0, 0)));
        assert_eq!((of(360).full, of(360).goal), (7, hms(4, 30, 0)));
        // Unusable lengths count as the bounds.
        assert_eq!(of(0).full, 43 * 60 + 30);
        assert_eq!(of(u32::MAX).full, 1);
    }

    #[test]
    fn today_is_counted_from_midnight() {
        let entries = [
            entry(t(11, 3, 9, 0), t(11, 3, 10, 0)),
            entry(t(11, 2, 22, 0), t(11, 3, 1, 0)),
        ];
        let running = TimeEntry::started(t(11, 3, 11, 0));
        let today = |running, now| Summary::new(&entries, running, now, &TimeZone::UTC).today;
        assert_eq!(today(None, t(11, 3, 12, 0)), hms(2, 0, 0));
        assert_eq!(today(Some(&running), t(11, 3, 12, 0)), hms(3, 0, 0));
        assert_eq!(
            today(Some(&running), t(11, 4, 0, 30)),
            hms(0, 30, 0),
            "a new day starts from zero"
        );
        assert_eq!(today(None, t(11, 5, 12, 0)), SignedDuration::ZERO);
    }

    #[test]
    fn working_day_labels() {
        assert_eq!(WorkDay::default().to_string(), "8h");
        assert_eq!(WorkDay(450).to_string(), "7h 30min");
        assert_eq!(WorkDay(45).to_string(), "45min");
    }
}
