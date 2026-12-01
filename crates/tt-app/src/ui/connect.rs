//! The shared "connect a provider" flow: choose → steps, link and credential
//! fields → verify → "Connected as", default sync mode and warnings → save.
//! Used by the welcome dialog and by "Add account" in settings. Nothing is
//! saved until verification succeeded and the user finishes.

use std::fmt;

use iced::widget::{button, column, pick_list, row, text_input};
use iced::{Alignment, Element};
use tt_core::model::{AccountId, Identity, ProviderKind, SyncMode};
use tt_core::provider::Credentials;
use tt_core::registry::ProviderInfo;
use tt_core::worker::{Command, VerifyFailure};

use super::style::{STYLE, body, small, title};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Step {
    /// Pick a provider.
    #[default]
    Choose,
    Credentials {
        kind: ProviderKind,
        verifying: bool,
        error: Option<VerifyFailure>,
    },
    Verified {
        kind: ProviderKind,
        identity: Identity,
        mode: SyncMode,
        saving: bool,
        error: Option<String>,
    },
}

/// State of one connect flow. `Debug` never prints credential values.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Flow {
    pub step: Step,
    values: Credentials,
    /// Re-entering credentials for an account that needs attention.
    pub replace: Option<AccountId>,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Msg {
    Choose(ProviderKind),
    Field(String, String),
    Verify,
    Back,
    Mode(SyncMode),
    Finish,
    OpenLink(String),
}

impl fmt::Debug for Msg {
    /// Field values may be secrets: only the key is printed.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Choose(k) => write!(f, "Choose({k})"),
            Self::Field(key, _) => write!(f, "Field({key}, <redacted>)"),
            Self::Verify => f.write_str("Verify"),
            Self::Back => f.write_str("Back"),
            Self::Mode(m) => write!(f, "Mode({m:?})"),
            Self::Finish => f.write_str("Finish"),
            Self::OpenLink(url) => write!(f, "OpenLink({url})"),
        }
    }
}

/// What the app must do after a flow update.
// Short-lived return value; boxing `Command` would buy nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Output {
    None,
    Send(Command),
    OpenUrl(String),
}

impl Flow {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts at the credentials of `kind` (e.g. re-entering credentials).
    pub fn for_kind(kind: ProviderKind, replace: Option<AccountId>) -> Self {
        Self {
            step: Step::Credentials {
                kind,
                verifying: false,
                error: None,
            },
            values: Credentials::new(),
            replace,
        }
    }

    pub fn is_saving(&self) -> bool {
        matches!(self.step, Step::Verified { saving: true, .. })
    }

    pub fn update(&mut self, msg: Msg, providers: &[ProviderInfo]) -> Output {
        match (msg, &mut self.step) {
            (Msg::Choose(kind), _) => {
                self.values.clear();
                self.step = Step::Credentials {
                    kind,
                    verifying: false,
                    error: None,
                };
            }
            (Msg::Field(key, value), step) => {
                if let Step::Credentials { error, .. } = step {
                    *error = None;
                }
                self.values.insert(key, value);
            }
            (
                Msg::Verify,
                Step::Credentials {
                    kind,
                    verifying,
                    error,
                },
            ) => {
                if *verifying || !all_filled(providers, kind, &self.values) {
                    return Output::None;
                }
                *verifying = true;
                *error = None;
                return Output::Send(Command::VerifyCredentials {
                    kind: kind.clone(),
                    credentials: self.values.clone(),
                });
            }
            (Msg::Back, _) if self.replace.is_none() => {
                self.values.clear();
                self.step = Step::Choose;
            }
            (Msg::Mode(m), Step::Verified { mode, .. }) => *mode = m,
            (
                Msg::Finish,
                Step::Verified {
                    kind,
                    identity,
                    mode,
                    saving: saving @ false,
                    error,
                },
            ) => {
                *saving = true;
                *error = None;
                return Output::Send(Command::AddAccount {
                    kind: kind.clone(),
                    credentials: self.values.clone(),
                    identity: identity.clone(),
                    default_sync_mode: *mode,
                    replace: self.replace,
                });
            }
            (Msg::OpenLink(url), _) => return Output::OpenUrl(url),
            _ => {}
        }
        Output::None
    }

    /// Core answered a verification; ignored unless this flow is waiting for it.
    pub fn verified(
        &mut self,
        kind: &ProviderKind,
        result: Result<Identity, VerifyFailure>,
        providers: &[ProviderInfo],
    ) {
        if !matches!(&self.step, Step::Credentials { kind: k, verifying: true, .. } if k == kind) {
            return;
        }
        self.step = match result {
            Ok(identity) => Step::Verified {
                kind: kind.clone(),
                identity,
                mode: ProviderInfo::find(providers, kind)
                    .and_then(|p| p.capabilities.sync_modes.first().copied())
                    .unwrap_or_default(),
                saving: false,
                error: None,
            },
            Err(failure) => Step::Credentials {
                kind: kind.clone(),
                verifying: false,
                error: Some(failure),
            },
        };
    }

    /// Saving the account failed (e.g. no credential store); ignored unless
    /// this flow is saving. Returns whether it was.
    pub fn save_failed(&mut self, message: &str) -> bool {
        let Step::Verified {
            saving: saving @ true,
            error,
            ..
        } = &mut self.step
        else {
            return false;
        };
        *saving = false;
        *error = Some(message.to_owned());
        true
    }
}

fn all_filled(providers: &[ProviderInfo], kind: &ProviderKind, values: &Credentials) -> bool {
    ProviderInfo::find(providers, kind).is_some_and(|p| {
        p.setup
            .fields
            .iter()
            .all(|f| values.get(&f.key).is_some_and(|v| !v.trim().is_empty()))
    })
}

/// One "Connect <provider>" button per provider.
pub fn choices<'a, M: Clone + 'a>(
    providers: &'a [ProviderInfo],
    wrap: impl Fn(Msg) -> M + 'a,
) -> Vec<Element<'a, M>> {
    providers
        .iter()
        .map(|p| {
            button(body(format!("Connect {}", p.setup.display_name)))
                .on_press(wrap(Msg::Choose(p.kind.clone())))
                .into()
        })
        .collect()
}

/// The steps after "Choose" (the choice list is rendered by the caller).
pub fn view<'a, M: Clone + 'a>(
    flow: &'a Flow,
    providers: &'a [ProviderInfo],
    wrap: impl Fn(Msg) -> M + Copy + 'a,
) -> Element<'a, M> {
    let kind = match &flow.step {
        Step::Choose => return column![].into(),
        Step::Credentials { kind, .. } | Step::Verified { kind, .. } => kind,
    };
    let Some(p) = ProviderInfo::find(providers, kind) else {
        return body("Unknown provider").into();
    };
    let mut col =
        column![title(format!("Connect {}", p.setup.display_name))].spacing(STYLE.spacing);
    let mut buttons = row![].spacing(STYLE.spacing);
    if flow.replace.is_none() {
        buttons = buttons.push(button(body("Back")).on_press(wrap(Msg::Back)));
    }
    match &flow.step {
        Step::Choose => {}
        Step::Credentials {
            verifying, error, ..
        } => {
            for (i, step) in p.setup.steps.iter().enumerate() {
                col = col.push(body(format!("{}. {step}", i + 1)));
            }
            if let Some(url) = &p.setup.credentials_url {
                col = col.push(
                    button(small(url.as_str()))
                        .style(button::text)
                        .on_press(wrap(Msg::OpenLink(url.clone()))),
                );
            }
            for field in &p.setup.fields {
                let value = flow.values.get(&field.key).map_or("", String::as_str);
                let key = field.key.clone();
                let mut input = text_input(&field.label, value)
                    .secure(field.secret)
                    .size(STYLE.text_size)
                    .on_input(move |v| wrap(Msg::Field(key.clone(), v)));
                if !*verifying {
                    input = input.on_submit(wrap(Msg::Verify));
                }
                col = col.push(column![small(field.label.as_str()), input].spacing(2));
            }
            let name = &p.setup.display_name;
            if let Some(failure) = error {
                col = col.push(body(if failure.network {
                    format!(
                        "Could not reach {name}: {}. Check the connection and try again.",
                        failure.message
                    )
                } else {
                    format!("{name} rejected the credentials: {}", failure.message)
                }));
            }
            let label = match (verifying, error) {
                (true, _) => "Verifying…",
                (false, Some(f)) if f.network => "Retry",
                _ => "Verify",
            };
            let can_verify = !*verifying && all_filled(providers, kind, &flow.values);
            buttons = buttons
                .push(button(body(label)).on_press_maybe(can_verify.then(|| wrap(Msg::Verify))));
        }
        Step::Verified {
            identity,
            mode,
            saving,
            error,
            ..
        } => {
            col = col.push(body(format!(
                "Connected as {} · {}",
                identity.person, identity.organization
            )));
            if p.capabilities.sync_modes.len() > 1 {
                col = col.push(
                    row![
                        body("Default sync mode"),
                        pick_list(p.capabilities.sync_modes.clone(), Some(*mode), move |m| {
                            wrap(Msg::Mode(m))
                        })
                        .text_size(STYLE.text_size),
                    ]
                    .spacing(STYLE.spacing)
                    .align_y(Alignment::Center),
                );
            }
            for warning in &identity.warnings {
                col = col.push(body(format!("⚠ {warning}")));
            }
            if let Some(e) = error {
                col = col.push(body(format!("Could not save the account: {e}")));
            }
            buttons = buttons.push(
                button(body(if *saving { "Saving…" } else { "Finish" }))
                    .on_press_maybe((!*saving).then(|| wrap(Msg::Finish))),
            );
        }
    }
    col.push(buttons).into()
}

#[cfg(test)]
mod tests {
    use tt_core::provider::{Capabilities, CredentialField, SetupInfo};

    use super::*;

    fn providers(modes: Vec<SyncMode>) -> Vec<ProviderInfo> {
        vec![ProviderInfo {
            kind: ProviderKind::new("fake"),
            setup: SetupInfo {
                display_name: "Fake".into(),
                steps: vec!["Open admin".into()],
                credentials_url: Some("https://fake.example".into()),
                fields: vec![
                    CredentialField {
                        key: "id".into(),
                        label: "Client ID".into(),
                        secret: false,
                    },
                    CredentialField {
                        key: "secret".into(),
                        label: "Client secret".into(),
                        secret: true,
                    },
                ],
            },
            capabilities: Capabilities {
                sync_modes: modes,
                ..Capabilities::default()
            },
        }]
    }

    fn kind() -> ProviderKind {
        ProviderKind::new("fake")
    }

    #[test]
    fn verify_needs_all_fields_and_sends_once() {
        let p = providers(vec![SyncMode::Timer]);
        let mut flow = Flow::new();
        flow.update(Msg::Choose(kind()), &p);
        flow.update(Msg::Field("id".into(), "abc".into()), &p);
        assert_eq!(flow.update(Msg::Verify, &p), Output::None);
        flow.update(Msg::Field("secret".into(), "xyz".into()), &p);
        let Output::Send(Command::VerifyCredentials { credentials, .. }) =
            flow.update(Msg::Verify, &p)
        else {
            panic!("verify not sent");
        };
        assert_eq!(credentials.0.get("secret").map(String::as_str), Some("xyz"));
        assert_eq!(
            flow.update(Msg::Verify, &p),
            Output::None,
            "no double submit"
        );
    }

    #[test]
    fn verified_offers_mode_then_finish_saves() {
        let p = providers(vec![SyncMode::ClockInOut, SyncMode::HourEntry]);
        let mut flow = Flow::for_kind(kind(), None);
        flow.update(Msg::Field("id".into(), "a".into()), &p);
        flow.update(Msg::Field("secret".into(), "b".into()), &p);
        flow.update(Msg::Verify, &p);
        flow.verified(
            &kind(),
            Ok(Identity {
                person: "Ada".into(),
                organization: "Org".into(),
                warnings: vec![],
            }),
            &p,
        );
        assert!(matches!(
            flow.step,
            Step::Verified {
                mode: SyncMode::ClockInOut,
                ..
            }
        ));
        flow.update(Msg::Mode(SyncMode::HourEntry), &p);
        let Output::Send(Command::AddAccount {
            default_sync_mode,
            identity,
            ..
        }) = flow.update(Msg::Finish, &p)
        else {
            panic!("not saved");
        };
        assert_eq!(default_sync_mode, SyncMode::HourEntry);
        assert_eq!(identity.person, "Ada");
        assert!(flow.is_saving());
        flow.save_failed("no keychain");
        assert!(
            matches!(&flow.step, Step::Verified { error: Some(e), saving: false, .. } if e == "no keychain")
        );
    }

    #[test]
    fn failed_verification_then_back_returns_to_choices() {
        let p = providers(vec![SyncMode::Timer]);
        let mut flow = Flow::new();
        flow.update(Msg::Choose(kind()), &p);
        flow.update(Msg::Field("id".into(), "a".into()), &p);
        flow.update(Msg::Field("secret".into(), "b".into()), &p);
        flow.update(Msg::Verify, &p);
        flow.verified(
            &kind(),
            Err(VerifyFailure {
                message: "bad".into(),
                network: false,
            }),
            &p,
        );
        assert!(matches!(
            &flow.step,
            Step::Credentials {
                error: Some(_),
                verifying: false,
                ..
            }
        ));
        flow.update(Msg::Back, &p);
        assert_eq!(flow.step, Step::Choose);
        assert!(flow.values.is_empty(), "nothing kept");
    }

    #[test]
    fn debug_never_prints_values() {
        let msg = Msg::Field("secret".into(), "hunter2".into());
        assert!(!format!("{msg:?}").contains("hunter2"));
        let mut flow = Flow::new();
        flow.values.insert("secret".into(), "hunter2".into());
        assert!(!format!("{flow:?}").contains("hunter2"));
    }

    #[test]
    fn link_opens_url() {
        let p = providers(vec![SyncMode::Timer]);
        assert_eq!(
            Flow::new().update(Msg::OpenLink("https://x".into()), &p),
            Output::OpenUrl("https://x".into())
        );
    }
}
