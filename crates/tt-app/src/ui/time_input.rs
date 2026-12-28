//! Date and time entry as two text fields (`YYYY-MM-DD`, `HH:MM`) in the local
//! time zone, minute precision. Parsing and formatting are pure so they are
//! tested without a UI.

use iced::widget::Widget as _;
use iced::widget::{Row, row, text_input};
use iced::{Alignment, Element};
use jiff::Timestamp;
use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;

use super::style::{self, STYLE, is_touch, small, text_width};

/// The two fields as typed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimeInput {
    pub date: String,
    pub time: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Date(String),
    Time(String),
}

impl TimeInput {
    /// Fields showing `t` in `tz`.
    pub fn at(t: Timestamp, tz: &TimeZone) -> Self {
        let local = t.to_zoned_datetime(tz.clone());
        Self {
            date: local.strftime("%Y-%m-%d").to_string(),
            time: local.strftime("%H:%M").to_string(),
        }
    }

    /// Fields showing `t` in the system time zone.
    pub fn local(t: Timestamp) -> Self {
        Self::at(t, &TimeZone::system())
    }

    /// The instant the fields describe in `tz`. A local time that occurs twice
    /// (clocks going back) takes the earlier instant; one skipped by a
    /// forward jump moves forward by the jump (jiff's "compatible" rule).
    pub fn parse_in(&self, tz: &TimeZone) -> Option<Timestamp> {
        let date: Date = self.date.trim().parse().ok()?;
        let time = Time::strptime("%H:%M", self.time.trim()).ok()?;
        date.to_datetime(time)
            .to_zoned_datetime(tz.clone())
            .ok()
            .map(|z| z.timestamp())
    }

    /// Applies an edit of one field.
    pub fn apply(&mut self, msg: Msg) {
        match msg {
            Msg::Date(d) => self.date = d,
            Msg::Time(t) => self.time = t,
        }
    }

    /// The instant in the system time zone, or a message naming `what`
    /// ("start", "end") and the expected format.
    pub fn parse(&self, what: &str) -> Result<Timestamp, String> {
        self.parse_in(&TimeZone::system())
            .ok_or_else(|| format!("Enter the {what} as YYYY-MM-DD and HH:MM."))
    }
}

/// Turns a time input on (showing `now`) or off.
pub fn toggle(slot: &mut Option<TimeInput>, on: bool, now: Timestamp) {
    *slot = on.then(|| TimeInput::local(now));
}

/// Applies an edit to the input, if it is shown.
pub fn edit(slot: &mut Option<TimeInput>, msg: Msg) {
    if let Some(input) = slot {
        input.apply(msg);
    }
}

/// "label [date] [time]" for a time typed in one line.
pub fn view<'a, M: Clone + 'a>(
    input: &'a TimeInput,
    label: &'a str,
    wrap: impl Fn(Msg) -> M + Copy + 'a,
) -> Element<'a, M> {
    row![
        small(label),
        fields(input, None, STYLE.text_size, wrap, None)
    ]
    .spacing(STYLE.spacing)
    .align_y(Alignment::Center)
    .boxed()
}

/// The date and time fields at text `size`; `ids` make them focusable,
/// `submit` is sent on Enter.
pub fn fields<'a, M: Clone + 'a>(
    input: &'a TimeInput,
    ids: Option<(&'static str, &'static str)>,
    size: f32,
    wrap: impl Fn(Msg) -> M + Copy + 'a,
    submit: Option<M>,
) -> Row<Element<'a, M>> {
    let (date_width, time_width) = if is_touch() {
        // The widest date and time, a cursor and the field's padding.
        let fit = |s| text_width(s, size) + text_input::DEFAULT_PADDING.x() + 4.0;
        (fit("YYYY-MM-DD"), fit("00:00 MM"))
    } else {
        let scale = size / STYLE.text_size;
        (110.0 * scale, 70.0 * scale)
    };
    let mut date = style::input("YYYY-MM-DD", &input.date, size)
        .width(date_width)
        .on_input(move |d| wrap(Msg::Date(d)))
        .on_submit_maybe(submit.clone());
    let mut time = style::input("HH:MM", &input.time, size)
        .width(time_width)
        .on_input(move |t| wrap(Msg::Time(t)))
        .on_submit_maybe(submit);
    if let Some((date_id, time_id)) = ids {
        date = date.id(date_id);
        time = time.id(time_id);
    }
    row![date, time]
        .spacing(STYLE.spacing / 2.0)
        .align_y(Alignment::Center)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(date: &str, time: &str) -> TimeInput {
        TimeInput {
            date: date.into(),
            time: time.into(),
        }
    }

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    #[test]
    fn parses_and_formats_round_trip() {
        let tz = jiff::tz::offset(2).to_time_zone();
        let t = ts("2026-11-02T07:30:00Z");
        let fields = TimeInput::at(t, &tz);
        assert_eq!(fields, input("2026-11-02", "09:30"));
        assert_eq!(fields.parse_in(&tz), Some(t));
    }

    #[test]
    fn rejects_bad_input() {
        let tz = TimeZone::UTC;
        for (d, t) in [
            ("2026-11-31", "09:00"),
            ("2026-11-02", "24:00"),
            ("02.11.2026", "09:00"),
            ("", ""),
            ("2026-11-02", "9"),
        ] {
            assert_eq!(input(d, t).parse_in(&tz), None, "{d} {t}");
        }
        assert!(
            input(" 2026-11-02 ", " 09:05 ").parse_in(&tz).is_some(),
            "surrounding spaces"
        );
        assert_eq!(
            input("x", "y").parse("end"),
            Err("Enter the end as YYYY-MM-DD and HH:MM.".to_owned())
        );
    }

    #[test]
    fn daylight_saving_changes() {
        let berlin = TimeZone::get("Europe/Berlin").unwrap();
        // 2026-03-29 02:30 is skipped in Berlin: it moves forward to 03:30 CEST.
        assert_eq!(
            input("2026-03-29", "02:30").parse_in(&berlin),
            Some(ts("2026-03-29T01:30:00Z"))
        );
        // 2026-10-25 02:30 happens twice: the first one (CEST, 00:30 UTC).
        assert_eq!(
            input("2026-10-25", "02:30").parse_in(&berlin),
            Some(ts("2026-10-25T00:30:00Z"))
        );
    }

    #[test]
    fn toggle_and_edit() {
        let mut slot = None;
        edit(&mut slot, Msg::Time("10:00".into()));
        assert_eq!(slot, None, "hidden input ignores edits");
        toggle(&mut slot, true, ts("2026-11-02T07:30:00Z"));
        edit(&mut slot, Msg::Time("10:00".into()));
        assert_eq!(slot.as_ref().map(|i| i.time.as_str()), Some("10:00"));
        toggle(&mut slot, false, ts("2026-11-02T07:30:00Z"));
        assert_eq!(slot, None);
    }
}
