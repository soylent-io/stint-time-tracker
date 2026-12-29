//! History: finished entries grouped by day, newest end first, loaded in
//! pages while scrolling. The running entry is shown above it and counts in
//! the day totals.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use iced::widget::Widget as _;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{Column, Text, column, container, keyed, lazy, row, rule, scrollable, space};
use iced::{Alignment, Element, Length, Padding};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use tt_core::history::{self, SyncMark, Totals};
use tt_core::model::{AccountId, Catalog, EntryId, Rgb, TimeEntry};
use tt_core::timer::{self, format_hms};
use tt_core::worker::{AppState, Command};

use super::TimeFormat;
use super::icons::{self, Icon};
use super::inline_edit::{self, InlineEdit, Target};
use super::style::{self, STYLE, body, small, with_tooltip};

/// Estimated row height, for "within 10 rows of the end".
const ROW_HEIGHT: f32 = 44.0;
const PRELOAD_ROWS: f32 = 10.0;

fn at_top(offset: f32) -> bool {
    offset < ROW_HEIGHT
}

/// Close enough to the end to load the next page.
fn near_end(offset: f32, height: f32, content: f32) -> bool {
    content - (offset + height) <= PRELOAD_ROWS * ROW_HEIGHT
}

/// Space between day headers and rows.
fn list_gap() -> f32 {
    STYLE.spacing / 2.0
}

#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Scrolled {
        offset: f32,
        height: f32,
        content: f32,
    },
    /// Load the next page (button at the end of the list).
    More,
    StartAgain(EntryId),
    /// Ask to delete (handled by the app).
    Delete(EntryId),
    /// Show or hide a row's sync details.
    Select(EntryId),
    /// Send a rejected entry again.
    Retry(EntryId),
    /// The in-place editor (handled by the app).
    Inline(inline_edit::Msg),
    /// Show why something is not possible (handled by the app).
    Explain(String),
}

/// What the list shows, rebuilt only when its inputs change (not on every
/// tick or scroll event).
#[derive(Debug)]
struct Model {
    inputs: Inputs,
    days: Vec<DayRows>,
    rows_per_page: Vec<usize>,
    /// See [`history::oldest_day`].
    oldest: Option<Date>,
    /// Why editing / deleting is not possible (the provider's limit).
    edit_blocked: Option<String>,
    delete_blocked: Option<String>,
}

/// Everything the model is built from.
#[derive(Debug, Clone, PartialEq)]
struct Inputs {
    history: Arc<Vec<TimeEntry>>,
    /// For the project colors.
    catalog: Arc<Catalog>,
    /// The running entry's start and whether it is a break.
    running: Option<(Timestamp, bool)>,
    pages: usize,
    current: Option<AccountId>,
    activities: bool,
    selected: Option<EntryId>,
    today: Date,
    tz: TimeZone,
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
            && Arc::ptr_eq(&self.catalog, &other.catalog)
            && self.running == other.running
            && self.pages == other.pages
            && self.current == other.current
            && self.activities == other.activities
            && self.selected == other.selected
            && self.today == other.today
            && self.tz == other.tz
            && self.time == other.time
            && (self.edit, self.delete) == (other.edit, other.delete)
            && self.provider == other.provider
    }
}

#[derive(Debug)]
struct DayRows {
    date: Date,
    label: String,
    /// Without the running entry's time today.
    totals: Totals,
    rows: Vec<RowData>,
}

/// What an entry row shows.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RowData {
    id: EntryId,
    start: String,
    end: String,
    /// Days after its start day that it ends ("(+1)").
    days: i32,
    duration: String,
    names: String,
    /// The project's (or client's) provider color.
    color: Option<Rgb>,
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
    /// day, time zone or time format changed.
    pub fn refresh(&mut self, core: &AppState, now: Timestamp, time: TimeFormat) {
        // Core answered or time passed: a lost request may be sent again.
        self.requested = None;
        let tz = TimeZone::system();
        let inputs = Inputs {
            history: core.history.clone(),
            catalog: core.catalog.clone(),
            running: core.running.as_ref().map(|e| (e.start, e.is_break())),
            pages: core.history_pages,
            current: core.current,
            activities: core.capabilities.activities,
            selected: self.selected,
            today: history::local_date(now, &tz),
            tz,
            time,
            edit: core.capabilities.edit,
            delete: core.capabilities.delete,
            provider: core.provider_name.clone(),
        };
        if self.model.as_ref().is_some_and(|m| m.inputs.same(&inputs)) {
            return;
        }
        let days = history::days(
            &inputs.history,
            core.running.as_ref(),
            &inputs.tz,
            history::first_day(inputs.pages, inputs.today),
            inputs.today,
        );
        let rows_per_page = history::rows_per_page(&days, inputs.pages, inputs.today);
        let caps = &core.capabilities;
        let model = Model {
            edit_blocked: timer::check_editable(caps, &inputs.provider)
                .err()
                .map(|e| e.to_string()),
            delete_blocked: timer::check_delete(caps, &inputs.provider)
                .err()
                .map(|e| e.to_string()),
            oldest: history::oldest_day(&days, inputs.today),
            rows_per_page,
            days: days
                .iter()
                .map(|day| DayRows {
                    date: day.date,
                    label: day_label(day.date, inputs.today),
                    totals: day.totals,
                    rows: day.entries.iter().map(|e| row_data(e, &inputs)).collect(),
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
        msg: &Msg,
        core: &AppState,
        now: Timestamp,
        time: TimeFormat,
    ) -> Option<Command> {
        match *msg {
            Msg::Scrolled {
                offset,
                height,
                content,
            } => {
                if near_end(offset, height, content) {
                    return self.load_more(core);
                }
                if at_top(offset) {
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
            Msg::Delete(_) | Msg::Inline(_) | Msg::Explain(_) => None,
            Msg::Retry(id) => Some(Command::RetryEntry(id)),
            Msg::Select(id) => {
                self.selected = (self.selected != Some(id)).then_some(id);
                self.refresh(core, now, time);
                None
            }
        }
    }
}

/// Start and end clock times ("" while running), and how many days after
/// its start day it ends (shown as "(+1)").
pub fn time_range(entry: &TimeEntry, tz: &TimeZone, time: TimeFormat) -> (String, String, i32) {
    let end = entry.end.map_or_else(String::new, |e| time.clock_in(e, tz));
    (
        time.clock_in(entry.start, tz),
        end,
        history::days_spanned(entry, tz),
    )
}

/// "07:25:00", or "07:25:00 · break 00:35:00" when the day has breaks.
fn day_total(totals: Totals) -> String {
    let work = format_hms(totals.work);
    if totals.breaks.as_secs() == 0 {
        work
    } else {
        format!("{work} · break {}", format_hms(totals.breaks))
    }
}

fn row_data(entry: &TimeEntry, inputs: &Inputs) -> RowData {
    let (start, end, days) = time_range(entry, &inputs.tz, inputs.time);
    RowData {
        id: entry.id,
        start,
        end,
        days,
        duration: entry.end.map_or_else(String::new, |end| {
            format_hms(end.duration_since(entry.start))
        }),
        names: if entry.is_break() {
            tt_core::edit::entry_label(entry)
        } else {
            tt_core::edit::entry_names(entry, inputs.activities)
        },
        color: tt_core::catalog::entry_color(&inputs.catalog, entry, inputs.current),
        description: entry.description.clone(),
        mark: history::sync_mark(entry, inputs.current),
        selected: inputs.selected == Some(entry.id),
        is_break: entry.is_break(),
    }
}

/// Widget id of a row's icon: `"<action>-<entry id>"`.
pub fn row_id(action: &str, id: EntryId) -> iced::widget::Id {
    iced::widget::Id::from(format!("{action}-{id}"))
}

/// What the rows need besides their data: the open editor and, for its
/// notice, core's state, the time and the time format.
#[derive(Clone, Copy)]
pub struct Editing<'a> {
    pub edit: &'a InlineEdit,
    pub core: &'a AppState,
    pub now: Timestamp,
}

/// Padding under the times: `compact`, they are the entry's last line, close
/// to the one above.
fn times_lean(compact: bool) -> f32 {
    if compact { style::lean() } else { 0.0 }
}

/// "09:00 – 10:30 (+1)" over the duration, unless `compact`; each time opens
/// the times editor (`open`), which replaces them while `editing` is it.
fn times<'a, M: Clone + 'static>(
    d: &RowData,
    open: Option<EntryId>,
    editing: Option<Editing<'a>>,
    compact: bool,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let inline = move |m| wrap(Msg::Inline(m));
    if let Some(editor) = editing.and_then(|e| {
        inline_edit::times_editor(
            d.id,
            Some(e.edit),
            &e.core.capabilities.sync_modes,
            e.now,
            inline,
        )
    }) {
        return editor;
    }
    let raised =
        |text: Text<'a>| container(text).padding(Padding::ZERO.bottom(times_lean(compact)));
    let time = |label: &str, target| {
        inline_edit::value(
            raised(body(label.to_owned())),
            open.map(|id| inline(inline_edit::Msg::Open(id, target))),
        )
    };
    let mut line = row![
        time(&d.start, Target::Start),
        raised(body("–")),
        time(&d.end, Target::End)
    ]
    .spacing(super::style::LINE_GAP)
    .align_y(Alignment::Center);
    if d.days > 0 {
        line = line.push(raised(small(format!("(+{})", d.days))).boxed());
    }
    if compact {
        return line.boxed();
    }
    column![line, small(d.duration.clone())]
        .width(Length::Fixed(if style::is_touch() { 200.0 } else { 150.0 }))
        .boxed()
}

/// The row's sync mark; it shows [`sync_details`] on a click.
fn sync_mark<'a, M: Clone + 'static>(
    d: &RowData,
    compact: bool,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let button = |icon, label| {
        // Level with the times.
        let up = times_lean(compact) / 2.0;
        let select = wrap(Msg::Select(d.id));
        icons::raised_line_button(icon, label, row_id("sync", d.id), select, up)
    };
    match &d.mark {
        SyncMark::None => iced::widget::Void.boxed(),
        // No hover: a tap says what it is.
        SyncMark::Synced if style::is_touch() => button(Icon::Synced, "Synced"),
        SyncMark::Synced => container(with_tooltip(icons::icon(Icon::Synced), "Synced"))
            .padding(4)
            .id(row_id("sync", d.id))
            .boxed(),
        SyncMark::NotSynced { .. } => button(Icon::NotSynced, "Not synced (click for details)"),
    }
}

/// What a click on the sync mark shows under the row.
fn sync_details<'a, M: Clone + 'static>(
    d: &RowData,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Option<Element<'a, M>> {
    Some(match &d.mark {
        SyncMark::Synced if style::is_touch() => small("Synced.").boxed(),
        SyncMark::None | SyncMark::Synced => return None,
        SyncMark::NotSynced { error: None } => small("Waiting to be sent.").boxed(),
        // A rejected change waits for the user: retry it.
        SyncMark::NotSynced { error: Some(error) } => row![
            small(error.clone()).width(if style::is_touch() {
                Length::Fill
            } else {
                Length::Fit
            }),
            style::small_button("Retry").on_press(wrap(Msg::Retry(d.id))),
        ]
        .spacing(STYLE.spacing)
        .align_y(Alignment::Center)
        .boxed(),
    })
}

const NO_RESTART: &str = "A break cannot be started again";

/// A row: the sync mark first, then the times, names and description (each
/// edited in place on a click unless the provider does not allow editing),
/// then the icons, which act on their own. `compact`: the names and duration,
/// the description and the icons, the sync mark and times, each in a line.
fn entry_row<'a, M: Clone + 'static>(
    d: &RowData,
    model: &Model,
    editing: Option<Editing<'a>>,
    compact: bool,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let inline = move |m| wrap(Msg::Inline(m));
    let mark = sync_mark(d, compact, wrap);
    let open = model.edit_blocked.is_none().then_some(d.id);
    let edit = editing.map(|e| e.edit);
    let explain = move |reason: &str| wrap(Msg::Explain(reason.to_owned()));
    let times = times(d, open, editing, compact, wrap);
    // Down in its touch area, close to the line below; its editor fills it.
    let down = match edit {
        Some(e) if e.focus_id == inline_edit::NAMES_ID => Padding::ZERO,
        _ => Padding::ZERO.top(style::lean()),
    };
    let names = inline_edit::names(&d.names, d.color, STYLE.text_size, open, edit, down, inline);
    let description =
        inline_edit::description(&d.description, open.filter(|_| !d.is_break), edit, inline);
    let start_again = icons::line_button(
        Icon::StartAgain,
        "Start again",
        row_id("start-again", d.id),
        wrap(Msg::StartAgain(d.id)),
        d.is_break.then(|| (NO_RESTART, explain(NO_RESTART))),
    );
    let delete = icons::line_button(
        Icon::Delete,
        "Delete",
        row_id("delete", d.id),
        wrap(Msg::Delete(d.id)),
        model.delete_blocked.as_deref().map(|r| (r, explain(r))),
    );
    let main = if compact {
        column![
            row![
                container(names).width(Length::Fill),
                container(small(d.duration.clone())).padding(down)
            ]
            .spacing(STYLE.spacing)
            .align_y(Alignment::Center),
            row![
                container(description).width(Length::Fill),
                start_again,
                delete
            ]
            .align_y(Alignment::Center),
            row![mark, times].align_y(Alignment::Center),
        ]
        .boxed()
    } else {
        row![
            mark,
            times,
            column![names, description]
                .spacing(super::style::LINE_GAP)
                .width(Length::Fill),
            start_again,
            delete,
        ]
        .spacing(STYLE.spacing)
        .align_y(Alignment::Center)
        .boxed()
    };
    // Read-only: the reason instead of editors.
    let main = style::blocked(main, model.edit_blocked.as_deref(), |r| {
        wrap(Msg::Explain(r))
    });
    let mut col = column![container(main).padding([2.0, 0.0]).id(row_id("row", d.id))]
        .spacing(super::style::LINE_GAP);
    if let Some(e) = editing {
        let time = model.inputs.time;
        col =
            col.push(inline_edit::notice(d.id, Some(e.edit), e.core, e.now, time, inline).boxed());
    }
    if d.selected {
        col = col.push(sync_details(d, wrap).boxed());
    }
    if style::is_touch() && (editing.is_some() || d.selected) {
        // Off the line under the row.
        col = col.padding(Padding::ZERO.bottom(list_gap()));
    }
    inline_edit::area(col, editing.map(|e| &e.edit.dismissal))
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

/// The rows of a day of the model, keyed by the model's version: their
/// widgets are rebuilt only when the model or the arrangement changes.
struct DayKey {
    version: u64,
    day: usize,
    compact: bool,
    model: Arc<Model>,
}

impl Hash for DayKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        (self.version, self.day, self.compact).hash(state);
    }
}

/// A day's header: its label and total. Today's total counts the running
/// entry up to `now`.
fn day_header<'a, M: 'a>(
    day: &DayRows,
    inputs: &Inputs,
    core: &AppState,
    now: Timestamp,
) -> Element<'a, M> {
    let totals = match &core.running {
        Some(entry) if day.date == inputs.today => {
            day.totals
                .with_running(entry, now, inputs.today, &inputs.tz)
        }
        _ => day.totals,
    };
    row![
        body(day.label.clone()),
        space::horizontal(),
        body(day_total(totals)).align_x(iced::Alignment::End)
    ]
    .padding([STYLE.spacing / 2.0, 0.0])
    .boxed()
}

/// Day `index`'s rows; `editing` while one of them is edited.
fn day_rows<'a, M: Clone + 'static>(
    model: &Model,
    index: usize,
    editing: Option<Editing<'a>>,
    compact: bool,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let gap = if style::is_touch() {
        list_gap() / 2.0 // above and below the line
    } else {
        list_gap()
    };
    // Keyed, so that a new row on top keeps the focus of an open editor.
    let mut list: keyed::Column<EntryId, Element<'a, M>> =
        keyed::Column::new().spacing(gap).width(Length::Fill);
    for data in &model.days[index].rows {
        let here = editing.filter(|e| e.edit.id == data.id);
        let mut row = entry_row(data, model, here, compact, wrap);
        if style::is_touch() {
            let line = container(rule::horizontal(1)).id(row_id("line", data.id));
            row = column![line, row].spacing(gap).boxed();
        }
        list = list.push(data.id, row);
    }
    list.boxed()
}

pub fn view<'a, M: Clone + 'static>(
    state: &'a HistoryView,
    core: &'a AppState,
    editing: Option<&'a InlineEdit>,
    now: Timestamp,
    compact: bool,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let editing = editing.map(|edit| Editing { edit, core, now });
    // A lazy child does not report its size: the list fills the width.
    // Keyed by day (`None`: the list's end), so that a new day on top keeps
    // the focus of an open editor.
    let mut list: keyed::Column<Option<Date>, Element<'a, M>> =
        keyed::Column::new().spacing(list_gap()).width(Length::Fill);
    if let Some(model) = &state.model {
        for (index, d) in model.days.iter().enumerate() {
            // Not cached: today's total changes on every tick.
            let mut day: Column<Element<'a, M>> = column![day_header(d, &model.inputs, core, now)]
                .spacing(list_gap())
                .width(Length::Fill);
            if !d.rows.is_empty() {
                // Cached per day; the day with an open editor is built directly
                // (cached widgets cannot borrow its state).
                let edited = editing.filter(|e| d.rows.iter().any(|r| r.id == e.edit.id));
                day = day.push(if edited.is_some() {
                    day_rows(model, index, edited, compact, wrap)
                } else {
                    let key = DayKey {
                        version: state.version,
                        day: index,
                        compact,
                        model: model.clone(),
                    };
                    lazy(key, move |k| {
                        day_rows(&k.model, k.day, None, k.compact, wrap)
                    })
                    .boxed()
                });
            }
            list = list.push(Some(d.date), day.boxed());
        }
    }
    let end = match state.list_end(core) {
        ListEnd::Loading => small("Loading…").boxed(),
        ListEnd::NoOlder => small("No older entries").boxed(),
        ListEnd::More => style::small_button("Show older entries")
            .on_press(wrap(Msg::More))
            .boxed(),
    };
    list = list.push(None, end);
    // Embedded: the rows are laid out beside the scrollbar, not under it;
    // the same side gap left of the rows and right of them (before the
    // scrollbar, which sits at the edge, when it is shown).
    scrollable(container(list).padding([0.0, STYLE.side]))
        .direction(Direction::Vertical(Scrollbar::new().spacing(0.0)))
        .on_scroll(move |v| {
            let offset = v.viewport.absolute_offset().y;
            let height = v.viewport.bounds.height;
            let content = v.viewport.content.height;
            // Every message rebuilds the window: none between the ends.
            (at_top(offset) || near_end(offset, height, content)).then(|| {
                wrap(Msg::Scrolled {
                    offset,
                    height,
                    content,
                })
            })
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .boxed()
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;
    use tt_core::model::{SyncMode, SyncState, SyncTarget};

    use super::*;
    use crate::ui::testing;
    use crate::ui::time_input::TimeInput;

    const H24: TimeFormat = TimeFormat { h24: true };

    /// Today at 14:00 local: entries earlier today are in the past at any
    /// time of day.
    fn now() -> Timestamp {
        today_at(14, 0)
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
        history::local_date(Timestamp::now(), &tz)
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
        let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
        assert!(ui.find("Today").is_ok());
        assert!(ui.find("Yesterday").is_ok());
        assert!(ui.find("01:30:00").is_ok(), "row duration and day total");
        assert!(ui.find("02:00:00").is_ok());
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
        let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
        assert!(ui.find("07:25:00 · break 00:35:00").is_ok());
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

    /// Whether the list shows `text` at `now`.
    fn shows(state: &HistoryView, core: &AppState, now: Timestamp, text: &str) -> bool {
        iced_test::simulator(view(state, core, None, now, false, |m| m))
            .find(text)
            .is_ok()
    }

    #[test]
    fn today_counts_the_running_entry_as_time_passes() {
        let mut core = core(vec![finished("morning", today_at(9, 0), 210)]);
        assert!(shows(&shown(&core), &core, now(), "03:30:00"));
        core.running = Some(TimeEntry::started(today_at(13, 0)));
        let mut state = shown(&core);
        assert!(shows(&state, &core, now(), "04:30:00"), "03:30 + 01:00");
        let version = state.version;
        let later = now() + SignedDuration::from_secs(1);
        state.refresh(&core, later, H24);
        assert_eq!(state.version, version, "no rebuild on a tick");
        assert!(shows(&state, &core, later, "04:30:01"));
        // A corrected start counts at once.
        core.running = Some(TimeEntry::started(today_at(13, 30)));
        state.refresh(&core, now(), H24);
        assert!(shows(&state, &core, now(), "04:00:00"));
    }

    #[test]
    fn running_break_counts_as_break() {
        let mut core = core(vec![finished("morning", today_at(9, 0), 210)]);
        core.running = Some(tt_core::breaks::entry("Lunch", today_at(13, 30), now()));
        let state = shown(&core);
        assert!(shows(&state, &core, now(), "03:30:00 · break 00:30:00"));
    }

    #[test]
    fn first_entry_of_the_day_running_shows_today() {
        let mut core = core(vec![]);
        assert!(!shows(&shown(&core), &core, now(), "Today"));
        core.running = Some(TimeEntry::started(today_at(13, 0)));
        let state = shown(&core);
        assert!(shows(&state, &core, now(), "Today"));
        assert!(shows(&state, &core, now(), "01:00:00"));
    }

    #[test]
    fn overnight_and_names() {
        let tz = TimeZone::UTC;
        let start: Timestamp = "2026-11-01T23:30:00Z".parse().unwrap();
        let mut e = finished("x", start, 105);
        assert_eq!(
            time_range(&e, &tz, H24),
            ("23:30".into(), "01:15".into(), 1)
        );
        assert_eq!(
            time_range(&e, &tz, TimeFormat { h24: false }),
            ("11:30 PM".into(), "1:15 AM".into(), 1)
        );
        assert_eq!(
            tt_core::edit::entry_names(&e, true),
            "",
            "nothing set: empty"
        );
        e.project = Some("Web".into());
        e.client = Some("Acme".into());
        e.activity = Some("Dev".into());
        assert_eq!(tt_core::edit::entry_names(&e, true), "Acme / Web · Dev");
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
        let id = |desc: &str, core: &AppState| {
            core.history
                .iter()
                .find(|e| e.description == desc)
                .unwrap()
                .id
        };
        let mut core = core(entries);
        let (synced, pending) = (id("synced", &core), id("pending", &core));
        {
            let state = shown(&core);
            let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
            assert!(
                ui.find(row_id("sync", synced)).is_err(),
                "local-only: no marks"
            );
        }
        core.current = Some(account);
        let mut state = shown(&core);
        let failed = id("failed", &core);
        {
            let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
            assert!(ui.find(row_id("sync", synced)).is_ok());
            assert!(ui.find("synced").is_ok(), "only as a description");
            ui.click(row_id("sync", pending)).unwrap();
            assert_eq!(
                ui.into_messages().collect::<Vec<_>>(),
                [Msg::Select(pending)],
                "the not-synced icon selects the row"
            );
            let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
            ui.click(row_id("sync", synced)).unwrap();
            assert_eq!(
                ui.into_messages().count(),
                0,
                "synced: a plain mark, no action"
            );
            let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
            assert!(
                ui.find("Period locked").is_err(),
                "error hidden until selected"
            );
        }
        state.update(&Msg::Select(failed), &core, now(), H24);
        let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
        assert!(ui.find("Period locked").is_ok());
        ui.click("Retry").unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Msg::Retry(failed)]);
        assert_eq!(
            state.update(&Msg::Retry(failed), &core, now(), H24),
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
        let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
        assert!(ui.find("History").is_err(), "no heading");
        assert!(ui.find("Refresh").is_err(), "Refresh is in the top row");
        ui.click(row_id("start-again", id)).unwrap();
        let msgs: Vec<Msg> = ui.into_messages().collect();
        assert_eq!(msgs, [Msg::StartAgain(id)]);
        assert_eq!(
            state.update(&Msg::StartAgain(id), &core, now(), H24),
            Some(Command::StartAgain(id))
        );
    }

    fn open(id: EntryId, target: Target) -> Msg {
        Msg::Inline(inline_edit::Msg::Open(id, target))
    }

    #[test]
    fn each_value_opens_its_own_editor_and_icons_act_on_their_own() {
        let mut e = finished("homepage", today_at(9, 0), 30);
        e.project = Some("Website".into());
        e.client = Some("Acme".into());
        let id = e.id;
        let mut core = core(vec![e.clone()]);
        core.capabilities.edit = true;
        core.capabilities.delete = true;
        let state = shown(&core);
        let msgs = |target: &str| {
            let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
            ui.click(target).unwrap();
            ui.into_messages().collect::<Vec<_>>()
        };
        assert_eq!(
            msgs("Acme / Website"),
            [open(id, Target::Names)],
            "client first"
        );
        assert_eq!(msgs("homepage"), [open(id, Target::Description)]);
        assert_eq!(msgs(&H24.clock(e.start)), [open(id, Target::Start)]);
        assert_eq!(msgs(&H24.clock(e.end.unwrap())), [open(id, Target::End)]);
        let icon = |target: iced::widget::Id| {
            let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
            ui.click(target).unwrap();
            ui.into_messages().collect::<Vec<_>>()
        };
        assert_eq!(icon(row_id("delete", id)), [Msg::Delete(id)], "no editor");
        assert_eq!(icon(row_id("start-again", id)), [Msg::StartAgain(id)]);
        // While open: the editor instead of the value, the rest unchanged.
        let edit = InlineEdit::open(1, e.clone(), Target::Description, &core);
        let mut ui = iced_test::simulator(view(&state, &core, Some(&edit), now(), false, |m| m));
        assert!(
            ui.find(iced::widget::Id::new(inline_edit::DESCRIPTION_ID))
                .is_ok()
        );
        assert!(ui.find("Acme / Website").is_ok());
        drop(ui);
        // Without edit permission: nothing opens.
        core.capabilities.edit = false;
        let state = shown(&core);
        let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
        ui.click("Acme / Website").unwrap();
        ui.click("homepage").unwrap();
        ui.click(H24.clock(e.start).as_str()).unwrap();
        assert_eq!(ui.into_messages().count(), 0, "read-only");
    }

    #[test]
    fn desktop_rows_keep_their_spacing() {
        use tt_core::os::Os;

        for os in [Os::MacOs, Os::Windows, Os::Linux] {
            testing::use_style(os);
            let mut entries = [9, 10].map(|h| finished(&format!("at {h}"), today_at(h, 0), 30));
            for e in &mut entries {
                e.project = Some("Web".into());
            }
            let mut core = core(entries.to_vec());
            core.capabilities.edit = true;
            let state = shown(&core);
            let mut ui = iced_test::Simulator::with_size(
                style::iced_settings(),
                iced::Size::new(600.0, 300.0),
                view(&state, &core, None, now(), false, |m| m),
            );
            let above_id = entries[1].id;
            let [below, above] = entries.map(|e| ui.find(row_id("row", e.id)).unwrap().bounds());
            let line = |size| style::line_height(size) + 2.0;
            let (names, description) = (line(STYLE.text_size), line(STYLE.small_text_size));
            let height = names + style::LINE_GAP + description + 4.0;
            let near = |a: f32, b: f32| assert!((a - b).abs() < 0.1, "{os:?}: {a} is not {b}");
            near(above.height, height);
            near(below.y - above.y, height + STYLE.spacing / 2.0);
            let text = ui.find("at 10").unwrap().bounds();
            near(text.y - above.y, 2.0 + names + style::LINE_GAP + 1.0);
            drop(ui);
            // Read-only without names: the description alone, in the middle.
            core.capabilities.edit = false;
            Arc::make_mut(&mut core.history)[0].project = None;
            let state = shown(&core);
            let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
            let row = ui.find(row_id("row", above_id)).unwrap().bounds();
            let text = ui.find("at 10").unwrap().bounds();
            near(text.center_y(), row.center_y());
        }
    }

    #[test]
    fn sync_mark_is_leftmost() {
        let account = AccountId::new();
        let e = with_state(
            finished("row", today_at(9, 0), 30),
            account,
            SyncState::Synced,
        );
        let id = e.id;
        let mut core = core(vec![e.clone()]);
        core.current = Some(account);
        let state = shown(&core);
        let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
        let mark = ui.find(row_id("sync", id)).unwrap().bounds();
        let start = ui.find(H24.clock(e.start).as_str()).unwrap().bounds();
        let names = ui.find("row").unwrap().bounds();
        assert!(
            mark.x < start.x && start.x < names.x,
            "{mark:?} {start:?} {names:?}"
        );
    }

    #[test]
    fn times_editor_aligns_start_and_end_and_shows_problems() {
        let e = finished("row", today_at(9, 0), 30);
        let mut core = core(vec![e.clone()]);
        core.capabilities.edit = true;
        let state = shown(&core);
        let mut edit = InlineEdit::open(1, e.clone(), Target::End, &core);
        let preview = edit.ask_preview();
        assert!(matches!(preview, Some(Command::PreviewEdit { .. })));
        assert_eq!(edit.focus_id, inline_edit::END_TIME_ID);
        {
            let mut ui =
                iced_test::simulator(view(&state, &core, Some(&edit), now(), false, |m| m));
            let mut x = |id: &'static str| ui.find(iced::widget::Id::new(id)).unwrap().bounds().x;
            assert_eq!(x(inline_edit::START_DATE_ID), x(inline_edit::END_DATE_ID));
            assert_eq!(x(inline_edit::START_TIME_ID), x(inline_edit::END_TIME_ID));
            assert!(ui.find("Checking…").is_ok(), "waits for core's preview");
        }
        let before = TimeInput::local(e.start - SignedDuration::from_mins(30));
        edit.update(
            inline_edit::Msg::End(crate::ui::time_input::Msg::Time(before.time)),
            &core,
            now(),
        );
        let mut ui = iced_test::simulator(view(&state, &core, Some(&edit), now(), false, |m| m));
        assert!(ui.find("The end must be after the start.").is_ok());
    }

    #[test]
    fn scrollbar_beside_the_row_icons() {
        let entries = (0..40)
            .map(|i| finished("row", today_at(0, 0) + SignedDuration::from_mins(i * 10), 5))
            .collect();
        let mut core = core(entries);
        core.capabilities.delete = true;
        let state = shown(&core);
        let id = core.history[0].id;
        let width = 600.0;
        let mut ui = iced_test::Simulator::with_size(
            crate::ui::style::iced_settings(),
            iced::Size::new(width, 300.0),
            view(&state, &core, None, now(), false, |m| m),
        );
        let delete = ui.find(row_id("delete", id)).unwrap().bounds();
        // The default scrollbar is 10 wide, at the right edge.
        assert!(
            delete.x + delete.width <= width - 10.0,
            "delete icon {delete:?} clear of the scrollbar"
        );
    }

    #[test]
    fn scrolling_sends_messages_only_at_the_ends() {
        let entries = (0..60)
            .map(|i| finished("row", now() - SignedDuration::from_mins(10 * (i + 1)), 5))
            .collect();
        let core = core(entries);
        let state = shown(&core);
        let mut ui = iced_test::Simulator::with_size(
            crate::ui::style::iced_settings(),
            iced::Size::new(600.0, 300.0),
            view(&state, &core, None, now(), false, |m| m),
        );
        let mut scroll = |y: f32| -> Vec<Msg> {
            ui.point_at(iced::Point::new(300.0, 150.0));
            ui.simulate([iced::Event::Mouse(iced::mouse::Event::WheelScrolled {
                delta: iced::mouse::ScrollDelta::Pixels { x: 0.0, y },
            })]);
            ui.drain().collect()
        };
        scroll(-1.0);
        assert_eq!(scroll(-500.0), [], "between the ends");
        assert_eq!(scroll(-100.0), []);
        assert!(
            matches!(scroll(-9_000.0)[..], [Msg::Scrolled { .. }]),
            "at the end"
        );
        assert!(
            matches!(scroll(9_000.0)[..], [Msg::Scrolled { .. }]),
            "at the top"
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
            state.update(&far, &core, now(), H24),
            None,
            "far from the end"
        );
        for pages in 2..=3 {
            let cmd = state.update(&to_end(), &core, now(), H24);
            assert_eq!(cmd, Some(Command::SetHistoryPages(pages)));
            assert_eq!(
                state.update(&to_end(), &core, now(), H24),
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
        assert_eq!(state.update(&to_end(), &core, now(), H24), None);
        // Three empty pages, all pulled: the end.
        core.history_loading = false;
        core.history_complete = true;
        assert_eq!(state.list_end(&core), ListEnd::NoOlder);
        assert_eq!(state.update(&Msg::More, &core, now(), H24), None);
        let mut ui = iced_test::simulator(view(&state, &core, None, now(), false, |m| m));
        assert!(ui.find("No older entries").is_ok());
    }

    #[test]
    fn running_entry_alone_keeps_the_end_reached() {
        let mut core = core(vec![]);
        core.history_pages = 3;
        assert_eq!(shown(&core).list_end(&core), ListEnd::NoOlder);
        core.running = Some(TimeEntry::started(today_at(13, 0)));
        assert_eq!(shown(&core).list_end(&core), ListEnd::NoOlder);
        // Running since before the loaded days: they go on.
        let start = now() - SignedDuration::from_hours(24 * 60);
        core.running = Some(TimeEntry::started(start));
        assert_eq!(shown(&core).list_end(&core), ListEnd::More);
    }

    #[test]
    fn another_time_zone_is_another_model() {
        let state = shown(&core(vec![]));
        let inputs = &state.model.as_ref().unwrap().inputs;
        let moved = Inputs {
            tz: TimeZone::fixed(jiff::tz::offset(-11)),
            ..inputs.clone()
        };
        assert!(inputs.same(&inputs.clone()));
        assert!(!inputs.same(&moved));
    }

    /// Typing goes on in an editor of `e` through each of `states`.
    fn assert_editor_keeps_focus(e: TimeEntry, states: &[AppState]) {
        use iced_test::core::widget::operation::focusable;
        use iced_test::runtime::user_interface::{Cache, UserInterface};

        let edit = InlineEdit::open(1, e, Target::Description, &states[0]);
        let mut renderer = testing::headless_renderer();
        let mut state = HistoryView::default();
        let mut cache = Cache::default();
        for (step, core) in states.iter().enumerate() {
            state.refresh(core, now(), H24);
            let mut ui = UserInterface::build(
                view(&state, core, Some(&edit), now(), false, |m| m),
                iced::Size::new(600.0, 400.0),
                cache,
                &mut renderer,
            );
            if step == 0 {
                let id = iced::widget::Id::new(edit.focus_id);
                ui.operate(&renderer, &mut focusable::focus(id));
            }
            let events: Vec<_> = iced_test::simulator::typewrite("a").collect();
            let messages = testing::send_events(
                &mut ui,
                &mut renderer,
                &events,
                iced::mouse::Cursor::Unavailable,
            );
            assert_eq!(messages.len(), 1, "typed at step {step}");
            cache = ui.into_cache();
        }
    }

    #[test]
    fn open_editor_keeps_focus_while_an_entry_starts_and_stops() {
        let yesterday = finished("x", today_at(9, 0) - SignedDuration::from_hours(24), 60);
        let today = finished("x", today_at(9, 0), 60);
        for e in [yesterday, today] {
            let idle = core(vec![e.clone()]);
            let mut running = idle.clone();
            running.running = Some(TimeEntry::started(today_at(13, 0)));
            let stopped = core(vec![e.clone(), finished("new", today_at(13, 0), 30)]);
            assert_editor_keeps_focus(e, &[idle, running, stopped]);
        }
    }

    #[test]
    fn breaks_under_a_second_are_not_shown() {
        let totals = Totals {
            work: SignedDuration::from_mins(90),
            breaks: SignedDuration::from_millis(600),
        };
        assert_eq!(day_total(totals), "01:30:00");
    }

    #[test]
    fn lost_request_is_sent_again_after_a_refresh() {
        let core = core(vec![]);
        let mut state = shown(&core);
        assert_eq!(
            state.update(&Msg::More, &core, now(), H24),
            Some(Command::SetHistoryPages(2))
        );
        assert_eq!(state.update(&Msg::More, &core, now(), H24), None);
        // A tick or snapshot later, core still shows 1 page: ask again.
        state.refresh(&core, now(), H24);
        assert_eq!(
            state.update(&Msg::More, &core, now(), H24),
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
        assert_eq!(state.update(&top, &core, now(), H24), None);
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
            state.update(&top, &core, now(), H24),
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
