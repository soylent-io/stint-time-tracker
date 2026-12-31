//! Core worker: a long-lived stream that owns the store, the current provider
//! and all background sync work.
//!
//! The UI receives [`Event::Ready`] with a command sender, then sends
//! [`Command`]s and receives [`Event`]s, mostly [`Event::State`] snapshots.
//! Commands write the local store first and return; provider calls run as
//! spawned jobs whose results come back to the worker, so the UI never waits on
//! the network. Commands are handled in order, so everything sent before
//! [`Command::Quit`] has finished when [`Event::Stopped`] arrives.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::{Stream, StreamExt};
use jiff::Timestamp;
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::breaks;
use crate::catalog;
use crate::clock::{SharedClock, SystemClock};
use crate::edit::{self, EditPreview, LinkedChange};
use crate::history;
use crate::local_only::{self, LocalEdit};
use crate::model::{
    Account, AccountId, Catalog, EntryId, Identity, ProviderKind, SyncMode, TimeEntry,
};
use crate::month;
use crate::provider::{Capabilities, Credentials, DateRange, Provider, ProviderError, RemoteEntry};
use crate::registry::{ProviderInfo, ProviderRegistry};
use crate::secrets::SecretStore;
use crate::settings::{Settings, SettingsStore};
use crate::store::{NameKind, Store, StoreError};
use crate::sync::catchup::{self, CatchUpPlan};
use crate::sync::connectivity::{Connectivity, ErrorKind, OFFLINE_CHECK_EVERY, Reaction, Tracker};
use crate::sync::local::{self, Current};
use crate::sync::{merge, push};
use crate::timer::{self, RecentProject, StartRequest};

/// Regular pull while a window is open or an entry runs.
pub const PULL_EVERY: Duration = Duration::from_mins(5);
/// How long after a push the provider's list may still miss it.
pub const SETTLE: Duration = Duration::from_secs(30);
/// Catalog refresh interval.
pub const CATALOG_EVERY: Duration = Duration::from_hours(1);

/// Replaces every credential value in `text` with `***` (for provider errors
/// during verification, which may echo what the user typed).
pub fn redact(text: &str, credentials: &Credentials) -> String {
    credentials
        .values()
        .filter(|v| !v.is_empty())
        .fold(text.to_owned(), |t, v| t.replace(v.as_str(), "***"))
}

/// A local change to time entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// A running (no end) or finished entry.
    New {
        entry: TimeEntry,
        mode: Option<SyncMode>,
    },
    Stop {
        id: EntryId,
        end: Timestamp,
    },
    /// New values for an entry (validated); `mode` changes its sync mode at
    /// the current provider. Linked changes the provider reports are applied
    /// with it.
    Edit {
        entry: TimeEntry,
        mode: Option<SyncMode>,
        /// The linked changes the user saw; the edit is refused if the
        /// provider now reports others.
        linked: Vec<LinkedChange>,
    },
    Delete(EntryId),
}

/// UI → core requests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Liveness probe; answered with a [`Event::State`] snapshot.
    Ping,
    /// Persist the settings.
    SaveSettings(Settings),
    /// Finish pending work and stop.
    Quit,
    /// The main window opened: refresh a stale connection status, pull regularly.
    WindowOpened,
    /// The main window closed: stop regular pulls.
    WindowClosed,
    /// The phone's user left the app: send what is pending, answered with
    /// [`Event::Flushed`], then pause until [`Command::WindowOpened`].
    Suspended,
    /// The month window opened: load the whole current month and pull it
    /// regularly.
    MonthOpened,
    MonthClosed,
    /// The computer woke or was unlocked.
    SystemWoke,
    /// "Retry now": check the connection and push pending changes.
    RetryNow,
    /// How many history pages (of [`history::PAGE_DAYS`] days, newest
    /// first) the UI shows; newly added pages are pulled from the provider.
    SetHistoryPages(usize),
    /// Pull everything shown and refresh the catalog.
    Refresh,
    /// Check credentials without saving anything; answered with [`Event::Verified`].
    VerifyCredentials {
        kind: ProviderKind,
        credentials: Credentials,
    },
    /// Save verified credentials as a new account (or new credentials for
    /// `replace`) and make it current; answered with [`Event::AccountSaved`] or
    /// [`Event::AccountFailed`].
    AddAccount {
        kind: ProviderKind,
        credentials: Credentials,
        identity: Identity,
        default_sync_mode: SyncMode,
        replace: Option<AccountId>,
    },
    /// `None` = local-only mode. Refused while an entry runs.
    SetCurrentAccount(Option<AccountId>),
    SetDefaultSyncMode(AccountId, SyncMode),
    RemoveAccount(AccountId),
    RefreshCatalog,
    /// Change the local-only catalog.
    EditLocalCatalog(LocalEdit),
    /// Count the entries with this client and, when given, this project;
    /// answered with [`Event::EntryCount`].
    CountEntries {
        client: Option<String>,
        project: Option<String>,
    },
    /// Ask "Sync N entries?" for the current account (from settings).
    OfferCatchUp,
    /// Confirm the catch-up question.
    CatchUp {
        include_unmatched: bool,
    },
    /// "Not now".
    DismissCatchUp,
    Change(Change),
    /// Start an entry; a running entry is stopped at the new start (a switch).
    Start {
        request: StartRequest,
        mode: Option<SyncMode>,
    },
    /// Stop the running entry; `None` = now.
    Stop {
        end: Option<Timestamp>,
    },
    /// Start a new entry now with an earlier entry's names and description.
    StartAgain(EntryId),
    /// Switch from the running work entry to a break of this type at `at`
    /// (`None` = now).
    TakeBreak {
        break_type: String,
        at: Option<Timestamp>,
    },
    /// End the running break at `at` (`None` = now) and resume the work
    /// entry that ended last before it.
    EndBreak {
        at: Option<Timestamp>,
    },
    /// What saving this edit would do; answered with [`Event::EditPreview`].
    PreviewEdit {
        entry: TimeEntry,
        mode: Option<SyncMode>,
    },
    /// Retry a failed entry.
    RetryEntry(EntryId),
}

impl Command {
    /// Writes local data (refused while the store is unavailable).
    fn mutates_store(&self) -> bool {
        matches!(
            self,
            Self::AddAccount { .. }
                | Self::SetCurrentAccount(_)
                | Self::SetDefaultSyncMode(..)
                | Self::RemoveAccount(_)
                | Self::EditLocalCatalog(_)
                | Self::CatchUp { .. }
                | Self::Change(_)
                | Self::Start { .. }
                | Self::Stop { .. }
                | Self::StartAgain(_)
                | Self::TakeBreak { .. }
                | Self::EndBreak { .. }
                | Self::RetryEntry(_)
        )
    }
}

/// The `Sync N entries to <provider>?` question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatchUpOffer {
    pub provider: String,
    pub plan: CatchUpPlan,
}

/// A stored account for display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountView {
    pub account: Account,
    pub current: bool,
    /// Queued changes that removing the account would lose.
    pub pending: usize,
}

/// Snapshot of core state for the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppState {
    /// Number of pings handled so far.
    pub pings: u64,
    /// The local store could not be opened (e.g. created by a newer version);
    /// nothing is saved while set.
    pub store_error: Option<String>,
    pub providers: Vec<ProviderInfo>,
    pub accounts: Vec<AccountView>,
    pub current: Option<AccountId>,
    /// Current provider's name, "Local only" without an account.
    pub provider_name: String,
    pub capabilities: Capabilities,
    /// Current provider's catalog without archived items.
    pub catalog: Arc<Catalog>,
    pub connectivity: Connectivity,
    pub catch_up: Option<CatchUpOffer>,
    /// Entries the last catch-up question for the current account counted,
    /// until they are caught up (kept after "Not now").
    pub catch_up_waiting: usize,
    pub running: Option<TimeEntry>,
    /// End of the latest finished entry (overlap check in the start form).
    pub last_end: Option<Timestamp>,
    /// Entries whose sync to the current account failed.
    pub failed_entries: usize,
    /// Recently used names, most recent first.
    pub recent: Recent,
    /// History pages loaded (see [`Command::SetHistoryPages`]).
    pub history_pages: usize,
    /// Finished entries of the visible range, newest end first.
    pub history: Arc<Vec<TimeEntry>>,
    /// The provider was asked for the whole visible range (always in
    /// local-only mode), so missing entries are really missing.
    pub history_complete: bool,
    /// A pull of the visible range is running.
    pub history_loading: bool,
    /// The current month's entries while the month window is open.
    pub month: Option<MonthEntries>,
}

/// The current month's finished entries, whatever the history shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MonthEntries {
    /// All that end in the month, newest end first.
    pub entries: Arc<Vec<TimeEntry>>,
    /// The whole month was pulled since its window opened and no pull failed
    /// after that (always true without an account); until then entries may be
    /// missing.
    pub complete: bool,
    /// A pull is running or waiting.
    pub loading: bool,
}

/// Up to [`RECENT`] recently used names per field, most recent first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recent {
    pub clients: Vec<String>,
    pub projects: Vec<String>,
    pub activities: Vec<String>,
    /// Client/project/activity combinations (menu bar Start submenu).
    pub combinations: Vec<RecentProject>,
}

/// How many recent client/project/activity combinations the menu bar offers.
pub const RECENT_PROJECTS: usize = 5;

/// How many recent names the selectors show first.
pub const RECENT: usize = 5;

impl Default for AppState {
    fn default() -> Self {
        Self {
            pings: 0,
            store_error: None,
            providers: Vec::new(),
            accounts: Vec::new(),
            current: None,
            provider_name: local_only::DISPLAY_NAME.into(),
            capabilities: Capabilities::default(),
            catalog: Arc::default(),
            connectivity: Connectivity::LocalOnly,
            catch_up: None,
            catch_up_waiting: 0,
            running: None,
            last_end: None,
            failed_entries: 0,
            recent: Recent::default(),
            history_pages: 1,
            history: Arc::default(),
            history_complete: true,
            history_loading: false,
            month: None,
        }
    }
}

/// Why verification failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyFailure {
    pub message: String,
    /// The provider could not be reached (offer to retry).
    pub network: bool,
}

/// Entries (not deleted) with a client and, when given, a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryCount {
    pub client: Option<String>,
    pub project: Option<String>,
    pub count: usize,
}

/// Core → UI events.
#[derive(Debug, Clone)]
pub enum Event {
    Ready(mpsc::UnboundedSender<Command>),
    State(Box<AppState>),
    /// Saving the settings failed; the message is for the user.
    SaveFailed(String),
    Verified {
        kind: ProviderKind,
        result: Result<Identity, VerifyFailure>,
    },
    AccountSaved(AccountId),
    /// The account was not saved; the message is for the user.
    AccountFailed(String),
    /// A command was refused or failed; the message is for the user.
    Notice(String),
    EditPreview(EditPreview),
    /// The answer to [`Command::CountEntries`].
    EntryCount(EntryCount),
    /// After [`Command::Suspended`]: nothing is being sent any more.
    Flushed,
    /// The worker handled [`Command::Quit`]; no more events follow.
    Stopped,
}

/// Everything the worker needs. Cheap to clone.
#[derive(Clone)]
pub struct CoreConfig {
    pub settings: SettingsStore,
    /// `None` = in-memory database (tests).
    pub db_path: Option<PathBuf>,
    pub registry: ProviderRegistry,
    pub secrets: Arc<dyn SecretStore>,
    pub clock: SharedClock,
    /// Watch OS network changes (off in tests).
    pub watch_network: bool,
}

impl CoreConfig {
    pub fn new(
        settings: SettingsStore,
        db_path: Option<PathBuf>,
        registry: ProviderRegistry,
        secrets: Arc<dyn SecretStore>,
    ) -> Self {
        Self {
            settings,
            db_path,
            registry,
            secrets,
            clock: Arc::new(SystemClock),
            watch_network: true,
        }
    }
}

/// Identity for iced's subscription: one worker per settings/db location.
impl std::hash::Hash for CoreConfig {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.settings.hash(state);
        self.db_path.hash(state);
    }
}

/// Results of jobs that belong to the current account session.
enum JobResult {
    Activated {
        account: Account,
        provider: Result<Arc<dyn Provider>, Activation>,
    },
    Pushed(Result<push::PushReport, StoreError>),
    Pulled {
        range: DateRange,
        /// [`Worker::pushes`] when the pull started.
        pushes: u64,
        /// No push within [`SETTLE`] before the pull started.
        settled: bool,
        result: Result<Vec<RemoteEntry>, ProviderError>,
    },
    CatalogFetched(Result<Catalog, ProviderError>),
    Checked(Option<ProviderError>),
}

/// Why an account's provider could not be built.
enum Activation {
    /// No stored credentials: the user must enter them again.
    MissingCredentials,
    /// Keychain or provider unavailable; may pass.
    Unavailable(String),
}

enum Internal {
    /// A session job's result, ignored when the session changed meanwhile.
    Job { generation: u64, result: JobResult },
    Verified {
        kind: ProviderKind,
        result: Result<Identity, ProviderError>,
        credentials: Credentials,
    },
    SecretSaved {
        account: Account,
        replace: bool,
        result: Result<(), String>,
    },
}

struct Live {
    account: Account,
    provider: Arc<dyn Provider>,
}

#[derive(Default)]
struct Timers {
    push: Option<Instant>,
    check: Option<Instant>,
    pull: Option<Instant>,
    catalog: Option<Instant>,
}

impl Timers {
    fn next(&self) -> Option<Instant> {
        [self.push, self.check, self.pull, self.catalog]
            .into_iter()
            .flatten()
            .min()
    }
}

/// One kind of background job: at most one runs; a request while it runs is
/// remembered and served when it finishes.
#[derive(Default)]
struct Job {
    running: bool,
    rerun: bool,
}

impl Job {
    /// `true` when the job should start now.
    fn request(&mut self) -> bool {
        if self.running {
            self.rerun = true;
            false
        } else {
            self.running = true;
            true
        }
    }

    /// Marks the job finished; `true` when it was requested meanwhile.
    fn finish(&mut self) -> bool {
        self.running = false;
        std::mem::take(&mut self.rerun)
    }
}

#[derive(Default)]
struct Jobs {
    push: Job,
    pull: Job,
    catalog: Job,
    check: Job,
    /// Range still to pull (grows until a pull starts).
    pull_pending: Option<DateRange>,
}

/// The main window, as the app tells it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Window {
    Open,
    Closed,
    /// [`Command::Suspended`]: [`Event::Flushed`] is owed.
    Leaving,
    /// Flushed: paused until the return.
    Away,
}

struct Worker {
    config: CoreConfig,
    store: Arc<Mutex<Store>>,
    store_error: Option<String>,
    providers: Vec<ProviderInfo>,
    commands: mpsc::UnboundedReceiver<Command>,
    internal_tx: mpsc::UnboundedSender<Internal>,
    internal_rx: mpsc::UnboundedReceiver<Internal>,
    out: VecDeque<Event>,
    pings: u64,
    /// Current account, once its provider is built.
    live: Option<Live>,
    /// Bumped on every account change; results of older jobs are ignored.
    generation: u64,
    tracker: Tracker,
    /// History pages the UI shows.
    history_pages: usize,
    /// Start of the time pulled without gaps up to now.
    pulled_from: Option<Timestamp>,
    window: Window,
    month_open: bool,
    /// Start of the time pulled up to now since the month window opened;
    /// `None` until then and once a pull fails.
    month_pulled: Option<Timestamp>,
    catch_up: Option<CatchUpOffer>,
    /// See [`AppState::catch_up_waiting`].
    catch_up_waiting: usize,
    /// Ask the catch-up question when the running catalog refresh ends.
    offer_after_catalog: bool,
    jobs: Jobs,
    /// Pushes started so far. A pull that overlapped a push lists a stale
    /// remote state, so its result is dropped and the pull repeated.
    pushes: u64,
    /// When the provider last accepted a change (see [`SETTLE`]).
    pushed_at: Option<Instant>,
    timers: Timers,
    /// Active catalog of the current account (or the local one).
    catalog: Arc<Catalog>,
    network: Option<if_watch::tokio::IfWatcher>,
    last_state: Option<AppState>,
    /// Snapshot parts read from entries, cached by the store's change count.
    cache: Mutex<Option<EntryCache>>,
    stopped: bool,
}

/// Snapshot parts read from entries.
#[derive(Clone)]
struct EntryCache {
    changes: u64,
    from: Timestamp,
    recent: Recent,
    last_end: Option<Timestamp>,
    history: Arc<Vec<TimeEntry>>,
    /// The month's start and entries, while its window is open.
    month: Option<(Timestamp, Arc<Vec<TimeEntry>>)>,
}

const ENTRY_GONE: &str = "The entry no longer exists.";

/// The entry unless it was deleted.
fn live_entry(store: &Store, id: EntryId) -> Result<TimeEntry, Box<dyn std::error::Error>> {
    Ok(store.entry(id)?.filter(|e| !e.deleted).ok_or(ENTRY_GONE)?)
}

fn union(a: DateRange, b: DateRange) -> DateRange {
    DateRange::new(a.start.min(b.start), a.end.max(b.end))
}

impl Worker {
    fn new(config: CoreConfig, commands: mpsc::UnboundedReceiver<Command>) -> Self {
        let (store, store_error) = match config
            .db_path
            .as_deref()
            .map_or_else(Store::open_in_memory, Store::open)
        {
            Ok(store) => (store, None),
            Err(e) => {
                tracing::error!(error = %e, "cannot open the local store; nothing will be saved");
                let fallback = Store::open_in_memory().expect("in-memory store");
                (fallback, Some(e.to_string()))
            }
        };
        let (internal_tx, internal_rx) = mpsc::unbounded_channel();
        let network = if config.watch_network {
            if_watch::tokio::IfWatcher::new()
                .inspect_err(|e| tracing::warn!(error = %e, "network change watcher unavailable"))
                .ok()
        } else {
            None
        };
        let mut worker = Self {
            providers: config.registry.providers(),
            config,
            store: Arc::new(Mutex::new(store)),
            store_error,
            commands,
            internal_tx,
            internal_rx,
            out: VecDeque::new(),
            pings: 0,
            live: None,
            generation: 0,
            tracker: Tracker::new(),
            history_pages: 1,
            pulled_from: None,
            window: Window::Closed,
            month_open: false,
            month_pulled: None,
            catch_up: None,
            catch_up_waiting: 0,
            offer_after_catalog: false,
            jobs: Jobs::default(),
            pushes: 0,
            pushed_at: None,
            timers: Timers::default(),
            catalog: Arc::default(),
            network,
            last_state: None,
            cache: Mutex::default(),
            stopped: false,
        };
        match worker.with_store(Store::current_account) {
            Ok(Some(id)) => worker.activate(id, false),
            Ok(None) => worker.reload_catalog(),
            Err(e) => tracing::error!(error = %e, "reading the current account failed"),
        }
        worker.emit_state();
        worker
    }

    fn with_store<T>(
        &self,
        f: impl FnOnce(&Store) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        f(&self.store.lock().unwrap())
    }

    /// Changes the local-only catalog and shows it; a refusal or store
    /// error becomes a notice.
    fn edit_local_catalog(&mut self, edit: LocalEdit) {
        let result = self.with_store(|s| {
            let mut catalog = s.catalog(AccountId::LOCAL)?;
            let outcome = local_only::edit_local_catalog(&mut catalog, edit);
            if outcome.is_ok() {
                s.replace_catalog(AccountId::LOCAL, &catalog)?;
            }
            Ok(outcome)
        });
        match result {
            Ok(Ok(())) => self.reload_catalog(),
            Ok(Err(refused)) => self.notice(refused),
            Err(e) => self.notice(e.to_string()),
        }
    }

    fn notice(&mut self, message: impl Into<String>) {
        self.out.push_back(Event::Notice(message.into()));
    }

    fn now(&self) -> Timestamp {
        self.config.clock.now()
    }

    /// Handles one command, job result, timer or network hint.
    async fn step(&mut self) {
        // Suspended: whatever is due waits for the return.
        let deadline = self.timers.next().filter(|_| !self.suspended());
        let far = Instant::now() + Duration::from_hours(24 * 365);
        tokio::select! {
            command = self.commands.recv() => match command {
                Some(command) => self.on_command(command),
                None => self.stopped = true,
            },
            Some(result) = self.internal_rx.recv() => self.on_internal(result),
            () = tokio::time::sleep_until(deadline.unwrap_or(far)), if deadline.is_some() => self.on_timer(),
            Some(()) = next_hint(&mut self.network) => self.on_network_hint(),
        }
        if !self.stopped {
            self.emit_state();
        }
        if self.window == Window::Leaving && !self.jobs.push.running {
            self.window = Window::Away;
            self.out.push_back(Event::Flushed);
        }
    }

    fn suspended(&self) -> bool {
        matches!(self.window, Window::Leaving | Window::Away)
    }

    // ---- commands ----

    #[allow(clippy::too_many_lines)] // one arm per command
    fn on_command(&mut self, command: Command) {
        if command.mutates_store()
            && let Some(error) = &self.store_error
        {
            let message = format!("Nothing can be saved: {error}");
            self.notice(message);
            return;
        }
        match command {
            Command::Ping => {
                self.pings += 1;
                // Always answered, even when nothing changed.
                self.last_state = None;
            }
            Command::SaveSettings(settings) => {
                if let Err(e) = self.config.settings.save(&settings) {
                    tracing::error!(error = %e, "saving settings failed");
                    self.out.push_back(Event::SaveFailed(e.to_string()));
                }
            }
            Command::Quit => {
                self.stopped = true;
                self.out.push_back(Event::Stopped);
            }
            Command::WindowOpened => {
                let back = self.suspended();
                self.window = Window::Open;
                if back {
                    // What leaving could not send does not wait any longer.
                    self.make_due_and_push();
                    self.month_pulled = None;
                }
                if self.live.is_some() {
                    if self.tracker.is_stale(self.now()) {
                        self.tracker.begin_visible_check();
                        self.spawn_check();
                    }
                    self.spawn_pull();
                }
            }
            Command::WindowClosed => {
                self.window = Window::Closed;
                if !self.month_open {
                    self.timers.pull = None;
                }
            }
            Command::MonthOpened => {
                self.month_open = true;
                self.pull_all();
            }
            Command::MonthClosed => {
                self.month_open = false;
                if !self.pulls_regularly() {
                    self.timers.pull = None;
                }
            }
            Command::Suspended => {
                self.window = Window::Leaving;
                if !self.tracker.is_offline() {
                    self.make_due_and_push();
                }
            }
            Command::SystemWoke => {
                self.spawn_check();
                if self.pulls_regularly() {
                    self.pull_all();
                }
            }
            Command::RetryNow => {
                if self.live.is_some() {
                    self.tracker.begin_visible_check();
                    self.spawn_check();
                    self.make_due_and_push();
                }
            }
            Command::SetHistoryPages(pages) => {
                let old = self.visible_range();
                self.history_pages = pages.max(1);
                let new = self.visible_range();
                // Only the newly added pages need pulling now.
                if new.start < old.start {
                    self.queue_pull(DateRange::new(new.start, old.start));
                }
            }
            Command::Refresh => {
                // The status shows that something happens.
                if self.live.is_some() {
                    self.tracker.begin_visible_check();
                    self.spawn_check();
                }
                self.pull_all();
                self.spawn_catalog();
            }
            Command::VerifyCredentials { kind, credentials } => {
                self.spawn_verify(kind, credentials);
            }
            Command::AddAccount {
                kind,
                credentials,
                identity,
                default_sync_mode,
                replace,
            } => {
                self.add_account(kind, credentials, identity, default_sync_mode, replace);
            }
            Command::SetCurrentAccount(id) => self.set_current(id),
            Command::SetDefaultSyncMode(id, mode) => {
                if let Err(e) = self.with_store(|s| s.set_default_sync_mode(id, mode)) {
                    self.notice(e.to_string());
                }
                if let Some(live) = self.live.as_mut().filter(|l| l.account.id == id) {
                    live.account.default_sync_mode = mode;
                }
            }
            Command::RemoveAccount(id) => self.remove_account(id),
            Command::RefreshCatalog => self.spawn_catalog(),
            Command::EditLocalCatalog(edit) => self.edit_local_catalog(edit),
            Command::CountEntries { client, project } => {
                match self.with_store(|s| s.count_entries(client.as_deref(), project.as_deref())) {
                    Ok(count) => self.out.push_back(Event::EntryCount(EntryCount {
                        client,
                        project,
                        count,
                    })),
                    Err(e) => self.notice(e.to_string()),
                }
            }
            Command::OfferCatchUp => self.request_catch_up(),
            Command::CatchUp { include_unmatched } => self.catch_up(include_unmatched),
            Command::DismissCatchUp => self.catch_up = None,
            Command::Change(change) => self.change(change),
            Command::PreviewEdit { entry, mode } => {
                let preview = self.with_store(|s| {
                    let before = s.entry(entry.id)?.filter(|e| !e.deleted);
                    before
                        .map(|before| {
                            self.plan_edit(s, s.current_account()?, &before, &entry, mode)
                        })
                        .transpose()
                });
                match preview {
                    Ok(Some(p)) => self.out.push_back(Event::EditPreview(p)),
                    Ok(None) => self.notice(ENTRY_GONE),
                    Err(e) => self.notice(e.to_string()),
                }
            }
            Command::Start { request, mode } => self.start(request, mode),
            Command::Stop { end } => self.stop(end),
            Command::TakeBreak { break_type, at } => {
                let result = self.try_take_break(&self.store.lock().unwrap(), &break_type, at);
                self.after_change(result);
            }
            Command::EndBreak { at } => {
                let result = self.try_end_break(&self.store.lock().unwrap(), at);
                self.after_change(result);
            }
            Command::StartAgain(id) => match self.with_store(|s| s.entry(id)) {
                Ok(Some(e)) if !e.deleted && e.is_break() => {
                    self.notice("Use Take a break to start a break.");
                }
                Ok(Some(e)) if !e.deleted => self.start(StartRequest::again(&e), None),
                Ok(_) => self.notice(ENTRY_GONE),
                Err(e) => self.notice(e.to_string()),
            },
            Command::RetryEntry(id) => {
                if let Some(account) = self.live.as_ref().map(|l| l.account.id) {
                    if let Err(e) = self.with_store(|s| s.retry_entry(id, account)) {
                        self.notice(e.to_string());
                    }
                    self.spawn_push();
                }
            }
        }
    }

    /// The current provider's name and what it supports given its cached
    /// catalog (local-only: everything).
    fn provider_capabilities(&self, account: Option<&Account>) -> (String, Capabilities) {
        let Some(account) = account else {
            return (local_only::DISPLAY_NAME.to_owned(), Capabilities::default());
        };
        let caps =
            catalog::effective_capabilities(self.declared_capabilities(account), &self.catalog);
        (account.display_name.clone(), caps)
    }

    /// What the account's provider declares, without the catalog.
    fn declared_capabilities(&self, account: &Account) -> Capabilities {
        self.live
            .as_ref()
            .filter(|l| l.account.id == account.id)
            .map_or_else(
                || {
                    ProviderInfo::find(&self.providers, &account.kind)
                        .map_or_default(|p| p.capabilities.clone())
                },
                |l| l.provider.capabilities(),
            )
    }

    fn try_start(
        &self,
        store: &Store,
        request: StartRequest,
        mode: Option<SyncMode>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let now = self.now();
        let start = request.start.unwrap_or(now);
        let account = store.current_account_record()?;
        let (provider, caps) = self.provider_capabilities(account.as_ref());
        let mut request = request;
        // An activity only the cached catalog hides (start again, a form
        // filled before a catalog refresh) is left out rather than refused.
        if !caps.activities
            && account
                .as_ref()
                .is_some_and(|a| self.declared_capabilities(a).activities)
        {
            request.activity = None;
        }
        let running = store.running_entry()?;
        timer::check_start(
            &request,
            start,
            now,
            running.map(|r| r.start),
            store.last_end()?,
            &caps,
            &provider,
        )?;
        let current = Current::load(store)?;
        local::record_start(
            store,
            current.as_ref(),
            request.into_entry(start, now),
            mode,
            now,
        )?;
        Ok(())
    }

    /// Linked changes the provider makes for this edit, and the first overlap
    /// with an entry outside them.
    fn plan_edit(
        &self,
        s: &Store,
        account: Option<AccountId>,
        before: &TimeEntry,
        after: &TimeEntry,
        mode: Option<SyncMode>,
    ) -> Result<EditPreview, StoreError> {
        let now = self.now();
        let mut edited = after.clone();
        edited.targets.clone_from(&before.targets);
        if let (Some(t), Some(m)) = (account.and_then(|a| edited.target_mut(a)), mode) {
            t.sync_mode = m;
        }
        // Neighbours touching the old or new times (a second of slack keeps
        // entries that share a boundary).
        let slack = jiff::SignedDuration::from_secs(1);
        let ends = [before.end, after.end].map(|e| e.unwrap_or(now));
        let around = s.entries_in(DateRange::new(
            before.start.min(after.start) - slack,
            ends[0].max(ends[1]) + slack,
        ))?;
        let live = self.live.as_ref().filter(|l| Some(l.account.id) == account);
        let changes = live.map_or_else(Vec::new, |l| {
            l.provider.edit_impact(before, &edited, &around)
        });
        let linked = changes
            .iter()
            .filter_map(|c| {
                around
                    .iter()
                    .find(|e| e.id == c.id)
                    .map(|e| LinkedChange::new(e, c))
            })
            .collect();
        let others: Vec<TimeEntry> = around
            .into_iter()
            .filter(|e| !changes.iter().any(|c| c.id == e.id))
            .collect();
        let allowed = account
            .and_then(|a| edited.target(a))
            .zip(live)
            .is_none_or(|(t, l)| l.provider.allows_overlap(t.sync_mode));
        Ok(EditPreview {
            id: after.id,
            start: after.start,
            end: after.end,
            mode,
            linked,
            overlap: edit::find_overlap(&edited, &others, now, allowed),
        })
    }

    fn try_edit(
        &self,
        store: &Store,
        current: Option<&Current>,
        after: TimeEntry,
        mode: Option<SyncMode>,
        confirmed: &[LinkedChange],
    ) -> Result<(), Box<dyn std::error::Error>> {
        let now = self.now();
        let before = live_entry(store, after.id)?;
        let account = store.current_account_record()?;
        let (provider, caps) = self.provider_capabilities(account.as_ref());
        timer::check_edit(&before, &after, now, &caps, &provider)?;
        if mode.is_some_and(|m| !caps.sync_modes.contains(&m)) {
            return Err(format!("{provider} does not offer that sync mode.").into());
        }
        let plan = self.plan_edit(store, account.map(|a| a.id), &before, &after, mode)?;
        if plan.overlap.as_ref().is_some_and(|o| !o.allowed) {
            return Err(edit::overlap_refused(&provider).into());
        }
        // The same entries moved to the same times (labels may have changed).
        let moves = |l: &[LinkedChange]| -> Vec<_> {
            l.iter().map(|c| (c.id, c.start.1, c.end.1)).collect()
        };
        if moves(&plan.linked) != moves(confirmed) {
            return Err("Other entries changed meanwhile; check the edit again.".into());
        }
        store.tx(|s| {
            local::record_edit(s, current, after, mode, now)?;
            for c in &plan.linked {
                let Some(mut n) = s.entry(c.id)? else {
                    continue;
                };
                (n.start, n.end) = (c.start.1, c.end.1);
                local::record_edit(s, current, n, None, now)?;
            }
            Ok::<_, local::ChangeError>(())
        })?;
        Ok(())
    }

    fn try_delete(
        &self,
        store: &Store,
        current: Option<&Current>,
        id: EntryId,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (provider, caps) = self.provider_capabilities(store.current_account_record()?.as_ref());
        timer::check_delete(&caps, &provider)?;
        local::record_delete(store, current, id, self.now())?;
        Ok(())
    }

    fn try_stop(
        &self,
        store: &Store,
        end: Option<Timestamp>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let now = self.now();
        let end = end.unwrap_or(now);
        let running = store.running_entry()?.ok_or("Nothing is running.")?;
        timer::validate_stop(running.start, end, now)?;
        local::record_stop(store, Current::load(store)?.as_ref(), running.id, end, now)?;
        Ok(())
    }

    fn try_take_break(
        &self,
        store: &Store,
        break_type: &str,
        at: Option<Timestamp>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let now = self.now();
        let start = at.unwrap_or(now);
        let (provider, caps) = self.provider_capabilities(store.current_account_record()?.as_ref());
        if !caps.breaks {
            return Err(format!("{provider} does not record breaks.").into());
        }
        let running = store.running_entry()?.ok_or("Nothing is running.")?;
        if running.is_break() {
            return Err("A break is already running.".into());
        }
        timer::validate_start(start, now, Some(running.start), None)?;
        let current = Current::load(store)?;
        local::record_start(
            store,
            current.as_ref(),
            breaks::entry(break_type, start, now),
            None,
            now,
        )?;
        Ok(())
    }

    fn try_end_break(
        &self,
        store: &Store,
        at: Option<Timestamp>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let now = self.now();
        let end = at.unwrap_or(now);
        let running = store
            .running_entry()?
            .filter(TimeEntry::is_break)
            .ok_or("No break is running.")?;
        timer::validate_stop(running.start, end, now)?;
        let current = Current::load(store)?;
        match store.last_work_before(running.start)? {
            Some(work) => {
                let mode = current
                    .as_ref()
                    .and_then(|c| work.target(c.account))
                    .map(|t| t.sync_mode);
                let request = StartRequest {
                    start: Some(end),
                    ..StartRequest::again(&work)
                };
                self.try_start(store, request, mode)?;
            }
            None => {
                local::record_stop(store, current.as_ref(), running.id, end, now)?;
            }
        }
        Ok(())
    }

    fn start(&mut self, request: StartRequest, mode: Option<SyncMode>) {
        let result = self.try_start(&self.store.lock().unwrap(), request, mode);
        self.after_change(result);
    }

    fn stop(&mut self, end: Option<Timestamp>) {
        let result = self.try_stop(&self.store.lock().unwrap(), end);
        self.after_change(result);
    }

    /// Pushes after a saved change, or tells the user why it was refused.
    fn after_change(&mut self, result: Result<(), Box<dyn std::error::Error>>) {
        match result {
            Ok(()) => self.spawn_push(),
            Err(e) => {
                tracing::warn!(error = %e, "local change refused");
                self.notice(e.to_string());
            }
        }
    }

    fn change(&mut self, change: Change) {
        let now = self.now();
        let result = {
            let store = self.store.lock().unwrap();
            Current::load(&store)
                .map_err(Into::into)
                .and_then(|current| {
                    let current = current.as_ref();
                    match change {
                        Change::Edit {
                            entry,
                            mode,
                            linked,
                        } => self.try_edit(&store, current, entry, mode, &linked),
                        Change::Delete(id) => self.try_delete(&store, current, id),
                        Change::New { entry, mode } => {
                            local::record_new(&store, current, entry, mode)
                                .map(drop)
                                .map_err(Into::into)
                        }
                        Change::Stop { id, end } => {
                            local::record_stop(&store, current, id, end, now)
                                .map(drop)
                                .map_err(Into::into)
                        }
                    }
                })
        };
        self.after_change(result);
    }

    fn add_account(
        &mut self,
        kind: ProviderKind,
        credentials: Credentials,
        identity: Identity,
        mode: SyncMode,
        replace: Option<AccountId>,
    ) {
        let existing = replace.and_then(|id| self.with_store(|s| s.account(id)).ok().flatten());
        let mut account = existing.unwrap_or_else(|| Account {
            id: AccountId::new(),
            display_name: ProviderInfo::find(&self.providers, &kind)
                .map_or_else(|| kind.to_string(), |p| p.setup.display_name.clone()),
            kind,
            identity: Identity::default(),
            default_sync_mode: mode,
            needs_attention: None,
            created_at: self.now(),
        });
        account.identity = identity;
        let secrets = self.config.secrets.clone();
        let tx = self.internal_tx.clone();
        let replace = replace.is_some();
        tokio::spawn(async move {
            let id = account.id;
            let result = tokio::task::spawn_blocking(move || secrets.save(id, &credentials))
                .await
                .map_err(|e| e.to_string())
                .and_then(|r| r.map_err(|e| e.to_string()));
            let _ = tx.send(Internal::SecretSaved {
                account,
                replace,
                result,
            });
        });
    }

    fn set_current(&mut self, id: Option<AccountId>) {
        match self.with_store(Store::running_entry) {
            Ok(Some(_)) => return self.notice("Stop the running entry before switching accounts."),
            Err(e) => return self.notice(e.to_string()),
            Ok(None) => {}
        }
        if let Err(e) = self.with_store(|s| s.set_current_account(id)) {
            return self.notice(e.to_string());
        }
        if let Some(id) = id {
            self.activate(id, true);
        } else {
            self.reset_session();
            self.reload_catalog();
        }
    }

    fn remove_account(&mut self, id: AccountId) {
        if let Err(e) = self.with_store(|s| s.delete_account(id)) {
            return self.notice(e.to_string());
        }
        if self.live.as_ref().is_some_and(|l| l.account.id == id)
            || self
                .with_store(Store::current_account)
                .ok()
                .flatten()
                .is_none()
        {
            self.reset_session();
            self.reload_catalog();
        }
        let secrets = self.config.secrets.clone();
        tokio::task::spawn_blocking(move || {
            if let Err(e) = secrets.delete(id) {
                tracing::error!(error = %e, account = %id, "deleting the account secret failed");
            }
        });
    }

    /// Asks the catch-up question after refreshing the catalog (at once when
    /// it cannot be refreshed).
    fn request_catch_up(&mut self) {
        let Some(account) = self.live.as_ref().map(|l| l.account.id) else {
            return;
        };
        if self.syncing_allowed().is_some() {
            self.offer_after_catalog = true;
            self.spawn_catalog();
        } else {
            self.offer_catch_up(account);
        }
    }

    fn catch_up(&mut self, include_unmatched: bool) {
        self.catch_up = None;
        self.catch_up_waiting = 0;
        let Some(live) = &self.live else { return };
        let account = live.account.id;
        let mode = live
            .provider
            .backfill_sync_mode(live.account.default_sync_mode);
        let breaks = live.provider.capabilities().breaks;
        let result = self.with_store(|s| {
            let catalog = s.catalog(account)?;
            // Re-planned: entries may have changed since the question.
            let plan = catchup::plan(s, account, &catalog, breaks)?;
            catchup::apply(s, &plan, &catalog, mode, include_unmatched)
        });
        match result {
            Ok(n) => {
                tracing::info!(queued = n, "catch-up sync queued");
                self.spawn_push();
            }
            Err(e) => self.notice(e.to_string()),
        }
    }

    // ---- accounts ----

    /// Forgets the current session: provider, connection state, jobs, timers.
    fn reset_session(&mut self) {
        self.generation += 1;
        self.live = None;
        self.tracker = Tracker::new();
        self.catch_up = None;
        self.catch_up_waiting = 0;
        self.offer_after_catalog = false;
        self.timers = Timers::default();
        self.jobs = Jobs::default();
        self.pulled_from = None;
        self.month_pulled = None;
    }

    /// Loads the account's secret and builds its provider in the background.
    fn activate(&mut self, id: AccountId, offer_catch_up: bool) {
        self.reset_session();
        self.offer_after_catalog = offer_catch_up;
        let account = match self.with_store(|s| s.account(id)) {
            Ok(Some(a)) => a,
            Ok(None) => return,
            Err(e) => return self.notice(e.to_string()),
        };
        if let Some(reason) = &account.needs_attention {
            self.tracker.set_error(ErrorKind::Auth, reason.clone());
        }
        self.reload_catalog();
        let secrets = self.config.secrets.clone();
        let registry = self.config.registry.clone();
        self.spawn_job(async move {
            let load = tokio::task::spawn_blocking(move || secrets.load(id)).await;
            let provider = match load {
                Ok(Ok(Some(credentials))) => {
                    registry.create(&account.kind, credentials).ok_or_else(|| {
                        Activation::Unavailable(format!(
                            "{} is not available in this version",
                            account.display_name
                        ))
                    })
                }
                Ok(Ok(None)) => Err(Activation::MissingCredentials),
                Ok(Err(e)) => Err(Activation::Unavailable(e.to_string())),
                Err(e) => Err(Activation::Unavailable(e.to_string())),
            };
            JobResult::Activated { account, provider }
        });
    }

    /// Reloads the cached active catalog of the current account (or the local one).
    fn reload_catalog(&mut self) {
        let result =
            self.with_store(|s| s.catalog(s.current_account()?.unwrap_or(AccountId::LOCAL)));
        match result {
            Ok(catalog) => self.catalog = Arc::new(catalog.active()),
            Err(e) => tracing::error!(error = %e, "reading the catalog failed"),
        }
    }

    // ---- jobs ----

    /// Runs a session job; its result is dropped if the session changes.
    fn spawn_job(&self, job: impl Future<Output = JobResult> + Send + 'static) {
        let (tx, generation) = (self.internal_tx.clone(), self.generation);
        tokio::spawn(async move {
            let result = job.await;
            let _ = tx.send(Internal::Job { generation, result });
        });
    }

    /// While a window shows entries, and while an entry runs at the provider
    /// (to notice it being stopped or switched elsewhere).
    fn pulls_regularly(&self) -> bool {
        self.window == Window::Open || self.month_open || self.runs_remotely()
    }

    /// An entry runs at the current provider (not only locally).
    fn runs_remotely(&self) -> bool {
        let Some(live) = &self.live else { return false };
        let running = self.with_store(Store::running_entry).ok().flatten();
        running
            .and_then(|e| e.target(live.account.id).map(|t| t.sync_mode))
            .is_some_and(|mode| !live.provider.runs_locally(mode))
    }

    /// Provider and account of the current account while syncing is allowed.
    fn syncing_allowed(&self) -> Option<(Arc<dyn Provider>, AccountId)> {
        self.live
            .as_ref()
            .filter(|l| l.account.needs_attention.is_none())
            .map(|l| (l.provider.clone(), l.account.id))
    }

    /// `at` as a timer deadline.
    fn deadline(&self, at: Timestamp) -> Instant {
        Instant::now() + Duration::try_from(at - self.now()).unwrap_or_default()
    }

    /// When a running rate limit ends; requests wait until then.
    fn rate_limit_end(&self) -> Option<Instant> {
        let until = self.tracker.delayed_until(self.now())?;
        Some(self.deadline(until))
    }

    fn spawn_push(&mut self) {
        let Some((provider, account)) = self.syncing_allowed() else {
            return;
        };
        if let Some(end) = self.rate_limit_end() {
            self.timers.push = Some(end);
            return;
        }
        if !self.jobs.push.request() {
            return;
        }
        self.pushes += 1;
        self.timers.push = None;
        let (store, clock) = (self.store.clone(), self.config.clock.clone());
        self.spawn_job(async move {
            JobResult::Pushed(push::push(&store, provider.as_ref(), account, clock.as_ref()).await)
        });
    }

    fn make_due_and_push(&mut self) {
        if let Some(account) = self.live.as_ref().map(|l| l.account.id)
            && let Err(e) = self.with_store(|s| s.make_due(account))
        {
            tracing::error!(error = %e, "rescheduling the queue failed");
        }
        self.spawn_push();
    }

    /// The history pages shown, up to the end of today.
    fn visible_range(&self) -> DateRange {
        history::page_range(
            self.history_pages,
            self.now(),
            &jiff::tz::TimeZone::system(),
        )
    }

    /// The current month's start, while its window is open.
    fn month_start(&self) -> Option<Timestamp> {
        self.month_open
            .then(|| month::start(self.now(), &jiff::tz::TimeZone::system()))
    }

    fn month_is_pulled(&self, start: Timestamp) -> bool {
        self.month_pulled.is_some_and(|p| p <= start)
    }

    /// Pulls the visible range, and the whole month while its window waits
    /// for it. Not every time: a month can take several requests, and some
    /// providers allow few.
    fn spawn_pull(&mut self) {
        let mut range = self.visible_range();
        if let Some(start) = self.month_start()
            && !self.month_is_pulled(start)
        {
            range.start = range.start.min(start);
        }
        self.queue_pull(range);
    }

    /// Pulls everything shown, also a month pulled before.
    fn pull_all(&mut self) {
        self.month_pulled = None;
        self.spawn_pull();
    }

    /// Adds `range` to the next pull and starts it when possible.
    fn queue_pull(&mut self, range: DateRange) {
        self.jobs.pull_pending = Some(self.jobs.pull_pending.map_or(range, |p| union(p, range)));
        self.start_pull();
    }

    /// Starts the pending pull unless a push or pull is running.
    fn start_pull(&mut self) {
        let Some((provider, _)) = self.syncing_allowed() else {
            // Activation or new credentials pull everything again.
            self.jobs.pull_pending = None;
            return;
        };
        if self.suspended() || self.jobs.push.running || self.jobs.pull.running {
            return;
        }
        if let Some(end) = self.rate_limit_end() {
            // The pending range waits for the timer.
            self.timers.pull = Some(end);
            return;
        }
        let Some(range) = self.jobs.pull_pending.take() else {
            return;
        };
        self.jobs.pull.running = true;
        self.timers.pull = None;
        let pushes = self.pushes;
        let settled = self.pushed_at.is_none_or(|at| at.elapsed() >= SETTLE);
        self.spawn_job(async move {
            JobResult::Pulled {
                range,
                pushes,
                settled,
                result: provider.list(range).await,
            }
        });
    }

    fn spawn_catalog(&mut self) {
        let Some((provider, _)) = self.syncing_allowed() else {
            return;
        };
        if let Some(end) = self.rate_limit_end() {
            self.timers.catalog = Some(end);
            return;
        }
        if !self.jobs.catalog.request() {
            return;
        }
        self.timers.catalog = None;
        self.spawn_job(async move { JobResult::CatalogFetched(provider.catalog().await) });
    }

    fn spawn_check(&mut self) {
        let Some(provider) = self.live.as_ref().map(|l| l.provider.clone()) else {
            return;
        };
        // A rate limit proved the service reachable; a ping would spend quota.
        if self.rate_limit_end().is_some() {
            self.tracker.skip_visible_check();
            return;
        }
        if !self.jobs.check.request() {
            return;
        }
        self.timers.check = None;
        self.spawn_job(async move { JobResult::Checked(provider.ping().await.err()) });
    }

    fn spawn_verify(&mut self, kind: ProviderKind, credentials: Credentials) {
        let Some(provider) = self.config.registry.create(&kind, credentials.clone()) else {
            let result = Err(VerifyFailure {
                message: "Unknown provider".into(),
                network: false,
            });
            self.out.push_back(Event::Verified { kind, result });
            return;
        };
        let tx = self.internal_tx.clone();
        tokio::spawn(async move {
            let result = provider.verify().await;
            let _ = tx.send(Internal::Verified {
                kind,
                result,
                credentials,
            });
        });
    }

    // ---- job results ----

    /// Feeds a provider outcome (`None` = success) into connectivity tracking.
    fn observe(&mut self, error: Option<&ProviderError>, check: bool) {
        let now = self.now();
        let reaction = if check {
            self.tracker.check_done(error, now)
        } else {
            self.tracker.observe(error, now)
        };
        if let Some(e) = error {
            tracing::warn!(error = %e, check, "provider request failed");
        }
        match reaction {
            Reaction::Check => self.spawn_check(),
            Reaction::Recovered => {
                tracing::info!("provider reachable again");
                self.make_due_and_push();
            }
            Reaction::None => {}
        }
        if let Some(ProviderError::Auth(reason)) = error {
            self.mark_needs_attention(reason);
        }
        if self.tracker.is_offline() {
            if !self.jobs.check.running && self.timers.check.is_none() {
                self.timers.check = Some(Instant::now() + OFFLINE_CHECK_EVERY);
            }
        } else {
            self.timers.check = None;
        }
    }

    /// The stored flag is the source of truth; syncing pauses until the user
    /// enters new credentials.
    fn mark_needs_attention(&mut self, reason: &str) {
        let reason = if reason.is_empty() {
            "Credentials rejected"
        } else {
            reason
        };
        let Some(live) = self.live.as_mut() else {
            return;
        };
        live.account.needs_attention = Some(reason.to_owned());
        let id = live.account.id;
        if let Err(e) = self.with_store(|s| s.set_needs_attention(id, Some(reason))) {
            tracing::error!(error = %e, "saving the account state failed");
        }
        self.timers.push = None;
        self.timers.pull = None;
    }

    fn on_internal(&mut self, internal: Internal) {
        match internal {
            Internal::Job { generation, result } if generation == self.generation => {
                self.on_job(result);
            }
            Internal::Job { .. } => {}
            Internal::Verified {
                kind,
                result,
                credentials,
            } => {
                let result = result.map_err(|e| {
                    let message = redact(e.message(), &credentials);
                    tracing::warn!(provider = %kind, error = %redact(&e.to_string(), &credentials), "verification failed");
                    VerifyFailure { message, network: e.is_network() }
                });
                self.out.push_back(Event::Verified { kind, result });
            }
            Internal::SecretSaved {
                account,
                replace,
                result,
            } => self.on_secret_saved(account, replace, result),
        }
    }

    #[allow(clippy::too_many_lines)] // one arm per job
    fn on_job(&mut self, result: JobResult) {
        match result {
            JobResult::Activated { account, provider } => match provider {
                Ok(provider) => {
                    let id = account.id;
                    self.live = Some(Live { account, provider });
                    if self.syncing_allowed().is_none()
                        && std::mem::take(&mut self.offer_after_catalog)
                    {
                        // No catalog refresh while paused: plan from the cache.
                        self.offer_catch_up(id);
                    }
                    self.spawn_catalog();
                    self.spawn_push();
                    self.spawn_pull();
                }
                Err(Activation::MissingCredentials) => {
                    let message = "The saved credentials are missing; please enter them again.";
                    tracing::error!(account = %account.id, "credentials missing");
                    let _ = self.with_store(|s| s.set_needs_attention(account.id, Some(message)));
                    self.tracker.set_error(ErrorKind::Auth, message.to_owned());
                }
                Err(Activation::Unavailable(message)) => {
                    tracing::error!(account = %account.id, %message, "account cannot sync");
                    self.tracker.set_error(ErrorKind::Service, message.clone());
                    self.notice(message);
                }
            },
            JobResult::Pushed(report) => {
                let again = self.jobs.push.finish();
                let report = match report {
                    Ok(r) => r,
                    Err(e) => {
                        self.start_pull();
                        return tracing::error!(error = %e, "push failed in the store");
                    }
                };
                for error in &report.outcomes {
                    self.observe(error.as_ref(), false);
                }
                if let Some(due) = report.next_due {
                    self.timers.push = Some(self.deadline(due));
                }
                if report.pushed > 0 {
                    self.pushed_at = Some(Instant::now());
                    self.spawn_pull();
                } else {
                    // A pull that waited for the push.
                    self.start_pull();
                }
                if again {
                    self.spawn_push();
                }
            }
            JobResult::Pulled {
                range,
                pushes,
                settled,
                result,
            } => self.on_pulled(range, pushes, settled, result),
            JobResult::CatalogFetched(result) => {
                let again = self.jobs.catalog.finish();
                self.timers.catalog = Some(Instant::now() + CATALOG_EVERY);
                self.observe(result.as_ref().err(), false);
                let Some(account) = self.live.as_ref().map(|l| l.account.id) else {
                    return;
                };
                if let Ok(catalog) = &result {
                    let changed = self
                        .with_store(|s| Ok(!s.catalog(account)?.same_items(catalog)))
                        .unwrap_or(true);
                    if changed {
                        match self.with_store(|s| s.replace_catalog(account, catalog)) {
                            Ok(()) => self.reload_catalog(),
                            Err(e) => tracing::error!(error = %e, "saving the catalog failed"),
                        }
                    }
                }
                if std::mem::take(&mut self.offer_after_catalog) {
                    self.offer_catch_up(account);
                }
                if again {
                    self.spawn_catalog();
                }
            }
            JobResult::Checked(error) => {
                let again = self.jobs.check.finish();
                self.observe(error.as_ref(), true);
                if again {
                    self.spawn_check();
                }
            }
        }
    }

    fn on_pulled(
        &mut self,
        range: DateRange,
        pushes: u64,
        settled: bool,
        result: Result<Vec<RemoteEntry>, ProviderError>,
    ) {
        self.jobs.pull.running = false;
        if self.pulls_regularly() {
            // Soon again when changes made elsewhere had to be left out.
            let next = if settled { PULL_EVERY } else { SETTLE };
            self.timers.pull = Some(Instant::now() + next);
        }
        self.observe(result.as_ref().err(), false);
        if result.is_err() {
            self.month_pulled = None;
        }
        if result.is_ok() && pushes != self.pushes {
            // A push ran meanwhile: the list may predate its changes.
            return self.queue_pull(range);
        }
        if let (Ok(remote), Some(live)) = (result, &self.live) {
            let (provider, account, now) = (live.provider.clone(), live.account.id, self.now());
            match self.with_store(|s| {
                merge::merge(s, provider.as_ref(), account, range, &remote, settled, now)
            }) {
                Ok(report) => {
                    // Extend the gap-free span pulled up to today's end.
                    let from = self.pulled_from.unwrap_or(self.visible_range().end);
                    if range.end >= from {
                        self.pulled_from = Some(from.min(range.start));
                    }
                    // Not a range of older history pages.
                    if range.end >= now
                        && self.month_start().is_some_and(|start| range.start <= start)
                    {
                        self.month_pulled = Some(range.start);
                    }
                    tracing::debug!(?report, "merged pulled entries");
                }
                Err(e) => tracing::error!(error = %e, "merging pulled entries failed"),
            }
        }
        self.start_pull();
    }

    fn on_secret_saved(&mut self, mut account: Account, replace: bool, result: Result<(), String>) {
        if let Err(message) = result {
            tracing::error!(%message, "saving the account secret failed");
            return self.out.push_back(Event::AccountFailed(message));
        }
        account.needs_attention = None;
        // Switching while an entry runs would leave it running at the old
        // provider: save the account but keep the current one.
        let current = self.with_store(Store::current_account).ok().flatten();
        let running = self
            .with_store(Store::running_entry)
            .ok()
            .flatten()
            .is_some();
        let make_current = current == Some(account.id) || !running;
        let saved = self.with_store(|s| {
            s.tx(|s| {
                if replace {
                    s.set_needs_attention(account.id, None)?;
                    s.set_identity(account.id, &account.identity)?;
                } else {
                    s.insert_account(&account)?;
                }
                if make_current {
                    s.set_current_account(Some(account.id))?;
                }
                Ok(())
            })
        });
        match saved {
            Ok(()) => {
                self.out.push_back(Event::AccountSaved(account.id));
                if make_current {
                    self.activate(account.id, true);
                } else if !replace {
                    self.notice(format!(
                        "{} was added. Stop the running entry, then make it current in Settings.",
                        account.display_name
                    ));
                }
            }
            Err(e) => {
                if !replace {
                    let (secrets, id) = (self.config.secrets.clone(), account.id);
                    tokio::task::spawn_blocking(move || secrets.delete(id));
                }
                self.out.push_back(Event::AccountFailed(e.to_string()));
            }
        }
    }

    fn offer_catch_up(&mut self, account: AccountId) {
        let Some(live) = &self.live else { return };
        let provider = live.account.display_name.clone();
        let breaks = live.provider.capabilities().breaks;
        match self.with_store(|s| catchup::plan(s, account, &s.catalog(account)?, breaks)) {
            Ok(plan) => {
                self.catch_up_waiting = plan.total();
                self.catch_up = (!plan.is_empty()).then_some(CatchUpOffer { provider, plan });
            }
            Err(e) => tracing::error!(error = %e, "planning catch-up sync failed"),
        }
    }

    fn on_timer(&mut self) {
        let now = Instant::now();
        let due = |t: &mut Option<Instant>| t.take_if(|t| *t <= now).is_some();
        if due(&mut self.timers.push) {
            self.spawn_push();
        }
        if due(&mut self.timers.check) {
            self.spawn_check();
        }
        if due(&mut self.timers.pull) {
            self.spawn_pull();
        }
        if due(&mut self.timers.catalog) {
            self.spawn_catalog();
        }
    }

    /// OS network change: check only when something may have changed.
    fn on_network_hint(&mut self) {
        // The return checks.
        if self.suspended() {
            return;
        }
        let Some(account) = self.live.as_ref().map(|l| l.account.id) else {
            return;
        };
        let waiting = self.with_store(|s| s.waiting_count(account)).unwrap_or(0);
        if self.tracker.is_offline() || self.tracker.is_suspect() || waiting > 0 {
            self.spawn_check();
        }
    }

    // ---- state ----

    fn snapshot(&self) -> Result<AppState, StoreError> {
        let s = self.store.lock().unwrap();
        let current = s.current_account()?;
        let pending = s.pending_counts()?;
        let accounts: Vec<AccountView> = s
            .accounts()?
            .into_iter()
            .map(|account| AccountView {
                pending: pending.get(&account.id).copied().unwrap_or(0),
                current: Some(account.id) == current,
                account,
            })
            .collect();
        let current_account = accounts.iter().find(|a| a.current).map(|v| &v.account);
        let (provider_name, capabilities) = self.provider_capabilities(current_account);
        let connectivity = match current_account {
            None => Connectivity::LocalOnly,
            // Syncing stays paused until new credentials, even if a later
            // check succeeds.
            Some(account) => match &account.needs_attention {
                Some(reason) if !self.tracker.is_offline() => Connectivity::ProviderError {
                    kind: ErrorKind::Auth,
                    provider: account.display_name.clone(),
                    message: reason.clone(),
                },
                _ => self.tracker.status(
                    &account.display_name,
                    s.waiting_count(account.id)?,
                    self.now(),
                ),
            },
        };
        // Entry-derived parts change only when the store is written.
        let changes = s.total_changes();
        let from = self.visible_range().start;
        let month_from = self.month_start();
        let mut cache = self.cache.lock().unwrap();
        if cache.as_ref().is_none_or(|c| {
            c.changes != changes
                || c.from != from
                || c.month.as_ref().map(|(start, _)| *start) != month_from
        }) {
            *cache = Some(EntryCache {
                changes,
                from,
                recent: Recent {
                    clients: s.recent_names(NameKind::Client, RECENT)?,
                    projects: s.recent_names(NameKind::Project, RECENT)?,
                    activities: s.recent_names(NameKind::Activity, RECENT)?,
                    combinations: s.recent_projects(RECENT_PROJECTS)?,
                },
                last_end: s.last_end()?,
                history: Arc::new(s.history(from)?),
                month: match month_from {
                    Some(start) => Some((start, Arc::new(s.history(start)?))),
                    None => None,
                },
            });
        }
        let entries = cache.clone().expect("filled above");
        let pulling = self.jobs.pull.running || self.jobs.pull_pending.is_some();
        let history_complete =
            current_account.is_none() || self.pulled_from.is_some_and(|p| p <= from);
        let month = entries.month.map(|(start, entries)| {
            let complete = current_account.is_none() || self.month_is_pulled(start);
            MonthEntries {
                entries,
                complete,
                loading: !complete && pulling,
            }
        });
        Ok(AppState {
            pings: self.pings,
            store_error: self.store_error.clone(),
            providers: self.providers.clone(),
            current,
            provider_name,
            capabilities,
            catalog: self.catalog.clone(),
            connectivity,
            catch_up: self.catch_up.clone(),
            catch_up_waiting: self.catch_up_waiting,
            running: s.running_entry()?,
            last_end: entries.last_end,
            failed_entries: match current {
                Some(account) => s.failed_entries(account)?,
                None => 0,
            },
            recent: entries.recent,
            history_pages: self.history_pages,
            history: entries.history,
            history_complete,
            history_loading: !history_complete && pulling,
            month,
            accounts,
        })
    }

    /// Emits a snapshot when it differs from the last one.
    fn emit_state(&mut self) {
        match self.snapshot() {
            Ok(state) if self.last_state.as_ref() != Some(&state) => {
                self.last_state = Some(state.clone());
                self.out.push_back(Event::State(Box::new(state)));
            }
            Ok(_) => {}
            Err(e) => tracing::error!(error = %e, "reading state failed"),
        }
    }
}

async fn next_hint(watcher: &mut Option<if_watch::tokio::IfWatcher>) -> Option<()> {
    match watcher {
        Some(w) => w.next().await.map(drop),
        None => std::future::pending().await,
    }
}

enum Phase {
    Starting(CoreConfig),
    Running(Box<Worker>),
    Done,
}

/// Runs the core worker. Needs a tokio runtime.
pub fn run(config: CoreConfig) -> impl Stream<Item = Event> {
    futures::stream::unfold(Phase::Starting(config), |phase| async move {
        match phase {
            Phase::Starting(config) => {
                let (tx, commands) = mpsc::unbounded_channel();
                let worker = Worker::new(config, commands);
                Some((Event::Ready(tx), Phase::Running(Box::new(worker))))
            }
            Phase::Running(mut worker) => loop {
                if let Some(event) = worker.out.pop_front() {
                    return match event {
                        Event::Stopped => Some((Event::Stopped, Phase::Done)),
                        event => Some((event, Phase::Running(worker))),
                    };
                }
                if worker.stopped {
                    return None;
                }
                worker.step().await;
            },
            Phase::Done => None,
        }
    })
}

#[cfg(test)]
mod tests;
