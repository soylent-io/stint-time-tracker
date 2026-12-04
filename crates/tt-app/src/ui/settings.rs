//! Settings window: general settings and accounts.

use iced::widget::{
    Row, button, checkbox, column, container, pick_list, row, rule, scrollable, text_input,
};
use iced::{Alignment, Element, Length};
use tt_core::idle::{IdleAction, Trigger};
use tt_core::local_only::LocalItem;
use tt_core::model::AccountId;
use tt_core::settings::{Settings, ThemePreference};
use tt_core::worker::{AccountView, AppState};

use super::connect::{self, Flow};
use super::style::{STYLE, body, dialog_button, dialog_buttons, small, title, with_tooltip};
use crate::app::{Message, Owner, StatusSetting};

pub const SHOW_TIME: &str = "Show time in menu bar";
pub const SHOW_SECONDS: &str = "Show seconds";
pub const SHOW_PROJECT: &str = "Show project name in menu bar";
pub const USE_BREAKS: &str = "Use breaks";
/// The Away section's help text, in the order of the action drop-down.
pub const IDLE_HELP: &str = "Ask: stop at the event and ask on return. Pause: stop, then continue on the return. \
     Stop: stop at the event. Notify: keep running, notify once";
pub const IDLE_AS_BREAK: &str = "Record idle time as break (Ask and Pause)";

pub struct SettingsView<'a> {
    pub settings: &'a Settings,
    /// macOS: offer "Menu bar only".
    pub menu_bar_only_setting: bool,
    /// The tray shows text next to its icon: offer the status text settings.
    pub status_settings: bool,
    /// Why input idle time cannot be read, if it cannot.
    pub idle_unavailable: Option<&'a str>,
    /// The current provider records breaks: offer "Use breaks".
    pub breaks_supported: bool,
    /// No tray icon: why, and how to get one.
    pub tray_hint: Option<String>,
    pub start_at_login_error: Option<&'a str>,
    pub save_error: Option<&'a str>,
    pub core: &'a AppState,
    /// "Add account" / re-enter credentials flow, when open.
    pub flow: Option<&'a Flow>,
    pub confirm_remove: Option<AccountId>,
    pub local_kind: LocalItem,
    pub local_name: &'a str,
    pub notice: Option<&'a str>,
}

fn settings_connect(msg: connect::Msg) -> Message {
    Message::Connect(Owner::Settings, msg)
}

fn general<'a>(view: &SettingsView<'a>) -> Element<'a, Message> {
    let mut col = column![
        title("General"),
        checkbox(view.settings.start_at_login)
            .label("Start at login")
            .on_toggle(Message::StartAtLoginToggled)
            .text_size(STYLE.text_size),
        row![
            body("Theme"),
            pick_list(
                ThemePreference::ALL,
                Some(view.settings.theme),
                Message::ThemeChanged
            )
            .text_size(STYLE.text_size),
        ]
        .spacing(STYLE.spacing)
        .align_y(Alignment::Center),
    ]
    .spacing(STYLE.spacing);
    if view.menu_bar_only_setting {
        col = col.push(
            checkbox(view.settings.menu_bar_only)
                .label("Menu bar only (no Dock icon while windows are closed)")
                .on_toggle(Message::MenuBarOnlyToggled)
                .text_size(STYLE.text_size),
        );
    }
    if view.breaks_supported {
        col = col.push(
            checkbox(view.settings.use_breaks)
                .label(USE_BREAKS)
                .on_toggle(Message::UseBreaks)
                .text_size(STYLE.text_size),
        );
    }
    if view.status_settings {
        let toggle = |label, on, setting| {
            checkbox(on)
                .label(label)
                .on_toggle(move |on| Message::StatusSetting(setting, on))
                .text_size(STYLE.text_size)
        };
        let s = view.settings;
        col = col.push(toggle(SHOW_TIME, s.show_time, StatusSetting::ShowTime));
        if s.show_time {
            col = col
                .push(toggle(
                    SHOW_SECONDS,
                    s.show_seconds,
                    StatusSetting::ShowSeconds,
                ))
                .push(toggle(
                    SHOW_PROJECT,
                    s.show_project,
                    StatusSetting::ShowProject,
                ));
        }
    }
    if let Some(hint) = &view.tray_hint {
        col = col.push(small(hint.clone()));
    }
    if let Some(error) = view.save_error {
        col = col.push(small(format!("Could not save settings: {error}")));
    }
    if let Some(error) = view.start_at_login_error {
        col = col.push(small(format!("Could not update login items: {error}")));
    }
    col.into()
}

/// An entry of the account selector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountChoice {
    Local,
    Account(AccountId, String),
    AddNew,
}

pub const LOCAL: &str = "Local";
/// Label of the account selector.
pub const ACCOUNT_LABEL: &str = "Account";
pub const ADD_NEW: &str = "Add new…";
pub const REFRESH_CATALOG_TIP: &str =
    "The catalog also refreshes when the account becomes current, with Refresh and every hour.";

impl std::fmt::Display for AccountChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Local => LOCAL,
            Self::Account(_, label) => label,
            Self::AddNew => ADD_NEW,
        })
    }
}

impl AccountChoice {
    /// "Clockify — Ann · Acme", marked when it needs attention.
    pub fn of(a: &AccountView) -> Self {
        let identity = &a.account.identity;
        let mut label = format!(
            "{} — {} · {}",
            a.account.display_name, identity.person, identity.organization
        );
        if a.account.needs_attention.is_some() {
            label.push_str(" ⚠");
        }
        Self::Account(a.account.id, label)
    }
}

/// The current account, or Local.
pub fn current_choice(core: &AppState) -> AccountChoice {
    core.accounts
        .iter()
        .find(|a| a.current)
        .map_or(AccountChoice::Local, AccountChoice::of)
}

/// Local, the accounts, then Add new… (when providers are available).
pub fn account_selector<'a, M: Clone + 'a>(
    core: &AppState,
    selected: Option<AccountChoice>,
    on_choose: impl Fn(AccountChoice) -> M + 'a,
) -> Element<'a, M> {
    let mut choices = vec![AccountChoice::Local];
    choices.extend(core.accounts.iter().map(AccountChoice::of));
    if !core.providers.is_empty() {
        choices.push(AccountChoice::AddNew);
    }
    labeled(
        ACCOUNT_LABEL,
        pick_list(choices, selected, on_choose)
            .placeholder("Choose…")
            .text_size(STYLE.text_size),
    )
    .into()
}

/// Remove confirmation text: names lost changes before anything is deleted.
pub fn remove_question(account: &AccountView) -> String {
    let name = &account.account.display_name;
    match account.pending {
        0 => format!("Remove {name}? Entries stay on this computer."),
        1 => {
            format!("Remove {name}? 1 unsynced change will be lost. Entries stay on this computer.")
        }
        n => format!(
            "Remove {name}? {n} unsynced changes will be lost. Entries stay on this computer."
        ),
    }
}

fn account_row<'a>(view: &SettingsView<'a>, a: &'a AccountView) -> Element<'a, Message> {
    let identity = &a.account.identity;
    let mut col = column![].spacing(4);
    for warning in &identity.warnings {
        col = col.push(small(format!("⚠ {warning}")));
    }
    if let Some(reason) = &a.account.needs_attention {
        col = col.push(
            row![
                small(format!("⚠ Needs attention: {reason}")),
                button(small("Enter new credentials")).on_press(Message::Reconnect(a.account.id)),
            ]
            .spacing(STYLE.spacing)
            .align_y(Alignment::Center),
        );
    }
    let modes = view
        .core
        .providers
        .iter()
        .find(|p| p.kind == a.account.kind)
        .map_or_default(|p| p.capabilities.sync_modes.clone());
    if modes.len() > 1 {
        let id = a.account.id;
        col = col.push(
            row![
                small("Default sync mode"),
                pick_list(modes, Some(a.account.default_sync_mode), move |m| {
                    Message::DefaultSyncMode(id, m)
                })
                .text_size(STYLE.small_text_size),
            ]
            .spacing(STYLE.spacing)
            .align_y(Alignment::Center),
        );
    }
    if view.confirm_remove == Some(a.account.id) {
        col = col.push(
            column![
                small(remove_question(a)),
                dialog_buttons([
                    dialog_button("Remove", Some(Message::ConfirmRemove(a.account.id)))
                        .style(button::danger),
                    dialog_button("Cancel", Some(Message::AskRemove(None))),
                ]),
            ]
            .spacing(STYLE.spacing),
        );
    } else {
        col = col.push(
            row![
                with_tooltip(
                    button(small("Refresh catalog")).on_press(Message::RefreshCatalog),
                    REFRESH_CATALOG_TIP,
                ),
                button(small("Remove")).on_press(Message::AskRemove(Some(a.account.id))),
            ]
            .spacing(STYLE.spacing),
        );
    }
    col.into()
}

fn local_catalog<'a>(view: &SettingsView<'a>) -> Element<'a, Message> {
    let c = &view.core.catalog;
    let names = |items: Vec<&'a str>| {
        if items.is_empty() {
            "none".to_owned()
        } else {
            items.join(", ")
        }
    };
    column![
        body("Local clients, projects and activities"),
        small(format!(
            "Clients: {}",
            names(c.clients.iter().map(|x| x.name.as_str()).collect())
        )),
        small(format!(
            "Projects: {}",
            names(c.projects.iter().map(|x| x.name.as_str()).collect())
        )),
        small(format!(
            "Activities: {}",
            names(c.activities.iter().map(|x| x.name.as_str()).collect())
        )),
        row![
            pick_list(
                LocalItem::ALL,
                Some(view.local_kind),
                Message::LocalKindChanged
            )
            .text_size(STYLE.small_text_size),
            text_input("Name", view.local_name)
                .size(STYLE.small_text_size)
                .on_input(Message::LocalNameChanged)
                .on_submit(Message::AddLocalItem),
            button(small("Add")).on_press_maybe(
                (!view.local_name.trim().is_empty()).then_some(Message::AddLocalItem)
            ),
        ]
        .spacing(STYLE.spacing)
        .align_y(Alignment::Center),
    ]
    .spacing(4)
    .into()
}

/// The account selector, then the selected account's details and actions
/// (Local: its catalog editor).
fn accounts<'a>(view: &SettingsView<'a>) -> Element<'a, Message> {
    let core = view.core;
    let mut col = column![
        title("Accounts"),
        account_selector(core, Some(current_choice(core)), |c| {
            Message::ChooseAccount(Owner::Settings, c)
        }),
    ]
    .spacing(STYLE.spacing);
    let current = core.accounts.iter().find(|a| a.current);
    col = col.push(match current {
        Some(a) => account_row(view, a),
        None => local_catalog(view),
    });
    if core.providers.is_empty() {
        col = col.push(small("No online providers are available in this version."));
    }
    col.into()
}

/// "Add account" / re-enter credentials as a dialog: the provider drop-down
/// or the connect steps, with Cancel.
fn connect_dialog<'a>(flow: &'a Flow, core: &'a AppState) -> Element<'a, Message> {
    let steps: Element<'a, Message> = if flow.step == connect::Step::Choose {
        column![
            title("Add account"),
            connect::picker(&core.providers, settings_connect),
            dialog_buttons([dialog_button("Cancel", Some(Message::CancelConnect))]),
        ]
        .spacing(STYLE.spacing)
        .into()
    } else {
        connect::view(
            flow,
            &core.providers,
            Some(Message::CancelConnect),
            settings_connect,
        )
    };
    super::style::dialog(scrollable(
        iced::widget::container(steps).padding([0.0, STYLE.spacing]),
    ))
    .into()
}

/// Threshold choices in minutes (range 1–120).
pub const IDLE_THRESHOLDS: [u32; 12] = [1, 2, 3, 5, 10, 15, 20, 30, 45, 60, 90, 120];
pub const IDLE_UNAVAILABLE: &str = "Idle detection unavailable";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Minutes(pub u32);

impl std::fmt::Display for Minutes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} min", self.0)
    }
}

/// `presets` with `current` added when it is not one of them, in order.
pub(super) fn minute_choices(presets: &[u32], current: u32) -> Vec<Minutes> {
    let mut all = presets.to_vec();
    if !all.contains(&current) {
        all.push(current);
        all.sort_unstable();
    }
    all.into_iter().map(Minutes).collect()
}

/// A setting's label in a fixed-width column, then its control.
pub(super) fn labeled<'a, M: 'a>(label: &'a str, control: impl Into<Element<'a, M>>) -> Row<'a, M> {
    row![body(label).width(Length::Fixed(150.0)), control.into()]
        .spacing(STYLE.spacing)
        .align_y(Alignment::Center)
}

fn idle<'a>(view: &SettingsView<'a>) -> Element<'a, Message> {
    let settings = &view.settings.idle;
    let thresholds = minute_choices(&IDLE_THRESHOLDS, settings.threshold_minutes);
    let action = |label, trigger, value| {
        labeled(
            label,
            pick_list(IdleAction::ALL, Some(value), move |a| {
                Message::IdleAction(trigger, a)
            })
            .text_size(STYLE.text_size),
        )
    };
    // In the order they usually happen; only Idle waits for its time.
    let mut col = column![
        title("Away from the computer"),
        action("Idle", Trigger::Inactivity, settings.inactivity)
            .push(body("after"))
            .push(
                pick_list(thresholds, Some(Minutes(settings.threshold_minutes)), |m| {
                    Message::IdleThreshold(m.0)
                })
                .text_size(STYLE.text_size),
            ),
        action("Screen lock", Trigger::Lock, settings.lock),
        action("Sleep", Trigger::Sleep, settings.sleep),
        small(IDLE_HELP),
    ]
    .spacing(STYLE.spacing);
    if view.breaks_supported && view.settings.use_breaks {
        col = col.push(
            checkbox(settings.record_as_break)
                .label(IDLE_AS_BREAK)
                .on_toggle(Message::IdleAsBreak)
                .text_size(STYLE.text_size),
        );
        if settings.record_as_break {
            col = col.push(small(
                "Idle time becomes a break instead of a gap. Unpaid breaks are not paid time.",
            ));
        }
    }
    if let Some(reason) = view.idle_unavailable {
        col = col.push(small(format!(
            "{IDLE_UNAVAILABLE}: {reason}. Sleep and screen lock still apply."
        )));
    }
    col.into()
}

/// Widget id of the scrolled Settings content.
pub const SETTINGS_CONTENT_ID: &str = "settings-content";

pub fn window<'a>(view: &SettingsView<'a>) -> Element<'a, Message> {
    let mut col = column![
        general(view),
        rule::horizontal(1),
        idle(view),
        rule::horizontal(1),
        super::pomodoro::settings(
            &view.settings.pomodoro,
            view.breaks_supported && view.settings.use_breaks,
            Message::Pomodoro
        ),
        rule::horizontal(1),
        accounts(view)
    ]
    .spacing(STYLE.spacing * 2.0);
    if let Some(notice) = view.notice {
        col = col.push(super::notice_row(notice));
    }
    // The same edge gap above the first and below the last section as in
    // the main window.
    let content = container(
        scrollable(container(col.padding([STYLE.edge, STYLE.padding])).id(SETTINGS_CONTENT_ID))
            .height(Length::Fill),
    );
    super::style::modal(content, view.flow.map(|f| connect_dialog(f, view.core)))
}
