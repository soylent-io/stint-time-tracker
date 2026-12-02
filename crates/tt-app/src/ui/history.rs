//! History: finished entries grouped by day, newest end first, loaded in
//! pages while scrolling. The running entry is shown above it.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use iced::widget::{Column, button, column, container, lazy, row, scrollable, space, tooltip};
use iced::{Alignment, Element, Length};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use tt_core::history::{self, SyncMark};
use tt_core::model::{AccountId, EntryId, TimeEntry};
use tt_core::timer::{self, format_duration};
use tt_core::worker::{AppState, Command};

use super::TimeFormat;
use super::style::{STYLE, body, small};

/// Estimated row height, for "within 10 rows of the end".
const ROW_HEIGHT: f32 = 44.0;
const PRELOAD_ROWS: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Msg {
    Scrolled {
        offset: f32,
        height: f32,
        content: f32,
    },
    /// Load the next page (button at the end of the list).
    More,
    StartAgain(EntryId),
    /// Open the edit dialog (handled by the app).
    Edit(EntryId),
    /// Ask to delete (handled by the app).
    Delete(EntryId),
    /// Show or hide a row's sync details.
    Select(EntryId),
    /// Send a rejected entry again.
    Retry(EntryId),
}

/// What the list shows, rebuilt only when its inputs change (not on every
/// tick or scroll event).
#[derive(Debug)]
struct Model {
    inputs: Inputs,
    days: Vec<DayRows>,
    rows_per_page: Vec<usize>,
    /// The oldest day with entries.
    oldest: Option<Date>,
    /// Why editing / deleting is not possible (the provider's limit).
    edit_blocked: Option<String>,
    delete_blocked: Option<String>,
}

/// Everything the model is built from.
#[derive(Debug, Clone, PartialEq)]
struct Inputs {
    history: Arc<Vec<TimeEntry>>,
    pages: usize,
    current: Option<AccountId>,
    activities: bool,
    selected: Option<EntryId>,
    today: Date,
    time: TimeFormat,
    /// What the provider allows, and its name for the reasons.
    edit: bool,
    delete: bool,
    provider: String,
}

impl Inputs {
    /// Equal, comparing the entries by identity (a new snapshot of the same
    /// entries is a new `Arc`).
    fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.history, &other.history)
            && self.pages == other.pages
            && self.current == other.current
            && self.activities == other.activities
            && self.selected == other.selected
            && self.today == other.today
            && self.time == other.time
            && (self.edit, self.delete) == (other.edit, other.delete)
            && self.provider == other.provider
    }
}

#[derive(Debug)]
struct DayRows {
    label: String,
    total: String,
    rows: Vec<RowData>,
}

/// What an entry row shows.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RowData {
    id: EntryId,
    times: String,
    duration: String,
    names: String,
    description: String,
    mark: SyncMark,
    selected: bool,
    /// A break: no "Start again".
    is_break: bool,
}

#[derive(Debug, Default)]
pub struct HistoryView {
    selected: Option<EntryId>,
    /// Last page count asked of core since the last refresh (not resent
    /// while core catches up).
    requested: Option<usize>,
    model: Option<Arc<Model>>,
    /// Bumped on every model rebuild; the list widgets are cached by it.
    version: u64,
}

/// Where the list ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListEnd {
    Loading,
    NoOlder,
    More,
}

impl HistoryView {
    /// Rebuilds the model when the entries, page count, provider, selection,
    /// day or time format changed.
    pub fn refresh(&mut self, core: &AppState, now: Timestamp, time: TimeFormat) {
        // Core answered or time passed: a lost request may be sent again.
        self.requested = None;
        let tz = TimeZone::system();
        let inputs = Inputs {
            history: core.history.clone(),
            pages: core.history_pages,
            current: core.current,
            activities: core.capabilities.activities,
            selected: self.selected,
            today: history::local_date(now, &tz),
            time,
            edit: core.capabilities.edit,
            delete: core.capabilities.delete,
            provider: core.provider_name.clone(),
        };
        if self.model.as_ref().is_some_and(|m| m.inputs.same(&inputs)) {
            return;
        }
        let days = history::days(&inputs.history, &tz);
        let rows_per_page = history::rows_per_page(&days, inputs.pages, inputs.today);
        let caps = &core.capabilities;
        let model = Model {
            edit_blocked: timer::check_editable(caps, &inputs.provider)
                .err()
                .map(|e| e.to_string()),
            delete_blocked: timer::check_delete(caps, &inputs.provider)
                .err()
                .map(|e| e.to_string()),
            oldest: days.last().map(|d| d.date),
            rows_per_page,
            days: days
                .iter()
                .map(|day| DayRows {
                    label: day_label(day.date, inputs.today),
                    total: day_total(day),
                    rows: day
                        .entries
                        .iter()
                        .map(|e| row_data(e, &inputs, &tz))
                        .collect(),
                })
                .collect(),
            inputs,
        };
        self.model = Some(Arc::new(model));
        self.version += 1;
    }

    /// Why the provider does not allow editing, if it does not.
    pub fn edit_blocked(&self) -> Option<&str> {
        self.model.as_ref()?.edit_blocked.as_deref()
    }

    pub fn list_end(&self, core: &AppState) -> ListEnd {
        let ended = self
            .model
            .as_ref()
            .is_some_and(|m| history::end_reached(m.oldest, m.inputs.pages, m.inputs.today));
        if core.history_loading {
            ListEnd::Loading
        } else if core.history_complete && ended {
            ListEnd::NoOlder
        } else {
            ListEnd::More
        }
    }

    /// Asks core for `pages`, unless that was the last request.
    fn request(&mut self, pages: usize) -> Option<Command> {
        (self.requested != Some(pages)).then(|| {
            self.requested = Some(pages);
            Command::SetHistoryPages(pages)
        })
    }

    fn load_more(&mut self, core: &AppState) -> Option<Command> {
        if self.list_end(core) != ListEnd::More {
            return None;
        }
        self.request(core.history_pages + 1)
    }

    pub fn update(
        &mut self,
        msg: Msg,
        core: &AppState,
        now: Timestamp,
        time: TimeFormat,
    ) -> Option<Command> {
        match msg {
            Msg::Scrolled {
                offset,
                height,
                content,
            } => {
                if content - (offset + height) <= PRELOAD_ROWS * ROW_HEIGHT {
                    return self.load_more(core);
                }
                if offset < ROW_HEIGHT {
                    // Back at the top: drop the oldest pages beyond the row cap.
                    let keep = self.model.as_ref().map_or(core.history_pages, |m| {
                        history::pages_within_cap(&m.rows_per_page, history::ROW_CAP)
                    });
                    if keep < core.history_pages {
                        return self.request(keep);
                    }
                }
                None
            }
            Msg::More => self.load_more(core),
            Msg::StartAgain(id) => Some(Command::StartAgain(id)),
            Msg::Edit(_) | Msg::Delete(_) => None,
            Msg::Retry(id) => Some(Command::RetryEntry(id)),
            Msg::Select(id) => {
                self.selected = (self.selected != Some(id)).then_some(id);
                self.refresh(core, now, time);
                None
            }
        }
    }
}

/// "09:00 – 10:30", with "(+1)" when it ends on a later day.
pub fn time_range(entry: &TimeEntry, tz: &TimeZone, time: TimeFormat) -> String {
    let end = entry.end.map_or_else(String::new, |e| time.clock_in(e, tz));
    let start = time.clock_in(entry.start, tz);
    match history::days_spanned(entry, tz) {
        0 => format!("{start} – {end}"),
        days => format!("{start} – {end} (+{days})"),
    }
}

/// "7:25", or "7:25 · break 0:35" when the day has breaks.
fn day_total(day: &history::Day<'_>) -> String {
    if day.breaks.is_zero() {
        format_duration(day.total)
    } else {
        format!(
            "{} · break {}",
            format_duration(day.total),
            format_duration(day.breaks)
        )
    }
}

fn row_data(entry: &TimeEntry, inputs: &Inputs, tz: &TimeZone) -> RowData {
    RowData {
        id: entry.id,
        times: time_range(entry, tz, inputs.time),
        duration: entry.end.map_or_else(String::new, |end| {
            format_duration(end.duration_since(entry.start))
        }),
        names: if entry.is_break() {
            tt_core::edit::entry_label(entry)
        } else {
            tt_core::edit::entry_names(entry, inputs.activities)
        },
        description: entry.description.clone(),
        mark: history::sync_mark(entry, inputs.current),
        selected: inputs.selected == Some(entry.id),
        is_break: entry.is_break(),
    }
}

/// A row action, disabled with the reason as a tooltip when `blocked`.
pub fn action<M: Clone + 'static>(
    label: &'static str,
    blocked: Option<&str>,
    msg: M,
) -> Element<'static, M> {
    let b = button(small(label));
    match blocked {
        None => b.on_press(msg).into(),
        Some(reason) => tooltip(
            b,
            container(small(reason.to_owned()))
                .padding(4)
                .style(container::bordered_box),
            tooltip::Position::Top,
        )
        .into(),
    }
}

fn entry_row<M: Clone + 'static>(
    d: &RowData,
    model: &Model,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'static, M> {
    let mark: Element<'static, M> = match &d.mark {
        SyncMark::None => space::horizontal().width(0).into(),
        SyncMark::Synced => small("✓ synced").into(),
        SyncMark::NotSynced { .. } => button(small("not synced"))
            .style(button::text)
            .padding(0)
            .on_press(wrap(Msg::Select(d.id)))
            .into(),
    };
    let main = row![
        column![body(d.times.clone()), small(d.duration.clone())].width(Length::Fixed(150.0)),
        column![body(d.names.clone()), small(d.description.clone())].width(Length::Fill),
        mark,
        button(small("Start again"))
            .on_press_maybe((!d.is_break).then(|| wrap(Msg::StartAgain(d.id)))),
        action("Edit", model.edit_blocked.as_deref(), wrap(Msg::Edit(d.id))),
        action(
            "Delete",
            model.delete_blocked.as_deref(),
            wrap(Msg::Delete(d.id))
        ),
    ]
    .spacing(STYLE.spacing)
    .align_y(Alignment::Center);
    let mut col = column![main].spacing(2);
    if let (true, SyncMark::NotSynced { error }) = (d.selected, &d.mark) {
        col = col.push(match error {
            // A rejected change waits for the user: retry it.
            Some(error) => Element::from(
                row![
                    small(error.clone()),
                    button(small("Retry")).on_press(wrap(Msg::Retry(d.id))),
                ]
                .spacing(STYLE.spacing)
                .align_y(Alignment::Center),
            ),
            None => small("Waiting to be sent.").into(),
        });
    }
    col.into()
}

/// "Today", "Yesterday" or the date.
fn day_label(date: Date, today: Date) -> String {
    if date == today {
        "Today".to_owned()
    } else if today.yesterday().ok() == Some(date) {
        "Yesterday".to_owned()
    } else {
        date.strftime("%a %-d %b %Y").to_string()
    }
}

/// The model keyed by its version: widgets are rebuilt only when it changes.
struct Versioned(u64, Arc<Model>);

impl Hash for Versioned {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

fn rows<M: Clone + 'static>(
    model: &Model,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'static, M> {
    let mut list: Column<'static, M> = column![].spacing(STYLE.spacing / 2.0).width(Length::Fill);
    for day in &model.days {
        list = list.push(
            row![
                body(day.label.clone()),
                space::horizontal(),
                body(day.total.clone())
            ]
            .padding([STYLE.spacing / 2.0, 0.0]),
        );
        for data in &day.rows {
            list = list.push(entry_row(data, model, wrap));
        }
    }
    list.into()
}

pub fn view<'a, M: Clone + 'static>(
    state: &'a HistoryView,
    core: &'a AppState,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    // A lazy child does not report its size: the list fills the width.
    let mut list: Column<'a, M> = column![].spacing(STYLE.spacing / 2.0).width(Length::Fill);
    if let Some(model) = &state.model {
        list = list.push(lazy(Versioned(state.version, model.clone()), move |v| {
            rows(&v.1, wrap)
        }));
    }
    list = list.push(match state.list_end(core) {
        ListEnd::Loading => Element::from(small("Loading…")),
        ListEnd::NoOlder => small("No older entries").into(),
        ListEnd::More => button(small("Show older entries"))
            .on_press(wrap(Msg::More))
            .into(),
    });
    scrollable(container(list).padding([0.0, STYLE.spacing]))
        .on_scroll(move |v| {
            wrap(Msg::Scrolled {
                offset: v.absolute_offset().y,
                height: v.bounds().height,
                content: v.content_bounds().height,
            })
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;
    use tt_core::model::{SyncMode, SyncState, SyncTarget};

    use super::*;

    const H24: TimeFormat = TimeFormat { h24: true };

    fn now() -> Timestamp {
        Timestamp::now()
    }

    fn finished(desc: &str, start: Timestamp, mins: i64) -> TimeEntry {
        let mut e = TimeEntry::started(start);
        e.end = Some(start + SignedDuration::from_mins(mins));
        e.description = desc.into();
        e
    }

    /// Core state with these entries (sorted newest end first).
    fn core(mut entries: Vec<TimeEntry>) -> AppState {
        entries.sort_by_key(|e| std::cmp::Reverse(e.end));
        AppState {
            history: Arc::new(entries),
            ..AppState::default()
        }
    }

    fn today_at(h: i8, m: i8) -> Timestamp {
        let tz = TimeZone::system();
        history::local_date(now(), &tz)
            .at(h, m, 0, 0)
            .to_zoned_datetime(tz)
            .unwrap()
            .timestamp()
    }

    fn shown(core: &AppState) -> HistoryView {
        let mut state = HistoryView::default();
        state.refresh(core, now(), H24);
        state
    }

    #[test]
    fn rows_headers_and_totals() {
        let a = finished("first", today_at(0, 10), 90);
        let b = finished(
            "second",
            today_at(0, 0) - SignedDuration::from_hours(20),
            120,
        );
        let core = core(vec![a, b]);
        let state = shown(&core);
        let mut ui = iced_test::simulator(view(&state, &core, |m| m));
        assert!(ui.find("Today").is_ok());
        assert!(ui.find("Yesterday").is_ok());
        assert!(ui.find("1:30").is_ok());
        assert!(ui.find("2:00").is_ok());
        let first = ui.find("first").unwrap().bounds().y;
        let second = ui.find("second").unwrap().bounds().y;
        assert!(first < second, "newest end first");
    }

    #[test]
    fn day_with_lunch_shows_three_rows_and_separate_totals() {
        let mut lunch = finished("", today_at(12, 30), 35);
        lunch.kind = tt_core::model::EntryKind::Break {
            break_type: Some("Lunch".into()),
        };
        let core = core(vec![
            finished("morning", today_at(9, 0), 210),
            lunch,
            finished("afternoon", today_at(13, 5), 235),
        ]);
        let state = shown(&core);
        let mut ui = iced_test::simulator(view(&state, &core, |m| m));
        assert!(ui.find("7:25 · break 0:35").is_ok());
        assert!(ui.find("Break: Lunch").is_ok());
        let rows = [
            ui.find("afternoon").unwrap().bounds().y,
            ui.find("Break: Lunch").unwrap().bounds().y,
            ui.find("morning").unwrap().bounds().y,
        ];
        assert!(
            rows[0] < rows[1] && rows[1] < rows[2],
            "three rows, newest first"
        );
    }

    #[test]
    fn overnight_and_names() {
        let tz = TimeZone::UTC;
        let start: Timestamp = "2026-11-01T23:30:00Z".parse().unwrap();
        let mut e = finished("x", start, 105);
        assert_eq!(time_range(&e, &tz, H24), "23:30 – 01:15 (+1)");
        assert_eq!(
            time_range(&e, &tz, TimeFormat { h24: false }),
            "11:30 PM – 1:15 AM (+1)"
        );
        assert_eq!(
            tt_core::edit::entry_names(&e, true),
            "",
            "nothing set: empty"
        );
        e.project = Some("Web".into());
        e.client = Some("Acme".into());
        e.activity = Some("Dev".into());
    }

    fn with_state(mut e: TimeEntry, account: AccountId, state: SyncState) -> TimeEntry {
        let mut t = SyncTarget::new(account, SyncMode::Timer);
        t.state = state;
        e.targets.push(t);
        e
    }

    #[test]
    fn sync_indicators() {
        let account = AccountId::new();
        let at = today_at(0, 0);
        let mins = SignedDuration::from_mins;
        let entries = vec![
            with_state(finished("synced", at, 10), account, SyncState::Synced),
            with_state(
                finished("pending", at + mins(20), 10),
                account,
                SyncState::Pending,
            ),
            with_state(
                finished("failed", at + mins(40), 10),
                account,
                SyncState::Failed {
                    error: "Period locked".into(),
                },
            ),
            with_state(
                finished("outdated", at + mins(60), 10),
                account,
                SyncState::Outdated,
            ),
        ];
        let mut core = core(entries);
        {
            let state = shown(&core);
            let mut ui = iced_test::simulator(view(&state, &core, |m| m));
            assert!(ui.find("✓ synced").is_err(), "local-only: no marks");
        }
        core.current = Some(account);
        let mut state = shown(&core);
        let failed = core
            .history
            .iter()
            .find(|e| e.description == "failed")
            .unwrap()
            .id;
        {
            let mut ui = iced_test::simulator(view(&state, &core, |m| m));
            assert!(ui.find("✓ synced").is_ok());
            assert!(ui.find("not synced").is_ok());
            assert!(
                ui.find("Period locked").is_err(),
                "error hidden until selected"
            );
        }
        state.update(Msg::Select(failed), &core, now(), H24);
        let mut ui = iced_test::simulator(view(&state, &core, |m| m));
        assert!(ui.find("Period locked").is_ok());
        ui.click("Retry").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Msg::Retry(failed)]);
        assert_eq!(
            state.update(Msg::Retry(failed), &core, now(), H24),
            Some(Command::RetryEntry(failed))
        );
        let not_synced = core
            .history
            .iter()
            .filter(|e| history::sync_mark(e, core.current) != SyncMark::Synced)
            .count();
        assert_eq!(not_synced, 3, "pending, failed and outdated are not synced");
    }

    #[test]
    fn start_again_without_heading_or_refresh() {
        let e = finished("again", today_at(0, 0), 30);
        let id = e.id;
        let core = core(vec![e]);
        let mut state = shown(&core);
        let mut ui = iced_test::simulator(view(&state, &core, |m| m));
        assert!(ui.find("History").is_err(), "no heading");
        assert!(ui.find("Refresh").is_err(), "Refresh is in the toolbar");
        ui.click("Start again").unwrap();
        let msgs: Vec<Msg> = ui.into_messages().collect();
        assert_eq!(msgs, [Msg::StartAgain(id)]);
        assert_eq!(
            state.update(Msg::StartAgain(id), &core, now(), H24),
            Some(Command::StartAgain(id))
        );
    }

    /// Scrolling to the end of the list.
    fn to_end() -> Msg {
        Msg::Scrolled {
            offset: 900.0,
            height: 300.0,
            content: 1_250.0,
        }
    }

    #[test]
    fn scrolling_loads_three_pages_then_ends() {
        let mut core = core(vec![]);
        let mut state = shown(&core);
        let far = Msg::Scrolled {
            offset: 0.0,
            height: 300.0,
            content: 2_000.0,
        };
        assert_eq!(
            state.update(far, &core, now(), H24),
            None,
            "far from the end"
        );
        for pages in 2..=3 {
            let cmd = state.update(to_end(), &core, now(), H24);
            assert_eq!(cmd, Some(Command::SetHistoryPages(pages)));
            assert_eq!(
                state.update(to_end(), &core, now(), H24),
                None,
                "not resent while core catches up"
            );
            core.history_pages = pages;
            state.refresh(&core, now(), H24);
        }
        // While a page is being pulled: loading, no further paging.
        core.history_loading = true;
        core.history_complete = false;
        assert_eq!(state.list_end(&core), ListEnd::Loading);
        assert_eq!(state.update(to_end(), &core, now(), H24), None);
        // Three empty pages, all pulled: the end.
        core.history_loading = false;
        core.history_complete = true;
        assert_eq!(state.list_end(&core), ListEnd::NoOlder);
        assert_eq!(state.update(Msg::More, &core, now(), H24), None);
        let mut ui = iced_test::simulator(view(&state, &core, |m| m));
        assert!(ui.find("No older entries").is_ok());
    }

    #[test]
    fn lost_request_is_sent_again_after_a_refresh() {
        let core = core(vec![]);
        let mut state = shown(&core);
        assert_eq!(
            state.update(Msg::More, &core, now(), H24),
            Some(Command::SetHistoryPages(2))
        );
        assert_eq!(state.update(Msg::More, &core, now(), H24), None);
        // A tick or snapshot later, core still shows 1 page: ask again.
        state.refresh(&core, now(), H24);
        assert_eq!(
            state.update(Msg::More, &core, now(), H24),
            Some(Command::SetHistoryPages(2))
        );
    }

    #[test]
    fn row_cap_drops_old_pages_at_the_top() {
        let old = finished("old", now() - SignedDuration::from_hours(24 * 20), 10);
        let mut core = core(vec![old.clone()]);
        core.history_pages = 3;
        let mut state = shown(&core);
        // Under the cap: nothing changes.
        let top = Msg::Scrolled {
            offset: 0.0,
            height: 300.0,
            content: 2_000.0,
        };
        assert_eq!(state.update(top, &core, now(), H24), None);
        // Over the cap: many rows on the newest page.
        let many: Vec<TimeEntry> = (0..history::ROW_CAP)
            .map(|i| {
                finished(
                    "n",
                    today_at(0, 0) + SignedDuration::from_secs(i64::try_from(i).unwrap()),
                    0,
                )
            })
            .chain([old])
            .collect();
        let core = AppState {
            history_pages: 3,
            ..self::core(many)
        };
        state.refresh(&core, now(), H24);
        assert_eq!(
            state.update(top, &core, now(), H24),
            Some(Command::SetHistoryPages(1))
        );
    }

    #[test]
    fn model_is_kept_while_inputs_are_unchanged() {
        let core = core(vec![finished("a", today_at(0, 0), 10)]);
        let mut state = shown(&core);
        let version = state.version;
        state.refresh(&core, now(), H24);
        state.refresh(
            &AppState {
                pings: 3,
                ..core.clone()
            },
            now(),
            H24,
        );
        assert_eq!(state.version, version);
        state.refresh(&core, now(), TimeFormat { h24: false });
        assert_eq!(state.version, version + 1);
    }
}
