//! The shared "connect a provider" flow: choose → steps, link and credential
//! fields → verify → "Connected as", organization (when there are several),
//! default sync mode and warnings → save.
//! Used by the welcome dialog and by "Add account" in settings. Nothing is
//! saved until verification succeeded and the user finishes.

use std::fmt;

use iced::widget::{button, column, pick_list, row, text_input};
use iced::{Alignment, Element};
use tt_core::model::{
    AccountId, Identity, ORGANIZATION_KEY, OrganizationChoice, ProviderKind, SyncMode,
};
use tt_core::provider::{CredentialField, Credentials};
use tt_core::registry::ProviderInfo;
use tt_core::worker::{Command, VerifyFailure};

use super::style::{STYLE, body, dialog_button, dialog_buttons, small, title};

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
        /// Picked from `identity.organizations`; preset when there is one.
        organization: Option<OrganizationChoice>,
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
    /// The replaced account's organization: the only one offered, since its
    /// synced entries belong to it.
    keep_organization: Option<String>,
    /// The provider's warnings about the credentials as typed.
    warnings: Vec<String>,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Msg {
    Choose(ProviderKind),
    Field(String, String),
    Verify,
    Back,
    Mode(SyncMode),
    Organization(OrganizationChoice),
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
            Self::Organization(o) => write!(f, "Organization({})", o.id),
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
            keep_organization: None,
            warnings: Vec::new(),
        }
    }

    /// Offers only `organization` when the credentials reach several.
    #[must_use]
    pub fn keeping_organization(mut self, organization: String) -> Self {
        self.keep_organization = Some(organization);
        self
    }

    pub fn is_saving(&self) -> bool {
        matches!(self.step, Step::Verified { saving: true, .. })
    }

    pub fn update(&mut self, msg: Msg, providers: &[ProviderInfo]) -> Output {
        match (msg, &mut self.step) {
            (Msg::Choose(kind), _) => {
                self.values.clear();
                self.warnings.clear();
                self.step = Step::Credentials {
                    kind,
                    verifying: false,
                    error: None,
                };
            }
            (Msg::Field(key, value), step) => {
                self.values.insert(key, value);
                if let Step::Credentials { kind, error, .. } = step {
                    *error = None;
                    self.warnings = ProviderInfo::find(providers, kind)
                        .map_or_default(|p| p.credential_warnings.warnings(&self.values));
                }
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
                self.warnings.clear();
                self.step = Step::Choose;
            }
            (Msg::Mode(m), Step::Verified { mode, .. }) => *mode = m,
            (Msg::Organization(o), Step::Verified { organization, .. }) => *organization = Some(o),
            (
                Msg::Finish,
                Step::Verified {
                    kind,
                    identity,
                    organization,
                    mode,
                    saving: saving @ false,
                    error,
                },
            ) => {
                let Some(identity) = chosen_identity(identity, organization.as_ref()) else {
                    return Output::None;
                };
                if let Some(org) = organization {
                    self.values.insert(ORGANIZATION_KEY.into(), org.id.clone());
                }
                *saving = true;
                *error = None;
                return Output::Send(Command::AddAccount {
                    kind: kind.clone(),
                    credentials: self.values.clone(),
                    identity,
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
        let result = result.and_then(|mut identity| {
            if let Some(keep) = &self.keep_organization
                && !identity.organizations.is_empty()
            {
                identity.organizations.retain(|o| &o.name == keep);
                if identity.organizations.is_empty() {
                    return Err(VerifyFailure {
                        message: format!(
                            "these credentials have no access to {keep} (if it was renamed, remove the account and add it again); add another organization as a new account"
                        ),
                        network: false,
                    });
                }
            }
            Ok(identity)
        });
        self.step = match result {
            Ok(identity) => Step::Verified {
                kind: kind.clone(),
                organization: match identity.organizations.as_slice() {
                    [only] => Some(only.clone()),
                    _ => None,
                },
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

/// Label and placeholder of the provider drop-down.
pub const PROVIDER_LABEL: &str = "Provider";
const CHOOSE_PROVIDER: &str = "Choose a provider";

/// A provider in the drop-down, shown by its display name.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ProviderChoice {
    kind: ProviderKind,
    name: String,
}

impl fmt::Display for ProviderChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name)
    }
}

/// The drop-down entries, sorted by display name (ignoring case).
fn provider_choices(providers: &[ProviderInfo]) -> Vec<ProviderChoice> {
    let mut choices: Vec<_> = providers
        .iter()
        .map(|p| ProviderChoice {
            kind: p.kind.clone(),
            name: p.setup.display_name.clone(),
        })
        .collect();
    choices.sort_by_cached_key(|c| c.name.to_lowercase());
    choices
}

/// "Provider" with a drop-down of the providers; picking one chooses it.
pub fn picker<'a, M: Clone + 'a>(
    providers: &[ProviderInfo],
    wrap: impl Fn(Msg) -> M + 'a,
) -> Element<'a, M> {
    row![
        body(PROVIDER_LABEL),
        pick_list(
            provider_choices(providers),
            None::<ProviderChoice>,
            move |c| { wrap(Msg::Choose(c.kind)) }
        )
        .placeholder(CHOOSE_PROVIDER)
        .text_size(STYLE.text_size),
    ]
    .spacing(STYLE.spacing)
    .align_y(Alignment::Center)
    .into()
}

fn failure_text(name: &str, failure: &VerifyFailure) -> String {
    if failure.network {
        format!(
            "Could not reach {name}: {}. Check the connection and try again.",
            failure.message
        )
    } else {
        format!("{name} rejected the credentials: {}", failure.message)
    }
}

/// The identity to save: with the picked organization when there was a
/// choice; `None` while the choice is missing.
fn chosen_identity(
    identity: &Identity,
    organization: Option<&OrganizationChoice>,
) -> Option<Identity> {
    if identity.organizations.is_empty() {
        return Some(identity.clone());
    }
    let org = organization?;
    Some(Identity {
        person: identity.person.clone(),
        organization: org.name.clone(),
        warnings: [identity.warnings.as_slice(), &org.warnings].concat(),
        organizations: Vec::new(),
    })
}

fn connected_as(identity: &Identity) -> String {
    if identity.organization.is_empty() {
        format!("Connected as {}", identity.person)
    } else {
        format!(
            "Connected as {} · {}",
            identity.person, identity.organization
        )
    }
}

/// A control with its label in front.
fn labeled<'a, M: 'a>(label: &'a str, control: impl Into<Element<'a, M>>) -> Element<'a, M> {
    row![body(label), control.into()]
        .spacing(STYLE.spacing)
        .align_y(Alignment::Center)
        .into()
}

/// One credential field with its label; Enter verifies unless verifying.
fn credential_input<'a, M: Clone + 'a>(
    flow: &'a Flow,
    field: &'a CredentialField,
    verifying: bool,
    wrap: impl Fn(Msg) -> M + Copy + 'a,
) -> Element<'a, M> {
    let value = flow.values.get(&field.key).map_or("", String::as_str);
    let key = field.key.clone();
    let mut input = text_input(&field.label, value)
        .secure(field.secret)
        .size(STYLE.text_size)
        .on_input(move |v| wrap(Msg::Field(key.clone(), v)));
    if !verifying {
        input = input.on_submit(wrap(Msg::Verify));
    }
    column![small(field.label.as_str()), input]
        .spacing(super::style::LINE_GAP)
        .into()
}

/// The steps after "Choose" (the choice list is rendered by the caller);
/// `cancel` adds Cancel to the button row.
pub fn view<'a, M: Clone + 'a>(
    flow: &'a Flow,
    providers: &'a [ProviderInfo],
    cancel: Option<M>,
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
    let back = flow
        .replace
        .is_none()
        .then(|| dialog_button("Back", Some(wrap(Msg::Back))));
    let next = match &flow.step {
        // Handled above.
        Step::Choose => return col.into(),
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
                col = col.push(credential_input(flow, field, *verifying, wrap));
            }
            for warning in &flow.warnings {
                col = col.push(body(format!("⚠ {warning}")));
            }
            if let Some(failure) = error {
                col = col.push(body(failure_text(&p.setup.display_name, failure)));
            }
            let label = match (verifying, error) {
                (true, _) => "Verifying…",
                (false, Some(f)) if f.network => "Retry",
                _ => "Verify",
            };
            let can_verify = !*verifying && all_filled(providers, kind, &flow.values);
            dialog_button(label, can_verify.then(|| wrap(Msg::Verify)))
        }
        Step::Verified {
            identity,
            organization,
            mode,
            saving,
            error,
            ..
        } => {
            // Name and warnings follow the picked organization.
            let chosen = chosen_identity(identity, organization.as_ref());
            let shown = chosen.as_ref().unwrap_or(identity);
            col = col.push(body(connected_as(shown)));
            if identity.organizations.len() > 1 {
                col = col.push(labeled(
                    "Organization",
                    pick_list(
                        identity.organizations.clone(),
                        organization.clone(),
                        move |o| wrap(Msg::Organization(o)),
                    )
                    .placeholder("Choose…")
                    .text_size(STYLE.text_size),
                ));
            }
            if p.capabilities.sync_modes.len() > 1 {
                col = col.push(labeled(
                    "Default sync mode",
                    pick_list(p.capabilities.sync_modes.clone(), Some(*mode), move |m| {
                        wrap(Msg::Mode(m))
                    })
                    .text_size(STYLE.text_size),
                ));
            }
            for warning in &shown.warnings {
                col = col.push(body(format!("⚠ {warning}")));
            }
            if let Some(e) = error {
                col = col.push(body(format!("Could not save the account: {e}")));
            }
            dialog_button(
                if *saving { "Saving…" } else { "Finish" },
                (!*saving && chosen.is_some()).then(|| wrap(Msg::Finish)),
            )
        }
    };
    let cancel = cancel.map(|c| dialog_button("Cancel", Some(c)));
    col.push(dialog_buttons(
        [back, Some(next), cancel].into_iter().flatten(),
    ))
    .into()
}

#[cfg(test)]
mod tests {
    use tt_core::provider::{Capabilities, SetupInfo};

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
            credential_warnings: tt_core::registry::CredentialCheck(|c| {
                c.get("id")
                    .filter(|id| id.starts_with("http://"))
                    .map(|_| "plain http".to_owned())
                    .into_iter()
                    .collect()
            }),
        }]
    }

    #[test]
    fn credential_warnings_follow_the_typed_values() {
        let p = providers(vec![SyncMode::Timer]);
        let mut flow = Flow::new();
        flow.update(Msg::Choose(kind()), &p);
        flow.update(Msg::Field("id".into(), "http://x".into()), &p);
        assert_eq!(flow.warnings, ["plain http"]);
        flow.update(Msg::Field("id".into(), "https://x".into()), &p);
        assert_eq!(flow.warnings, Vec::<String>::new());
        flow.update(Msg::Field("id".into(), "http://x".into()), &p);
        flow.update(Msg::Back, &p);
        assert_eq!(
            flow.warnings,
            Vec::<String>::new(),
            "cleared with the values"
        );
    }

    fn kind() -> ProviderKind {
        ProviderKind::new("fake")
    }

    #[test]
    fn provider_choices_are_sorted_by_name_ignoring_case() {
        let named = |kind: &str, name: &str| {
            let mut p = providers(vec![]).remove(0);
            p.kind = ProviderKind::new(kind);
            p.setup.display_name = name.into();
            p
        };
        let choices = provider_choices(&[
            named("toggl", "Toggl"),
            named("jibble", "Jibble"),
            named("solidtime", "solidtime"),
            named("clockify", "Clockify"),
            named("kimai", "Kimai"),
        ]);
        let labels: Vec<_> = choices.iter().map(ToString::to_string).collect();
        assert_eq!(
            labels,
            ["Clockify", "Jibble", "Kimai", "solidtime", "Toggl"]
        );
        assert_eq!(choices[0].kind, ProviderKind::new("clockify"));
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
                ..Identity::default()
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

    fn org(id: &str, name: &str, warnings: &[&str]) -> OrganizationChoice {
        OrganizationChoice {
            id: id.into(),
            name: name.into(),
            warnings: warnings.iter().map(|w| (*w).to_owned()).collect(),
        }
    }

    /// A flow verified as Ada with these organizations to pick from.
    fn verified_with(p: &[ProviderInfo], organizations: Vec<OrganizationChoice>) -> Flow {
        let mut flow = Flow::for_kind(kind(), None);
        flow.update(Msg::Field("id".into(), "a".into()), p);
        flow.update(Msg::Field("secret".into(), "b".into()), p);
        flow.update(Msg::Verify, p);
        flow.verified(
            &kind(),
            Ok(Identity {
                person: "Ada".into(),
                organizations,
                ..Identity::default()
            }),
            p,
        );
        flow
    }

    fn saved(output: Output) -> (Credentials, Identity) {
        let Output::Send(Command::AddAccount {
            credentials,
            identity,
            ..
        }) = output
        else {
            panic!("not saved");
        };
        (credentials, identity)
    }

    #[test]
    fn several_organizations_need_a_choice_before_saving() {
        let p = providers(vec![SyncMode::Timer]);
        let side = org("o2", "Side", &["Your role is Employee"]);
        let mut flow = verified_with(&p, vec![org("o1", "Acme", &[]), side.clone()]);
        if let Step::Verified { identity, .. } = &mut flow.step {
            identity.warnings = vec!["Unencrypted".into()];
        }
        assert_eq!(flow.update(Msg::Finish, &p), Output::None, "no choice yet");
        flow.update(Msg::Organization(side), &p);
        let (credentials, identity) = saved(flow.update(Msg::Finish, &p));
        assert_eq!(
            credentials.get(ORGANIZATION_KEY).map(String::as_str),
            Some("o2")
        );
        assert_eq!(identity.organization, "Side");
        assert_eq!(identity.warnings, ["Unencrypted", "Your role is Employee"]);
        assert_eq!(identity.organizations, []);
    }

    #[test]
    fn single_organization_is_saved_without_asking() {
        let p = providers(vec![SyncMode::Timer]);
        let mut flow = verified_with(&p, vec![org("o1", "Acme", &[])]);
        let (credentials, identity) = saved(flow.update(Msg::Finish, &p));
        assert_eq!(
            credentials.get(ORGANIZATION_KEY).map(String::as_str),
            Some("o1")
        );
        assert_eq!(identity.organization, "Acme");
    }

    #[test]
    fn reconnecting_offers_only_the_accounts_organization() {
        let p = providers(vec![SyncMode::Timer]);
        let identity = |orgs| Identity {
            person: "Ada".into(),
            organizations: orgs,
            ..Identity::default()
        };
        let verify = |orgs| {
            let mut flow =
                Flow::for_kind(kind(), Some(AccountId::new())).keeping_organization("Side".into());
            flow.update(Msg::Field("id".into(), "a".into()), &p);
            flow.update(Msg::Field("secret".into(), "b".into()), &p);
            flow.update(Msg::Verify, &p);
            flow.verified(&kind(), Ok(identity(orgs)), &p);
            flow
        };
        let mut flow = verify(vec![org("o1", "Acme", &[]), org("o2", "Side", &[])]);
        let (credentials, _) = saved(flow.update(Msg::Finish, &p));
        assert_eq!(
            credentials.get(ORGANIZATION_KEY).map(String::as_str),
            Some("o2")
        );
        let flow = verify(vec![org("o1", "Acme", &[])]);
        assert!(
            matches!(&flow.step, Step::Credentials { error: Some(f), .. } if f.message.contains("no access to Side"))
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
