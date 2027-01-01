//! Settings window: general settings and accounts.

use iced::widget::Widget as _;
use iced::widget::{Row, button, column, container, row, rule, scrollable};
use iced::{Alignment, Element, Length};
use tt_core::idle::{AtEvent, AwayAction, OnReturn, THRESHOLD_MINUTES, Trigger};
use tt_core::model::AccountId;
use tt_core::month::WorkDay;
use tt_core::os::Os;
use tt_core::settings::{Settings, ThemePreference};
use tt_core::worker::{AccountView, AppState};

use super::connect::{self, Flow};
use super::local_catalog;
use super::style::{
    PerStyle, STYLE, body, body_button, check, dialog_button, dialog_buttons, dimmed_drop_down,
    disabled, drop_down, drop_down_width, flow, is_touch, label_width, labeled, labeled_row, small,
    small_button, text_width, this_device, title, warning,
};
use crate::app::{Message, Owner, StatusSetting};

pub const SHOW_TIME: &str = "Show time in menu bar";
pub const SHOW_SECONDS: &str = "Show seconds";
pub const SHOW_PROJECT: &str = "Show project name in menu bar";
/// Label of the working day's length (with the experimental goal).
pub const WORK_DAY: &str = "Working day";
pub const AUTO_UPDATE_CHECK: &str = "Check for updates automatically";
pub const USE_BREAKS: &str = "Use breaks";
pub const ON_RETURN: &str = "On return";
/// Before the idle threshold.
pub const AFTER: &str = "After";
/// Widget id of the "Away from the computer" section.
pub const AWAY_ID: &str = "settings-away";

/// The Settings window's smallest width: the widest Away row (Idle, with
/// "120 min") on one line in this OS's font and text size, plus the padding
/// and a pixel to spare (text laid out in exactly its width may wrap).
pub fn min_width() -> f32 {
    static WIDTH: PerStyle = PerStyle::new();
    WIDTH.get_or_init(|| {
        let text = |s| text_width(s, STYLE.text_size);
        let idle_row = label_width()
            + drop_down_width(&AtEvent::ALL)
            + text(ON_RETURN)
            + drop_down_width(&OnReturn::ALL)
            + text(AFTER)
            + drop_down_width(&minute_choices(&IDLE_THRESHOLDS, 120))
            + 5.0 * STYLE.spacing;
        (idle_row + 2.0 * STYLE.padding + 1.0).ceil()
    })
}

/// The Settings window's width when it opens.
pub fn width() -> f32 {
    min_width() + 20.0
}
pub const NOTIFICATIONS_OFF: &str = "Notifications are off for Stint: it does not tell when a Pomodoro phase or a break ends. Allow them in this device's settings.";
pub const IDLE_AS_BREAK: &str =
    "Record idle time as break (Stop, then Ask to continue or Continue)";

#[allow(clippy::struct_excessive_bools)] // independent flags
pub struct SettingsView<'a> {
    pub settings: &'a Settings,
    /// Mobile has no start at login and no "Away from the computer"; only
    /// macOS has "Menu bar only".
    pub os: Os,
    /// The tray shows text next to its icon: offer the status text settings.
    pub status_settings: bool,
    /// Why input idle time cannot be read, if it cannot.
    pub idle_unavailable: Option<&'a str>,
    /// The phone's user does not allow notifications.
    pub notifications_off: bool,
    /// The current provider records breaks: offer "Use breaks".
    pub breaks_supported: bool,
    /// No tray icon: why, and how to get one.
    pub tray_hint: Option<String>,
    /// The app updates itself (not on mobile).
    pub updates: bool,
    pub start_at_login_error: Option<&'a str>,
    pub save_error: Option<&'a str>,
    pub core: &'a AppState,
    /// "Add account" / re-enter credentials flow, when open.
    pub flow: Option<&'a Flow>,
    pub confirm_remove: Option<AccountId>,
    pub local_catalog: &'a local_catalog::LocalCatalog,
    pub notice: Option<&'a str>,
}

fn settings_connect(msg: connect::Msg) -> Message {
    Message::Connect(Owner::Settings, msg)
}

fn general<'a>(view: &SettingsView<'a>) -> Element<'a, Message> {
    let start_at_login = (!view.os.is_mobile()).then(|| {
        check(
            view.settings.start_at_login,
            "Start at login",
            STYLE.text_size,
            Message::StartAtLoginToggled,
        )
    });
    let mut col = column![
        title("General"),
        start_at_login,
        labeled(
            "Theme",
            drop_down(
                ThemePreference::ALL,
                Some(view.settings.theme),
                Message::ThemeChanged
            ),
        ),
    ]
    .spacing(STYLE.spacing);
    if let Some(work_day) = view.settings.experimental.goal() {
        let current = work_day.minutes();
        let lengths: Vec<_> = with_current(&WORK_DAYS, current)
            .into_iter()
            .map(WorkDay)
            .collect();
        col = col.push(labeled(
            WORK_DAY,
            drop_down(lengths, Some(WorkDay(current)), Message::WorkDayChanged),
        ));
    }
    if view.os == Os::MacOs {
        col = col.push(check(
            view.settings.menu_bar_only,
            "Menu bar only (no Dock icon while windows are closed)",
            STYLE.text_size,
            Message::MenuBarOnlyToggled,
        ));
    }
    if view.breaks_supported {
        col = col.push(check(
            view.settings.use_breaks,
            USE_BREAKS,
            STYLE.text_size,
            Message::UseBreaks,
        ));
    }
    if view.status_settings {
        let toggle = |label, on, setting| {
            check(on, label, STYLE.text_size, move |on| {
                Message::StatusSetting(setting, on)
            })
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
    if view.updates {
        col = col.push(
            row![
                check(
                    view.settings.auto_update_check,
                    AUTO_UPDATE_CHECK,
                    STYLE.text_size,
                    Message::AutoUpdateCheck,
                ),
                small_button(super::update::CHECK).on_press(Message::CheckForUpdates),
            ]
            .spacing(STYLE.spacing)
            .align_y(Alignment::Center)
            .boxed(),
        );
    }
    if view.notifications_off {
        col = col.push(warning(NOTIFICATIONS_OFF, STYLE.small_text_size));
    }
    if let Some(hint) = &view.tray_hint {
        col = col.push(small(hint.clone()).boxed());
    }
    if let Some(error) = view.save_error {
        col = col.push(small(format!("Could not save settings: {error}")).boxed());
    }
    if let Some(error) = view.start_at_login_error {
        col = col.push(small(format!("Could not update login items: {error}")).boxed());
    }
    col.boxed()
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
            label.push_str(if is_touch() {
                " (needs attention)"
            } else {
                " ⚠"
            });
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
) -> Row<Element<'a, M>> {
    let mut choices = vec![AccountChoice::Local];
    choices.extend(core.accounts.iter().map(AccountChoice::of));
    if !core.providers.is_empty() {
        choices.push(AccountChoice::AddNew);
    }
    labeled_row(
        ACCOUNT_LABEL,
        drop_down(choices, selected, on_choose).placeholder("Choose…"),
    )
}

/// Remove confirmation text: names lost changes before anything is deleted.
pub fn remove_question(account: &AccountView) -> String {
    let name = &account.account.display_name;
    let stay = format!("Entries stay on {}.", this_device());
    match account.pending {
        0 => format!("Remove {name}? {stay}"),
        1 => format!("Remove {name}? 1 unsynced change will be lost. {stay}"),
        n => format!("Remove {name}? {n} unsynced changes will be lost. {stay}"),
    }
}

fn account_row<'a>(view: &SettingsView<'a>, a: &'a AccountView) -> Element<'a, Message> {
    let identity = &a.account.identity;
    let mut col: iced::widget::Column<Element<'a, Message>> = column![].spacing(4);
    for text in &identity.warnings {
        col = col.push(warning(text, STYLE.small_text_size));
    }
    if let Some(reason) = &a.account.needs_attention {
        col = col.push(flow(
            row![
                warning(format!("Needs attention: {reason}"), STYLE.small_text_size),
                small_button("Enter new credentials").on_press(Message::Reconnect(a.account.id)),
            ]
            .spacing(STYLE.spacing)
            .align_y(Alignment::Center),
        ));
    }
    let modes = view
        .core
        .providers
        .iter()
        .find(|p| p.kind == a.account.kind)
        .map_or_default(|p| p.capabilities.sync_modes.clone());
    if modes.len() > 1 {
        let id = a.account.id;
        col = col.push(labeled(
            "Default sync mode",
            drop_down(modes, Some(a.account.default_sync_mode), move |m| {
                Message::DefaultSyncMode(id, m)
            }),
        ));
    }
    if view.confirm_remove == Some(a.account.id) {
        col = col.push(
            column![
                small(remove_question(a)),
                dialog_buttons([
                    dialog_button("Cancel", Some(Message::AskRemove(None))),
                    dialog_button("Remove", Some(Message::ConfirmRemove(a.account.id)))
                        .style(button::danger),
                ]),
            ]
            .spacing(STYLE.spacing)
            .boxed(),
        );
    }
    col.boxed()
}

/// The account selector with the current account's Remove button, then
/// the account's details and actions.
fn accounts<'a>(view: &SettingsView<'a>) -> Element<'a, Message> {
    let core = view.core;
    let current = core.accounts.iter().find(|a| a.current);
    let selector = account_selector(core, Some(current_choice(core)), |c| {
        Message::ChooseAccount(Owner::Settings, c)
    })
    // Not while the remove question below offers its own Remove.
    .push(
        current
            .filter(|a| view.confirm_remove != Some(a.account.id))
            .map(|a| body_button("Remove").on_press(Message::AskRemove(Some(a.account.id))))
            .boxed(),
    );
    let mut col = column![title("Accounts"), flow(selector)]
        .push(current.map(|a| account_row(view, a)).boxed())
        .spacing(STYLE.spacing);
    if core.providers.is_empty() {
        col = col.push(small("No online providers are available in this version.").boxed());
    }
    col.boxed()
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
        .boxed()
    } else {
        connect::view(
            flow,
            &core.providers,
            Some(Message::CancelConnect),
            settings_connect,
        )
    };
    super::style::tall_dialog(steps).boxed()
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

/// Working day lengths in minutes: 4 to 12 hours.
const WORK_DAYS: [u32; 12] = [240, 300, 360, 390, 420, 450, 480, 510, 540, 600, 660, 720];

/// `presets` with `current` added when it is not one of them, in order.
fn with_current(presets: &[u32], current: u32) -> Vec<u32> {
    let mut all = presets.to_vec();
    if !all.contains(&current) {
        all.push(current);
        all.sort_unstable();
    }
    all
}

/// [`with_current`] as minutes.
pub(super) fn minute_choices(presets: &[u32], current: u32) -> Vec<Minutes> {
    with_current(presets, current)
        .into_iter()
        .map(Minutes)
        .collect()
}

/// A trigger's line: its at-event drop-down, "On return" (disabled while
/// the event is ignored), then `more`.
fn away_row<'a>(
    label: &'a str,
    trigger: Trigger,
    action: AwayAction,
    more: Option<Row<Element<'a, Message>>>,
) -> Row<Element<'a, Message>> {
    let send = move |action| Message::AwayAction(trigger, action);
    let on_return = drop_down(OnReturn::ALL, Some(action.on_return), move |on_return| {
        send(AwayAction {
            on_return,
            ..action
        })
    });
    let on_return = if action.stops() {
        on_return.boxed()
    } else {
        disabled(on_return.style(dimmed_drop_down))
    };
    labeled_row(
        label,
        drop_down(AtEvent::ALL, Some(action.at_event), move |at_event| {
            send(AwayAction { at_event, ..action })
        }),
    )
    .push(body(ON_RETURN).boxed())
    .push(on_return)
    .push(more.boxed())
}

fn idle<'a>(view: &SettingsView<'a>) -> Element<'a, Message> {
    let settings = &view.settings.idle;
    // As applied: a value outside 1–120 from the file counts as its bound
    // (and the smallest window width allows for "120 min" at most).
    let threshold = settings
        .threshold_minutes
        .clamp(*THRESHOLD_MINUTES.start(), *THRESHOLD_MINUTES.end());
    let thresholds = minute_choices(&IDLE_THRESHOLDS, threshold);
    // In the order they usually happen; only Idle waits for its time.
    let mut col = column![
        title("Away from the computer"),
        away_row(
            "Idle",
            Trigger::Inactivity,
            settings.inactivity,
            Some(
                row![
                    body(AFTER),
                    drop_down(thresholds, Some(Minutes(threshold)), |m| {
                        Message::IdleThreshold(m.0)
                    }),
                ]
                .spacing(STYLE.spacing)
                .align_y(Alignment::Center)
            ),
        ),
        away_row("Screen lock", Trigger::Lock, settings.lock, None),
        away_row("Sleep", Trigger::Sleep, settings.sleep, None),
    ]
    .spacing(STYLE.spacing);
    if view.breaks_supported && view.settings.use_breaks {
        col = col.push(check(
            settings.record_as_break,
            IDLE_AS_BREAK,
            STYLE.text_size,
            Message::IdleAsBreak,
        ));
        if settings.record_as_break {
            col = col.push(
                small(
                    "Idle time becomes a break instead of a gap. Unpaid breaks are not paid time.",
                )
                .boxed(),
            );
        }
    }
    if let Some(reason) = view.idle_unavailable {
        col = col.push(
            small(format!(
                "{IDLE_UNAVAILABLE}: {reason}. Sleep and screen lock still apply."
            ))
            .boxed(),
        );
    }
    container(col).id(AWAY_ID).boxed()
}

/// Widget id of the scrolled Settings content.
pub const SETTINGS_CONTENT_ID: &str = "settings-content";

pub fn window<'a>(view: &SettingsView<'a>) -> Element<'a, Message> {
    let gap = STYLE.spacing * 2.0;
    let away =
        (!view.os.is_mobile()).then(|| column![idle(view), rule::horizontal(1)].spacing(gap));
    let mut col = column![
        general(view),
        rule::horizontal(1),
        away,
        super::pomodoro::settings(
            &view.settings.pomodoro,
            view.breaks_supported && view.settings.use_breaks,
            Message::Pomodoro
        ),
        rule::horizontal(1),
        accounts(view)
    ]
    .spacing(gap);
    // Local items are offered while no account is current (Local).
    if current_choice(view.core) == AccountChoice::Local {
        col = col.push(rule::horizontal(1).boxed()).push(
            view.local_catalog
                .section(&view.core.catalog, Message::LocalCatalog),
        );
    }
    // The main screen of a phone has no About.
    if view.os.is_mobile() {
        col = col
            .push(rule::horizontal(1).boxed())
            .push(super::style::link(super::about::TITLE, Some(Message::OpenAbout)).boxed());
    }
    if let Some(notice) = view.notice {
        col = col.push(super::notice_row(notice));
    }
    // The same edge gap above the first and below the last section as in
    // the main window.
    let content = container(
        scrollable(container(col.padding([STYLE.edge, STYLE.padding])).id(SETTINGS_CONTENT_ID))
            .height(Length::Fill),
    );
    // A project's name edited in place: Escape or a click elsewhere.
    let content = super::inline_edit::root(content, view.local_catalog.open_editor(), |serial| {
        Message::LocalCatalog(local_catalog::Msg::CancelProject(serial))
    });
    let dialog = view.flow.map(|f| connect_dialog(f, view.core)).or_else(|| {
        view.local_catalog
            .dialog(&view.core.catalog, Message::LocalCatalog)
    });
    super::style::modal(content, dialog)
}
