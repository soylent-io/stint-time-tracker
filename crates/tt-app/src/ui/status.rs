//! Connection status bar at the top of the main window: icon + text for each
//! state (never color alone). Clicking it while Offline or on a provider error
//! retries at once; rejected credentials open the account settings.

use chrono::{DateTime, Local, Utc};
use iced::widget::{button, container, text};
use iced::{Element, Length};
use tt_core::sync::connectivity::{Connectivity, ErrorKind};

use super::style::STYLE;
use crate::app::Message;

fn changes(n: usize) -> String {
    super::style::plural(n, "change", "changes")
}

fn local_time(t: DateTime<Utc>) -> String {
    t.with_timezone(&Local).format("%H:%M").to_string()
}

/// Icon and text for a state.
pub fn label(
    state: &Connectivity,
    fmt_time: impl Fn(DateTime<Utc>) -> String,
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

pub fn bar<'a>(state: &Connectivity) -> Element<'a, Message> {
    let (icon, label) = label(state, local_time);
    let content = text(format!("{icon} {label}")).size(STYLE.small_text_size);
    let click = on_click(state);
    let inner: Element<'a, Message> = if click.is_some() {
        button(content)
            .style(button::text)
            .padding(0)
            .on_press_maybe(click)
            .into()
    } else {
        content.into()
    };
    container(inner).width(Length::Fill).into()
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    fn t(state: &Connectivity) -> String {
        label(state, |d| d.format("%H:%M").to_string()).1
    }

    #[test]
    fn every_state_has_text() {
        let since = Utc.with_ymd_and_hms(2026, 11, 2, 10, 42, 0).unwrap();
        assert_eq!(t(&Connectivity::Online), "Online");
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
        let since = Utc::now();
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
            since: Utc::now(),
            pending: 2,
        };
        let mut ui = iced_test::simulator(bar(&state));
        let (_, label) = label(&state, local_time);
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
            let (icon, label) = label(&state, local_time);
            let mut ui = iced_test::simulator(bar(&state));
            assert!(
                ui.find(format!("{icon} {label}").as_str()).is_ok(),
                "{label}"
            );
        }
    }
}
