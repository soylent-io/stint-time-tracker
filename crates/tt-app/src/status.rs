//! Tray status: tracking state and elapsed time in the menu bar, tooltip and
//! icon, derived purely from core state, and the start-aligned ticker.

use std::time::Duration;

use futures::Stream;
use jiff::{SignedDuration, Timestamp};
use tt_core::clock::SharedClock;
use tt_core::model::EntryKind;
use tt_core::os::Os;
use tt_core::settings::Settings;
use tt_core::worker::AppState;
use tt_platform::tray::Status;
use tt_platform::tray::icons::Asset;

use crate::tray;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackState {
    NotTracking,
    Running,
    /// Stopped by idle detection, waiting for the user.
    Paused,
    Break,
}

/// Tracking paused by idle detection: what was running and for how long.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paused {
    pub name: Option<String>,
    pub elapsed: SignedDuration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayStatus {
    pub state: TrackState,
    /// Menu bar text / Linux label; `None` = icon only.
    pub title: Option<String>,
    pub tooltip: String,
    pub sync_error: bool,
}

/// Longest project name in the title before it is cut with `…`.
const PROJECT_CHARS: usize = 20;

/// `HH:MM:SS` or `HH:MM`, hours zero-padded to at least two digits.
pub fn elapsed(d: SignedDuration, seconds: bool) -> String {
    let total = d.as_secs().max(0);
    let (h, m, s) = (total / 3600, total / 60 % 60, total % 60);
    if seconds {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{h:02}:{m:02}")
    }
}

fn truncate(name: &str) -> String {
    if name.chars().count() > PROJECT_CHARS {
        let cut: String = name.chars().take(PROJECT_CHARS).collect();
        format!("{}…", cut.trim_end())
    } else {
        name.to_owned()
    }
}

/// The status for a snapshot at `now`.
pub fn derive(
    core: &AppState,
    paused: Option<&Paused>,
    now: Timestamp,
    settings: &Settings,
) -> TrayStatus {
    let sync_error = core.failed_entries > 0;
    // State, project for the title, tooltip text before the time, elapsed.
    let (state, project, label, time) = match (&core.running, paused) {
        (Some(entry), _) => {
            let (state, label) = match &entry.kind {
                EntryKind::Work => (
                    TrackState::Running,
                    tray::entry_name(entry).unwrap_or("No project").to_owned(),
                ),
                EntryKind::Break { break_type } => (
                    TrackState::Break,
                    break_type.clone().unwrap_or_else(|| "Break".to_owned()),
                ),
            };
            let project = entry.project.as_deref().map(str::trim);
            (state, project, label, now.duration_since(entry.start))
        }
        (None, Some(p)) => (
            TrackState::Paused,
            None,
            format!("Paused: {}", p.name.as_deref().unwrap_or("No project")),
            p.elapsed,
        ),
        (None, None) => {
            return TrayStatus {
                state: TrackState::NotTracking,
                title: None,
                tooltip: with_error(tray::NOT_TRACKING.to_owned(), sync_error),
                sync_error,
            };
        }
    };
    let title = settings.show_time.then(|| {
        let time = elapsed(time, settings.show_seconds);
        match project {
            _ if state == TrackState::Paused => format!("‖ {time}"),
            Some(project) if settings.show_project && !project.is_empty() => {
                format!("{} · {time}", truncate(project))
            }
            _ => time,
        }
    });
    let tail = with_error(format!(" — {}", elapsed(time, false)), sync_error);
    TrayStatus {
        state,
        title,
        tooltip: fit_tooltip(&label, &tail),
        sync_error,
    }
}

/// Windows keeps 127 UTF-16 units of a tooltip; longer ones lose the end.
const TOOLTIP_UNITS: usize = 127;

/// `label` + `tail`, with `label` cut (`…`) so the whole fits [`TOOLTIP_UNITS`].
fn fit_tooltip(label: &str, tail: &str) -> String {
    let units = |s: &str| s.encode_utf16().count();
    if units(label) + units(tail) <= TOOLTIP_UNITS {
        return format!("{label}{tail}");
    }
    let budget = TOOLTIP_UNITS.saturating_sub(units(tail) + 1); // 1 for `…`
    let mut used = 0;
    let cut: String = label
        .chars()
        .take_while(|c| {
            used += c.len_utf16();
            used <= budget
        })
        .collect();
    format!("{}…{tail}", cut.trim_end())
}

fn with_error(tooltip: String, sync_error: bool) -> String {
    if sync_error {
        format!("{tooltip} · Sync error")
    } else {
        tooltip
    }
}

/// One file per state and badge: `[[plain, with badge]; 4]` in [`TrackState`] order.
macro_rules! icon_table {
    ($kind:literal) => {
        [
            icon_table!($kind, "idle"),
            icon_table!($kind, "running"),
            icon_table!($kind, "paused"),
            icon_table!($kind, "break"),
        ]
    };
    ($kind:literal, $state:literal) => {
        [
            include_bytes!(concat!(
                "../../../packaging/icons/tray/",
                $kind,
                "-",
                $state,
                ".png"
            )),
            include_bytes!(concat!(
                "../../../packaging/icons/tray/",
                $kind,
                "-",
                $state,
                "-error.png"
            )),
        ]
    };
}

// `static`: one address per file, which `Asset` equality relies on.
static TEMPLATE_ICONS: [[&[u8]; 2]; 4] = icon_table!("template");
static COLOR_ICONS: [[&[u8]; 2]; 4] = icon_table!("color");

/// macOS: black template glyphs the system tints for light and dark menu
/// bars (36 px, drawn at 18 pt). Windows and Linux: colored icons.
pub fn icon(os: Os, state: TrackState, sync_error: bool) -> Asset {
    let (table, template) = match os {
        Os::MacOs => (&TEMPLATE_ICONS, true),
        Os::Windows | Os::Linux => (&COLOR_ICONS, false),
    };
    Asset {
        png: table[state as usize][usize::from(sync_error)],
        template,
    }
}

impl TrayStatus {
    pub fn into_status(self, os: Os) -> Status {
        Status {
            icon: icon(os, self.state, self.sync_error),
            title: self.title,
            tooltip: self.tooltip,
        }
    }
}

pub const SECOND: Duration = Duration::from_secs(1);
pub const MINUTE: Duration = Duration::from_mins(1);

/// How often the status changes: every second while seconds are visible
/// (`shows_title`: the tray draws the title), every minute otherwise, never
/// while nothing runs.
pub fn tick_period(core: &AppState, settings: &Settings, shows_title: bool) -> Option<Duration> {
    core.running.as_ref()?;
    Some(
        if shows_title && settings.show_time && settings.show_seconds {
            SECOND
        } else {
            MINUTE
        },
    )
}

/// Ticks land this long after a boundary, so the elapsed time read then has
/// already moved on.
const MARGIN: Duration = Duration::from_millis(5);

/// Time from `now` until the next `period` boundary counted from `start`.
pub fn until_next_tick(start: Timestamp, now: Timestamp, period: Duration) -> Duration {
    let elapsed = now.duration_since(start);
    if elapsed.is_negative() {
        return elapsed.unsigned_abs() + MARGIN;
    }
    let period_ms = period.as_millis().max(1);
    let rem = elapsed.unsigned_abs().as_millis() % period_ms;
    let wait = u64::try_from(period_ms - rem).unwrap_or(u64::MAX);
    Duration::from_millis(wait) + MARGIN
}

/// Emits the wall-clock time at each `period` boundary after `start`. The
/// next boundary is recomputed from the wall clock each time.
pub fn ticks(
    clock: SharedClock,
    start: Timestamp,
    period: Duration,
) -> impl Stream<Item = Timestamp> {
    futures::stream::unfold(clock, move |clock| async move {
        tokio::time::sleep(until_next_tick(start, clock.now(), period)).await;
        let now = clock.now();
        Some((now, clock))
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use futures::StreamExt;
    use tt_core::clock::TokioClock;
    use tt_core::model::TimeEntry;

    use super::*;

    fn t(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn running(start: Timestamp, project: Option<&str>) -> AppState {
        let mut entry = TimeEntry::started(start);
        entry.project = project.map(Into::into);
        AppState {
            running: Some(entry),
            ..AppState::default()
        }
    }

    const START: &str = "2026-11-02T09:00:00Z";

    #[test]
    fn elapsed_formats() {
        let d = SignedDuration::from_secs;
        assert_eq!(elapsed(d(3909), true), "01:05:09");
        assert_eq!(elapsed(d(3909), false), "01:05");
        assert_eq!(elapsed(d(0), true), "00:00:00");
        assert_eq!(elapsed(d(12 * 3600 + 40 * 60), true), "12:40:00");
        assert_eq!(elapsed(d(100 * 3600), true), "100:00:00");
        assert_eq!(elapsed(d(-5), true), "00:00:00", "clock skew");
    }

    #[test]
    fn not_tracking() {
        let s = derive(&AppState::default(), None, t(START), &Settings::default());
        assert_eq!(s.state, TrackState::NotTracking);
        assert_eq!(s.title, None);
        assert_eq!(s.tooltip, "Not tracking");
    }

    #[test]
    fn running_title_and_tooltip() {
        let core = running(t(START), Some("Website"));
        let now = t("2026-11-02T11:10:09Z");
        let s = derive(&core, None, now, &Settings::default());
        assert_eq!(s.state, TrackState::Running);
        assert_eq!(s.title.as_deref(), Some("02:10:09"));
        assert_eq!(s.tooltip, "Website — 02:10");

        let no_seconds = Settings {
            show_seconds: false,
            ..Settings::default()
        };
        assert_eq!(
            derive(&core, None, now, &no_seconds).title.as_deref(),
            Some("02:10")
        );
        let no_text = Settings {
            show_time: false,
            ..Settings::default()
        };
        let s = derive(&core, None, now, &no_text);
        assert_eq!(s.title, None);
        assert_eq!(s.tooltip, "Website — 02:10", "tooltip stays");
    }

    #[test]
    fn project_name_in_title_is_truncated() {
        let with_project = Settings {
            show_project: true,
            ..Settings::default()
        };
        let core = running(t(START), Some("Customer Portal Redesign 2026"));
        let s = derive(&core, None, t("2026-11-02T09:42:07Z"), &with_project);
        assert_eq!(s.title.as_deref(), Some("Customer Portal Rede… · 00:42:07"));
        let core = running(t(START), Some("Website"));
        let s = derive(&core, None, t("2026-11-02T09:42:07Z"), &with_project);
        assert_eq!(s.title.as_deref(), Some("Website · 00:42:07"));
        let core = running(t(START), None);
        let s = derive(&core, None, t("2026-11-02T09:42:07Z"), &with_project);
        assert_eq!(
            s.title.as_deref(),
            Some("00:42:07"),
            "no project: time only"
        );
        assert_eq!(s.tooltip, "No project — 00:42");
    }

    #[test]
    fn paused_is_frozen_and_break_has_its_own_state() {
        let paused = Paused {
            name: Some("Website".into()),
            elapsed: SignedDuration::from_secs(1500),
        };
        let s = derive(
            &AppState::default(),
            Some(&paused),
            t(START),
            &Settings::default(),
        );
        assert_eq!(s.state, TrackState::Paused);
        assert_eq!(s.title.as_deref(), Some("‖ 00:25:00"));
        assert_eq!(s.tooltip, "Paused: Website — 00:25");
        let later = derive(
            &AppState::default(),
            Some(&paused),
            t("2026-11-03T00:00:00Z"),
            &Settings::default(),
        );
        assert_eq!(later.title, s.title, "no ticking while paused");

        let mut core = running(t(START), None);
        core.running.as_mut().unwrap().kind = EntryKind::Break {
            break_type: Some("Lunch".into()),
        };
        let s = derive(&core, None, t("2026-11-02T09:30:00Z"), &Settings::default());
        assert_eq!(s.state, TrackState::Break);
        assert_eq!(s.title.as_deref(), Some("00:30:00"));
        assert_eq!(s.tooltip, "Lunch — 00:30");
    }

    #[test]
    fn long_tooltips_are_cut_to_fit_windows() {
        let mut core = running(t(START), None);
        core.running.as_mut().unwrap().description = "ü".repeat(200);
        core.failed_entries = 1;
        let s = derive(&core, None, t("2026-11-02T10:00:00Z"), &Settings::default());
        assert_eq!(s.tooltip.encode_utf16().count(), TOOLTIP_UNITS);
        assert!(
            s.tooltip.ends_with("ü… — 01:00 · Sync error"),
            "{}",
            s.tooltip
        );
        // Surrogate pairs count twice and are never split: an odd budget
        // (127 - 7 - 1 = 119) leaves one unit free.
        let cut = fit_tooltip(&"😀".repeat(100), " — 0:01");
        assert_eq!(cut.encode_utf16().count(), 126);
        assert_eq!(fit_tooltip("Website", " — 00:01"), "Website — 00:01");
    }

    #[test]
    fn sync_error_badge_and_tooltip() {
        let mut core = running(t(START), Some("Website"));
        core.failed_entries = 2;
        let s = derive(&core, None, t("2026-11-02T10:00:00Z"), &Settings::default());
        assert!(s.sync_error);
        assert_eq!(s.tooltip, "Website — 01:00 · Sync error");
        core.running = None;
        let s = derive(&core, None, t(START), &Settings::default());
        assert_eq!(s.tooltip, "Not tracking · Sync error");
        core.failed_entries = 0;
        assert!(!derive(&core, None, t(START), &Settings::default()).sync_error);
    }

    #[test]
    fn every_state_and_badge_has_an_embedded_icon() {
        let mut seen = std::collections::HashSet::new();
        for os in [Os::MacOs, Os::Windows, Os::Linux] {
            for state in [
                TrackState::NotTracking,
                TrackState::Running,
                TrackState::Paused,
                TrackState::Break,
            ] {
                for error in [false, true] {
                    let asset = icon(os, state, error);
                    let rgba = asset.decode().unwrap();
                    assert!(rgba.width >= 16 && rgba.width == rgba.height);
                    assert_eq!(asset.template, os == Os::MacOs);
                    seen.insert(asset.png.as_ptr());
                }
            }
        }
        assert_eq!(seen.len(), 16, "distinct files per state, badge and kind");
    }

    #[test]
    fn template_icons_are_black_with_alpha() {
        for state in [TrackState::NotTracking, TrackState::Running] {
            let rgba = icon(Os::MacOs, state, true).decode().unwrap();
            let pixels = rgba.pixels.as_chunks::<4>().0;
            assert!(
                pixels
                    .iter()
                    .all(|&[r, g, b, a]| a == 0 || (r < 16 && g < 16 && b < 16))
            );
            assert!(pixels.iter().any(|p| p[3] > 0), "glyph is empty");
        }
    }

    #[test]
    fn ticker_period_follows_visibility() {
        let core = running(t(START), None);
        let s = Settings::default();
        assert_eq!(tick_period(&core, &s, true), Some(SECOND));
        assert_eq!(tick_period(&core, &s, false), Some(MINUTE), "Windows");
        let no_seconds = Settings {
            show_seconds: false,
            ..Settings::default()
        };
        assert_eq!(tick_period(&core, &no_seconds, true), Some(MINUTE));
        let no_text = Settings {
            show_time: false,
            ..Settings::default()
        };
        assert_eq!(tick_period(&core, &no_text, true), Some(MINUTE));
        assert_eq!(tick_period(&AppState::default(), &s, true), None);
    }

    #[test]
    fn next_tick_lands_on_boundaries_from_the_start() {
        let start = t("2026-11-02T09:00:00.300Z");
        let ms = Duration::from_millis;
        // 4:59.700 after start → the 5:00 boundary is 300 ms away.
        let now = t("2026-11-02T09:05:00.000Z");
        assert_eq!(until_next_tick(start, now, SECOND), ms(300) + MARGIN);
        assert_eq!(until_next_tick(start, now, MINUTE), ms(300) + MARGIN);
        // Exactly on a boundary: the next one.
        assert_eq!(
            until_next_tick(start, t("2026-11-02T09:00:01.300Z"), SECOND),
            SECOND + MARGIN
        );
        // Start in the future (clock skew): wait for it.
        assert_eq!(
            until_next_tick(start, t("2026-11-02T09:00:00.000Z"), SECOND),
            ms(300) + MARGIN
        );
    }

    fn tokio_clock(at: Timestamp) -> Arc<TokioClock> {
        Arc::new(TokioClock::starting_at(at))
    }

    #[tokio::test(start_paused = true)]
    async fn ticks_land_on_second_and_minute_boundaries() {
        let start = t("2026-11-02T09:00:00Z");
        let clock = tokio_clock(t("2026-11-02T09:04:58.500Z"));
        let mut ticks = Box::pin(ticks(clock.clone(), start, SECOND));
        let mut shown = Vec::new();
        for _ in 0..3 {
            let now = ticks.next().await.unwrap();
            shown.push(elapsed(now.duration_since(start), true));
        }
        assert_eq!(shown, ["00:04:59", "00:05:00", "00:05:01"]);

        let mut minutes = Box::pin(super::ticks(clock.clone(), start, MINUTE));
        let now = minutes.next().await.unwrap();
        assert_eq!(elapsed(now.duration_since(start), false), "00:06");
        let lag = now.duration_since(t("2026-11-02T09:06:00Z"));
        assert!(lag < SignedDuration::from_millis(250), "{lag:?}");
    }

    /// After a 30-minute jump (sleep), the next tick shows the right time.
    #[tokio::test(start_paused = true)]
    async fn ticks_recover_after_a_clock_jump() {
        let start = t("2026-11-02T09:00:00Z");
        let clock = tokio_clock(t("2026-11-02T09:00:10Z"));
        let mut ticks = Box::pin(ticks(clock.clone(), start, SECOND));
        ticks.next().await.unwrap();
        // The next tick's sleep is armed, then 30 minutes pass at once.
        let mut next = ticks.next();
        assert!(futures::poll!(&mut next).is_pending());
        tokio::time::advance(Duration::from_mins(30)).await;
        let now = next.await.unwrap();
        assert_eq!(elapsed(now.duration_since(start), true), "00:30:11");
        // Re-aligned: the following tick is on the next second boundary.
        let now = ticks.next().await.unwrap();
        assert_eq!(elapsed(now.duration_since(start), true), "00:30:12");
        assert!(now.duration_since(t("2026-11-02T09:30:12Z")) < SignedDuration::from_millis(250));
    }
}
