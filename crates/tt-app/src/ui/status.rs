//! Connection status bar at the bottom of the main window: icon + text for each
//! state (never color alone). Clicking it while Offline or on a provider error
//! retries at once; rejected credentials open the account settings.

use iced::widget::Widget as _;
use iced::widget::container;
use iced::{Element, Length};
use jiff::Timestamp;
use tt_core::sync::connectivity::{Connectivity, ErrorKind};

use super::{TimeFormat, style};
use crate::app::Message;

fn changes(n: usize) -> String {
    super::style::plural(n, "change", "changes")
}

/// Icon and text for a state.
pub fn label(
    state: &Connectivity,
    fmt_time: impl Fn(Timestamp) -> String,
) -> (&'static str, String) {
    match state {
        Connectivity::LocalOnly => ("⌂", "Local only".into()),
        Connectivity::Checking => ("…", "Checking…".into()),
        Connectivity::Online => ("✓", "Online".into()),
        Connectivity::Syncing { pending } => {
            ("↻", format!("Syncing · {} pending", changes(*pending)))
        }
        Connectivity::Offline { since, pending: 0 } => {
            ("⚠", format!("Offline since {}", fmt_time(*since)))
        }
        Connectivity::Offline { since, pending } => (
            "⚠",
            format!(
                "Offline since {} · {} waiting",
                fmt_time(*since),
                changes(*pending)
            ),
        ),
        Connectivity::Delayed {
            provider,
            until,
            pending,
        } => {
            let mut text = format!(
                "Sync delayed by {provider}'s rate limit until {}",
                fmt_time(*until)
            );
            if *pending > 0 {
                text = format!("{text} · {} waiting", changes(*pending));
            }
            ("⏸", text)
        }
        Connectivity::ProviderError {
            kind: ErrorKind::Auth,
            provider,
            message,
        } => (
            "✖",
            format!("{provider} rejected the credentials: {message} · Open account settings"),
        ),
        Connectivity::ProviderError {
            kind: ErrorKind::Service,
            provider,
            message,
        } => ("✖", format!("{provider} error: {message} · Retry now")),
    }
}

/// What clicking the bar does.
pub fn on_click(state: &Connectivity) -> Option<Message> {
    match state {
        Connectivity::Offline { .. }
        | Connectivity::ProviderError {
            kind: ErrorKind::Service,
            ..
        } => Some(Message::RetryNow),
        Connectivity::ProviderError {
            kind: ErrorKind::Auth,
            ..
        } => Some(Message::OpenSettings),
        _ => None,
    }
}

/// The bar's text (its sign may be drawn on a touch screen).
pub fn text(state: &Connectivity, time: TimeFormat) -> String {
    let (icon, label) = label(state, |t| time.clock(t));
    format!("{icon} {label}")
}

pub fn bar<'a>(state: &Connectivity, time: TimeFormat) -> Element<'a, Message> {
    let (icon, label) = label(state, |t| time.clock(t));
    let click = on_click(state);
    let inner: Element<'a, Message> = if icon == "⚠" && style::is_touch() {
        let text = style::warning(label, style::STYLE.small_text_size);
        style::field(text).on_press_maybe(click).boxed()
    } else {
        let content = text(state, time);
        match click {
            Some(click) => style::link(content, Some(click)).boxed(),
            None => style::small(content).boxed(),
        }
    };
    // Fills the rest of the footer, the status at its right edge.
    container(inner)
        .width(Length::Fill)
        .align_x(iced::alignment::Horizontal::Right)
        .boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(state: &Connectivity) -> String {
        label(state, |d| d.strftime("%H:%M").to_string()).1
    }

    #[test]
    fn every_state_has_text() {
        let since: Timestamp = "2026-11-02T10:42:00Z".parse().unwrap();
        assert_eq!(t(&Connectivity::Online), "Online");
        let delayed = |pending| Connectivity::Delayed {
            provider: "Clockify".into(),
            until: "2026-01-01T11:05:00Z".parse().unwrap(),
            pending,
        };
        assert_eq!(
            t(&delayed(2)),
            "Sync delayed by Clockify's rate limit until 11:05 · 2 changes waiting"
        );
        assert_eq!(
            t(&delayed(0)),
            "Sync delayed by Clockify's rate limit until 11:05"
        );
        assert!(on_click(&delayed(2)).is_none(), "retrying would not help");
        assert_eq!(t(&Connectivity::LocalOnly), "Local only");
        assert_eq!(t(&Connectivity::Checking), "Checking…");
        assert_eq!(
            t(&Connectivity::Syncing { pending: 3 }),
            "Syncing · 3 changes pending"
        );
        assert_eq!(
            t(&Connectivity::Offline { since, pending: 3 }),
            "Offline since 10:42 · 3 changes waiting"
        );
        assert_eq!(
            t(&Connectivity::Offline { since, pending: 1 }),
            "Offline since 10:42 · 1 change waiting"
        );
        let service = Connectivity::ProviderError {
            kind: ErrorKind::Service,
            provider: "Jibble".into(),
            message: "502 Bad Gateway".into(),
        };
        assert!(t(&service).starts_with("Jibble error: 502 Bad Gateway"));
        assert!(!t(&service).contains("Offline"));
        let auth = Connectivity::ProviderError {
            kind: ErrorKind::Auth,
            provider: "Jibble".into(),
            message: "invalid token".into(),
        };
        assert!(t(&auth).contains("Jibble rejected the credentials"));
    }

    #[test]
    fn clicks_retry_or_open_settings() {
        let since = Timestamp::now();
        assert!(matches!(
            on_click(&Connectivity::Offline { since, pending: 0 }),
            Some(Message::RetryNow)
        ));
        let auth = Connectivity::ProviderError {
            kind: ErrorKind::Auth,
            provider: "J".into(),
            message: "x".into(),
        };
        assert!(matches!(on_click(&auth), Some(Message::OpenSettings)));
        assert!(on_click(&Connectivity::Online).is_none());
        assert!(on_click(&Connectivity::LocalOnly).is_none());
    }

    #[test]
    fn clicking_offline_bar_emits_retry() {
        let state = Connectivity::Offline {
            since: Timestamp::now(),
            pending: 2,
        };
        let mut ui = iced_test::simulator(bar(&state, TimeFormat::default()));
        let (_, label) = label(&state, |t| TimeFormat::default().clock(t));
        ui.click(format!("⚠ {label}").as_str()).unwrap();
        assert!(matches!(
            ui.into_messages().collect::<Vec<_>>().as_slice(),
            [Message::RetryNow]
        ));
    }

    #[test]
    fn bar_renders_each_state() {
        for state in [
            Connectivity::LocalOnly,
            Connectivity::Checking,
            Connectivity::Online,
            Connectivity::Syncing { pending: 2 },
        ] {
            let (icon, label) = label(&state, |t| TimeFormat::default().clock(t));
            let mut ui = iced_test::simulator(bar(&state, TimeFormat::default()));
            assert!(
                ui.find(format!("{icon} {label}").as_str()).is_ok(),
                "{label}"
            );
        }
    }
}
