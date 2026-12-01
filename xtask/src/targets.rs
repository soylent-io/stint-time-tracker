//! Footprint targets, parsed from the `context` of `openspec/config.yaml`
//! (e.g. `release binary ~20 MB`, `RSS ~50 MB with no window open`).
//! Targets are desired values, not limits: a miss is a warning.

pub const MB: u64 = 1024 * 1024;

/// Warn when idle CPU reaches this share of one core (target: ~0 %).
pub const IDLE_CPU_PERCENT: f64 = 0.5;

/// Target sizes in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Targets {
    pub binary: u64,
    pub installer: u64,
    pub rss_window_open: u64,
    pub rss_window_closed: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measurements {
    pub binary_bytes: u64,
    pub rss_window_open_bytes: u64,
    pub rss_window_closed_bytes: u64,
    pub idle_cpu_percent: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub name: &'static str,
    pub measured: String,
    pub target: String,
    pub met: bool,
}

impl Targets {
    pub fn parse(config: &str) -> Result<Self, String> {
        let text = config.split_whitespace().collect::<Vec<_>>().join(" ");
        Ok(Self {
            binary: mb_after(&text, "release binary")?,
            installer: mb_after(&text, "installer")?,
            rss_window_closed: mb_before(&text, "MB with no window open")?,
            rss_window_open: mb_before(&text, "MB with the main window open")?,
        })
    }

    pub fn check(&self, m: &Measurements) -> [Check; 4] {
        [
            check_bytes("binary size", m.binary_bytes, self.binary),
            check_bytes(
                "RSS, window open",
                m.rss_window_open_bytes,
                self.rss_window_open,
            ),
            check_bytes(
                "RSS, no window",
                m.rss_window_closed_bytes,
                self.rss_window_closed,
            ),
            Check {
                name: "idle CPU",
                measured: format!("{:.2} %", m.idle_cpu_percent),
                target: format!("< {IDLE_CPU_PERCENT:.1} %"),
                met: m.idle_cpu_percent < IDLE_CPU_PERCENT,
            },
        ]
    }
}

fn check_bytes(name: &'static str, measured: u64, target: u64) -> Check {
    Check {
        name,
        measured: fmt_mb(measured),
        target: format!("~{}", fmt_mb(target)),
        met: measured <= target,
    }
}

#[allow(clippy::cast_precision_loss)]
pub fn fmt_mb(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / MB as f64)
}

fn parse_mb(number: &str) -> Result<u64, String> {
    number
        .parse::<u64>()
        .map(|n| n * MB)
        .map_err(|e| format!("bad target number {number:?}: {e}"))
}

/// First number after `prefix`, e.g. `release binary ~20 MB`.
fn mb_after(text: &str, prefix: &str) -> Result<u64, String> {
    let start = text
        .find(prefix)
        .ok_or_else(|| format!("target {prefix:?} not found"))?
        + prefix.len();
    let digits: String = text[start..]
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(char::is_ascii_digit)
        .collect();
    parse_mb(&digits)
}

/// Number right before `suffix`, e.g. `~100 MB with the main window open`.
fn mb_before(text: &str, suffix: &str) -> Result<u64, String> {
    let end = text
        .find(suffix)
        .ok_or_else(|| format!("target {suffix:?} not found"))?;
    let head = text[..end].trim_end();
    let start = head
        .rfind(|c: char| !c.is_ascii_digit())
        .map_or(0, |i| i + 1);
    parse_mb(&head[start..])
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = include_str!("../../openspec/config.yaml");

    fn targets() -> Targets {
        Targets::parse(CONFIG).unwrap()
    }

    fn within() -> Measurements {
        Measurements {
            binary_bytes: 20 * MB,
            rss_window_open_bytes: 60 * MB,
            rss_window_closed_bytes: 30 * MB,
            idle_cpu_percent: 0.1,
        }
    }

    #[test]
    fn parses_targets_from_config() {
        assert_eq!(
            targets(),
            Targets {
                binary: 20 * MB,
                installer: 25 * MB,
                rss_window_open: 100 * MB,
                rss_window_closed: 50 * MB,
            }
        );
    }

    #[test]
    fn parses_old_budget_wording() {
        let old = "release binary <= 20 MB, installer <= 25 MB, RSS <= 40 MB with no window open,\n<= 100 MB with the main window open";
        let targets = Targets::parse(old).unwrap();
        assert_eq!(targets.installer, 25 * MB);
        assert_eq!(targets.rss_window_closed, 40 * MB);
    }

    #[test]
    fn missing_target_is_an_error() {
        assert!(Targets::parse("nothing here").is_err());
    }

    #[test]
    fn within_targets_all_met() {
        assert!(targets().check(&within()).iter().all(|c| c.met));
    }

    #[test]
    fn misses_are_reported_per_check() {
        let checks = targets().check(&Measurements {
            binary_bytes: 20 * MB + 1,
            idle_cpu_percent: 0.5,
            ..within()
        });
        let missed: Vec<_> = checks.iter().filter(|c| !c.met).map(|c| c.name).collect();
        assert_eq!(missed, ["binary size", "idle CPU"]);
    }
}
