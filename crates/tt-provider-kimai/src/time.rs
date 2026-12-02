//! Kimai date-times: sent as local wall-clock time without offset in the
//! Kimai user's time zone (Kimai treats an offset as an error source), read
//! with the offset Kimai adds. Kimai keeps whole minutes for Stint's purposes.

use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;

/// `t` rounded down to the minute.
pub fn floor_minute(t: Timestamp) -> Timestamp {
    Timestamp::from_second(t.as_second().div_euclid(60) * 60).unwrap_or(t)
}

/// `t` as Kimai expects it: `YYYY-MM-DDThh:mm:00` in `tz`, rounded down to the minute.
pub fn to_kimai(t: Timestamp, tz: &TimeZone) -> String {
    floor_minute(t)
        .to_zoned_datetime(tz.clone())
        .datetime()
        .strftime("%Y-%m-%dT%H:%M:%S")
        .to_string()
}

/// A Kimai date-time: with an offset (`+0100` or `+01:00`) as given, without
/// one as wall-clock time in `tz` (the earlier instant when ambiguous).
pub fn from_kimai(s: &str, tz: &TimeZone) -> Option<Timestamp> {
    let s = s.trim();
    if let Ok(t) = s.parse::<Timestamp>() {
        return Some(t);
    }
    let dt: DateTime = s.parse().ok()?;
    tz.to_ambiguous_timestamp(dt).compatible().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn tz(name: &str) -> TimeZone {
        TimeZone::get(name).unwrap()
    }

    #[test]
    fn utc_to_kimai_local() {
        for (utc, zone, want) in [
            // The different-time-zones scenario: Kimai user in Berlin.
            (
                "2026-11-02T09:00:00Z",
                "Europe/Berlin",
                "2026-11-02T10:00:00",
            ),
            (
                "2026-11-02T09:00:00Z",
                "Asia/Tbilisi",
                "2026-11-02T13:00:00",
            ),
            ("2026-11-02T09:00:00Z", "UTC", "2026-11-02T09:00:00"),
            // Seconds are dropped (minute precision).
            ("2026-11-02T09:00:59.9Z", "UTC", "2026-11-02T09:00:00"),
            // Summer time in Berlin is UTC+2.
            (
                "2026-07-01T09:00:00Z",
                "Europe/Berlin",
                "2026-07-01T11:00:00",
            ),
            // Spring forward (2026-03-29 02:00 → 03:00 Berlin): 01:00Z is 03:00 local.
            (
                "2026-03-29T00:59:00Z",
                "Europe/Berlin",
                "2026-03-29T01:59:00",
            ),
            (
                "2026-03-29T01:00:00Z",
                "Europe/Berlin",
                "2026-03-29T03:00:00",
            ),
            // Fall back (2026-10-25 03:00 → 02:00 Berlin): 02:30 local happens twice.
            (
                "2026-10-25T00:30:00Z",
                "Europe/Berlin",
                "2026-10-25T02:30:00",
            ),
            (
                "2026-10-25T01:30:00Z",
                "Europe/Berlin",
                "2026-10-25T02:30:00",
            ),
            // Across the date line.
            (
                "2026-11-02T23:30:00Z",
                "Pacific/Auckland",
                "2026-11-03T12:30:00",
            ),
            (
                "2026-11-02T03:00:00Z",
                "America/New_York",
                "2026-11-01T22:00:00",
            ),
        ] {
            assert_eq!(to_kimai(ts(utc), &tz(zone)), want, "{utc} in {zone}");
        }
    }

    #[test]
    fn kimai_to_utc() {
        let berlin = tz("Europe/Berlin");
        for (input, want) in [
            ("2026-11-02T10:00:00+0100", "2026-11-02T09:00:00Z"),
            ("2026-11-02T10:00:00+01:00", "2026-11-02T09:00:00Z"),
            ("2026-07-01T11:00:00+0200", "2026-07-01T09:00:00Z"),
            ("2026-11-01T22:00:00-0500", "2026-11-02T03:00:00Z"),
            // Without offset: wall-clock time in the user's zone.
            ("2026-11-02T10:00:00", "2026-11-02T09:00:00Z"),
            ("2026-07-01T11:00:00", "2026-07-01T09:00:00Z"),
            // In the spring-forward gap: moved forward like Kimai's PHP.
            ("2026-03-29T02:30:00", "2026-03-29T01:30:00Z"),
            // Fall back, ambiguous: the earlier instant.
            ("2026-10-25T02:30:00", "2026-10-25T00:30:00Z"),
        ] {
            assert_eq!(from_kimai(input, &berlin), Some(ts(want)), "{input}");
        }
        assert_eq!(from_kimai("yesterday", &berlin), None);
        assert_eq!(from_kimai("", &berlin), None);
    }

    #[test]
    fn round_trip_keeps_the_minute() {
        let berlin = tz("Europe/Berlin");
        for utc in [
            "2026-11-02T09:00:00Z",
            "2026-07-01T23:59:00Z",
            "2026-10-25T00:30:00Z",
        ] {
            let local = to_kimai(ts(utc), &berlin);
            assert_eq!(from_kimai(&local, &berlin), Some(ts(utc)), "{utc}");
        }
    }
}
