//! ISO-8601 durations as used by Jibble hour entries (`PT1H30M`, `P1DT2H`).

use std::fmt::Write;

use chrono::Duration;

/// Parses `P[nD][T[nH][nM][n[.f]S]]`. Weeks, months and years are not used by
/// Jibble and are rejected.
#[allow(clippy::cast_possible_truncation)] // values are small
pub fn parse(s: &str) -> Option<Duration> {
    let rest = s.strip_prefix('P')?;
    let (days, time) = match rest.split_once('T') {
        Some((d, t)) => (d, Some(t)),
        None => (rest, None),
    };
    let mut total = Duration::zero();
    if !days.is_empty() {
        let n: i64 = days.strip_suffix('D')?.parse().ok()?;
        total += Duration::days(n);
    }
    if let Some(mut t) = time {
        if t.is_empty() {
            return None;
        }
        for (unit, secs) in [('H', 3600.0), ('M', 60.0), ('S', 1.0)] {
            if let Some(i) = t.find(unit) {
                let n: f64 = t[..i].parse().ok()?;
                total += Duration::milliseconds((n * secs * 1000.0).round() as i64);
                t = &t[i + 1..];
            }
        }
        if !t.is_empty() {
            return None;
        }
    }
    Some(total)
}

/// Formats whole seconds as `PT…`: `PT1H30M`, `PT45S`, `PT0S`.
pub fn format(d: Duration) -> String {
    let secs = d.num_seconds().max(0);
    let (h, m, s) = (secs / 3600, secs % 3600 / 60, secs % 60);
    let mut out = String::from("PT");
    if h > 0 {
        let _ = write!(out, "{h}H");
    }
    if m > 0 {
        let _ = write!(out, "{m}M");
    }
    if s > 0 || (h == 0 && m == 0) {
        let _ = write!(out, "{s}S");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_jibble_values() {
        for (s, secs) in [
            ("PT1H", 3600),
            ("PT1H30M", 5400),
            ("PT45M", 2700),
            ("PT0S", 0),
            ("PT1.5S", 1),
            ("P1DT2H", 93_600),
            ("P7D", 604_800),
            ("PT10M5S", 605),
        ] {
            assert_eq!(parse(s).map(|d| d.num_seconds()), Some(secs), "{s}");
        }
        for bad in ["", "1H", "PT", "PTXM", "P1W", "PT1H2X"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn formats_round_trip() {
        for secs in [0, 59, 60, 3600, 5400, 5405, 100 * 3600 + 1] {
            let d = Duration::seconds(secs);
            assert_eq!(parse(&format(d)), Some(d), "{secs}");
        }
        assert_eq!(format(Duration::minutes(90)), "PT1H30M");
        assert_eq!(format(Duration::zero()), "PT0S");
        assert_eq!(format(Duration::milliseconds(-5)), "PT0S");
    }
}
