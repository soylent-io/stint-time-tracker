//! In-place editing of an entry's values (history rows and the running
//! entry): the names label turns into a searchable drop-down, the
//! description into a text field, the times into aligned date and time
//! inputs. Enter accepts, Escape or a click elsewhere rolls back. Times and
//! the sync mode are checked with core's preview (linked changes, overlap)
//! before saving; other values save at once.

use std::any::Any;
use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use iced::advanced::widget::operation::{self, Focusable, Scrollable, Text, TextInput};
use iced::advanced::widget::{Id, Meta, Operation, Tree, Widget, tree};
use iced::advanced::{Layout, Shell, layout, overlay, renderer};
use iced::widget::Widget as _;
use iced::widget::{Column, column, combo_box, container, row, space, text_input};
use iced::{
    Alignment, Element, Event, Length, Padding, Point, Rectangle, Renderer, Size, Theme, Vector,
    keyboard, mouse, touch, window,
};
use jiff::Timestamp;
use tt_core::edit::{self, EditPreview, LinkedChange, Overlap};
use tt_core::model::{Catalog, EntryId, EntryKind, Rgb, SyncMode, TimeEntry, same_name};
use tt_core::timer;
use tt_core::worker::{AppState, Change, Command};

use super::TimeFormat;
use super::calendar::Picker;
use super::names;
use super::style::{self, STYLE, one_line, small, small_button};
use super::time_input::{self, Inline, Need, TimeInput};

/// Widget ids of the inputs, for focus.
pub const NAMES_ID: &str = "inline-names";
pub const DESCRIPTION_ID: &str = "inline-description";
pub const START_DATE_ID: &str = "inline-start-date";
pub const START_TIME_ID: &str = "inline-start-time";
pub const END_DATE_ID: &str = "inline-end-date";
pub const END_TIME_ID: &str = "inline-end-time";

/// Width of the labels in front of the time inputs, so the inputs line up.
const LABEL_WIDTH: f32 = 48.0;

/// An item of the names drop-down.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Choice {
    /// A project with its client, optionally with one of its activities.
    Project {
        client: Option<String>,
        project: String,
        activity: Option<String>,
    },
    /// No client, project or activity (Start view).
    #[default]
    NoProject,
    /// A break type.
    Break(String),
}

impl fmt::Display for Choice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Project {
                client,
                project,
                activity,
            } => f.write_str(&edit::names_label(
                client.as_deref(),
                Some(project),
                activity.as_deref(),
            )),
            Self::NoProject => f.write_str("No project"),
            Self::Break(name) => f.write_str(name),
        }
    }
}

/// Which value is edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Names,
    Description,
    Start,
    End,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// Edit this value of this entry.
    Open(EntryId, Target),
    Pick(Choice),
    Description(String),
    Start(time_input::Msg),
    End(time_input::Msg),
    Mode(SyncMode),
    /// Enter, or Save under the entry.
    Accept,
    /// Move the times to the overlapping entry's boundary.
    Adjust,
    /// Save although the entry overlaps another one.
    SaveAnyway,
    /// Escape, a click elsewhere or Cancel, for the editor with this serial.
    Cancel(u64),
}

/// What the app does after a message.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Stay,
    /// Ask core (a preview).
    Send(Command),
    /// Focus this input.
    Focus(&'static str),
    /// Scroll the input with this id into view.
    Reveal(&'static str),
    /// Send this change and close; kept until core accepts it.
    Save(Command),
    /// Close without saving.
    Close,
}

/// A time field that keeps the exact instant (with seconds) while its text
/// is unchanged, so an untouched field saves the original time.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TimeField {
    input: TimeInput,
    shown: TimeInput,
    exact: Timestamp,
    /// The date's calendar.
    picker: Picker,
}

impl TimeField {
    fn at(t: Timestamp) -> Self {
        let input = TimeInput::local(t);
        Self {
            shown: input.clone(),
            input,
            exact: t,
            picker: Picker::Closed,
        }
    }

    fn parse(&self, what: &str) -> Result<Timestamp, String> {
        if self.input == self.shown {
            Ok(self.exact)
        } else {
            self.input.parse(what)
        }
    }
}

/// The times and mode a preview is (or was asked) for.
type PreviewKey = (Timestamp, Option<Timestamp>, Option<SyncMode>);

/// The open times editor.
#[derive(Debug)]
struct Times {
    start: TimeField,
    /// `None` for the running entry.
    end: Option<TimeField>,
    /// The entry's sync mode at the current provider, when opened and now.
    initial_mode: Option<SyncMode>,
    mode: Option<SyncMode>,
    preview: Option<EditPreview>,
    /// The last preview asked for (not asked again while unchanged).
    requested: Option<PreviewKey>,
    /// Enter came before the preview for these values.
    accept_pending: bool,
}

#[derive(Debug)]
enum Field {
    Names {
        state: combo_box::State<Choice>,
        /// The last pick (shown again when its save is refused).
        picked: Option<Choice>,
    },
    Description(String),
    Times(Box<Times>),
}

/// A finger that moves further scrolls: iced's `touch::TAP_SLOP`, which
/// `iced` does not export.
const TAP_SLOP: f32 = 8.0;

type Pressed = Arc<Mutex<Option<Press>>>;

/// A finger that went down.
#[derive(Debug, Clone, Copy)]
struct Press {
    /// The date field under it, if it is on one.
    field: Option<&'static str>,
    finger: touch::Finger,
    origin: Point,
    at: Instant,
}

impl Press {
    fn new(field: Option<&'static str>, finger: touch::Finger, origin: Point) -> Self {
        Self {
            field,
            finger,
            origin,
            at: Instant::now(),
        }
    }
}

/// A finger held longer opens the text field's menu: iced's
/// `touch::LONG_PRESS`, not exported either.
const LONG_PRESS: Duration = Duration::from_millis(500);

/// Click-away state of an open editor (see [`area`] and [`root`]). A finger
/// counts when it is lifted, unless it moved: then it scrolled.
#[derive(Debug, Clone, Default)]
pub struct Dismissal {
    /// Grows with every opened editor; Cancel names the one it closes.
    pub serial: u64,
    /// Set by a press inside the editor's area.
    inside: Arc<AtomicBool>,
    /// The finger that went down outside it, and where.
    outside: Pressed,
    /// The finger that went down on a date field, and where.
    on_date: Pressed,
    /// Where the content may be: without the system areas and the keyboard.
    bounds: Arc<Mutex<Option<Rectangle>>>,
}

impl Dismissal {
    pub fn new(serial: u64) -> Self {
        Self {
            serial,
            ..Self::default()
        }
    }
}

/// The open in-place editor, for one value of one entry.
#[derive(Debug)]
pub struct InlineEdit {
    pub dismissal: Dismissal,
    pub id: EntryId,
    /// The input that takes focus.
    pub focus_id: &'static str,
    original: TimeEntry,
    field: Field,
    /// Why the last accepted value cannot be saved.
    problem: Option<String>,
}

/// The active projects as "Client / Project" (`recent` project names first,
/// then alphabetically), each followed by "· Activity" items for its
/// activities when `activities`.
pub fn choices(catalog: &Catalog, activities: bool, recent: &[String]) -> Vec<Choice> {
    let rank = |name: &str| {
        recent
            .iter()
            .position(|r| same_name(r, name))
            .unwrap_or(usize::MAX)
    };
    let mut projects: Vec<_> = catalog
        .projects
        .iter()
        .filter(|p| !p.archived)
        .map(|p| {
            let client = p
                .client_id
                .as_deref()
                .and_then(|id| catalog.client_name(id))
                .map(str::to_owned);
            let key = (
                rank(&p.name),
                edit::names_label(client.as_deref(), Some(&p.name), None).to_lowercase(),
            );
            (key, p, client)
        })
        .collect();
    projects.sort_by(|a, b| a.0.cmp(&b.0));
    // Active activities by project (`None`: workspace-wide).
    let mut by_project: HashMap<Option<&str>, Vec<&str>> = HashMap::new();
    if activities {
        for a in catalog.activities.iter().filter(|a| !a.archived) {
            by_project
                .entry(a.project_id.as_deref())
                .or_default()
                .push(&a.name);
        }
    }
    let mut all = Vec::new();
    for (_, p, client) in projects {
        let project = |activity: Option<&str>| Choice::Project {
            client: client.clone(),
            project: p.name.clone(),
            activity: activity.map(str::to_owned),
        };
        all.push(project(None));
        let shared = by_project.get(&None).into_iter().flatten();
        let own = by_project.get(&Some(p.id.as_str())).into_iter().flatten();
        let mut names: Vec<&str> = shared.chain(own).copied().collect();
        names.sort_by_cached_key(|n| n.to_lowercase());
        all.extend(names.into_iter().map(|a| project(Some(a))));
    }
    all
}

/// The break types to offer, with `current` first when it is not one.
pub fn break_choices(core: &AppState, current: &str) -> Vec<Choice> {
    let mut names: Vec<String> = tt_core::breaks::available(&core.capabilities, &core.catalog)
        .into_iter()
        .map(|t| t.name)
        .collect();
    if !names.iter().any(|n| n == current) {
        names.insert(0, current.to_owned());
    }
    names.into_iter().map(Choice::Break).collect()
}

/// `entry` with the picked names: a project with its client (and the
/// picked activity, or its own when the project allows it), or a break type.
pub fn apply(entry: &TimeEntry, pick: &Choice, catalog: &Catalog) -> TimeEntry {
    match pick {
        Choice::Project {
            client,
            project,
            activity,
        } => {
            let project_id = catalog.project_by_name(project).map(|p| p.id.as_str());
            let kept = entry.activity.clone().filter(|name| {
                names::allowed_activities(catalog, project_id).any(|a| same_name(a, name))
            });
            TimeEntry {
                client: client.clone(),
                project: Some(project.clone()),
                activity: activity.clone().or(kept),
                ..entry.clone()
            }
        }
        Choice::NoProject => TimeEntry {
            client: None,
            project: None,
            activity: None,
            ..entry.clone()
        },
        // The current type, even an unset one shown by its generic name.
        Choice::Break(name) if name == tt_core::breaks::name(entry) => entry.clone(),
        Choice::Break(name) => TimeEntry {
            kind: EntryKind::Break {
                break_type: Some(name.clone()),
            },
            ..entry.clone()
        },
    }
}

/// Core's rules for `edited` (required fields, times), as a message.
fn check_edit(
    original: &TimeEntry,
    edited: &TimeEntry,
    core: &AppState,
    now: Timestamp,
) -> Result<(), String> {
    timer::check_edit(
        original,
        edited,
        now,
        &core.capabilities,
        &core.provider_name,
    )
    .map_err(|e| e.to_string())
}

impl Times {
    fn new(entry: &TimeEntry, core: &AppState) -> Self {
        let mode = core
            .current
            .and_then(|a| entry.target(a))
            .map(|t| t.sync_mode);
        Self {
            start: TimeField::at(entry.start),
            end: entry.end.map(TimeField::at),
            initial_mode: mode,
            mode,
            preview: None,
            requested: None,
            accept_pending: false,
        }
    }

    /// The entry with these times, or why they do not parse.
    fn edited(&self, original: &TimeEntry) -> Result<TimeEntry, String> {
        let start = self.start.parse("start")?;
        let end = self.end.as_ref().map(|f| f.parse("end")).transpose()?;
        Ok(TimeEntry {
            start,
            end,
            ..original.clone()
        })
    }

    fn close_calendars(&mut self) {
        self.start.picker.close();
        if let Some(end) = &mut self.end {
            end.picker.close();
        }
    }

    /// The mode to send: only a change.
    fn new_mode(&self) -> Option<SyncMode> {
        self.mode.filter(|_| self.mode != self.initial_mode)
    }

    fn key(&self, edited: &TimeEntry) -> PreviewKey {
        (edited.start, edited.end, self.new_mode())
    }

    /// A preview request for the current values, unless already asked.
    fn ask_preview(&mut self, original: &TimeEntry) -> Option<Command> {
        let entry = self.edited(original).ok()?;
        let key = self.key(&entry);
        if self.requested == Some(key) {
            return None;
        }
        self.requested = Some(key);
        Some(Command::PreviewEdit { entry, mode: key.2 })
    }

    /// The preview, if it was computed for these values.
    fn fresh_preview(&self, edited: &TimeEntry) -> Option<&EditPreview> {
        let key = self.key(edited);
        self.preview
            .as_ref()
            .filter(|p| (p.start, p.end, p.mode) == key)
    }

    /// The edited entry, or why it cannot be saved.
    fn check(
        &self,
        original: &TimeEntry,
        core: &AppState,
        now: Timestamp,
    ) -> Result<TimeEntry, String> {
        let edited = self.edited(original)?;
        check_edit(original, &edited, core, now)?;
        Ok(edited)
    }

    /// Saves when the values are valid and a fresh preview shows no
    /// overlap, or one the user accepts (`anyway`); unchanged values close.
    fn save(
        &mut self,
        original: &TimeEntry,
        core: &AppState,
        now: Timestamp,
        anyway: bool,
    ) -> Outcome {
        let Ok(entry) = self.check(original, core, now) else {
            return Outcome::Stay;
        };
        if (entry.start, entry.end) == (original.start, original.end) && self.new_mode().is_none() {
            return Outcome::Close;
        }
        let Some(preview) = self.fresh_preview(&entry) else {
            self.accept_pending = !anyway;
            return Outcome::Stay;
        };
        match &preview.overlap {
            Some(o) if !(anyway && o.allowed) => return Outcome::Stay,
            None if anyway => return Outcome::Stay,
            _ => {}
        }
        Outcome::Save(Command::Change(Change::Edit {
            mode: self.new_mode(),
            linked: preview.linked.clone(),
            entry,
        }))
    }
}

impl InlineEdit {
    /// Opens `target` of `entry`; the times then want a preview
    /// ([`Self::ask_preview`]).
    pub fn open(serial: u64, entry: TimeEntry, target: Target, core: &AppState) -> Self {
        let (field, focus_id) = match target {
            Target::Names => (
                Field::Names {
                    state: combo_box::State::new(if entry.is_break() {
                        break_choices(core, tt_core::breaks::name(&entry))
                    } else {
                        choices(&core.catalog, core.capabilities.activities, &[])
                    }),
                    picked: None,
                },
                NAMES_ID,
            ),
            Target::Description => (
                Field::Description(entry.description.clone()),
                DESCRIPTION_ID,
            ),
            Target::Start => (
                Field::Times(Box::new(Times::new(&entry, core))),
                START_TIME_ID,
            ),
            Target::End => (
                Field::Times(Box::new(Times::new(&entry, core))),
                END_TIME_ID,
            ),
        };
        Self {
            dismissal: Dismissal::new(serial),
            id: entry.id,
            focus_id,
            original: entry,
            field,
            problem: None,
        }
    }

    /// Saves a value that moves no time at once (no preview needed:
    /// providers link changes to time moves only).
    fn save_now(&mut self, edited: TimeEntry, core: &AppState, now: Timestamp) -> Outcome {
        if edited == self.original {
            return Outcome::Close;
        }
        if let Err(e) = check_edit(&self.original, &edited, core, now) {
            self.problem = Some(e);
            return Outcome::Stay;
        }
        Outcome::Save(Command::Change(Change::Edit {
            entry: edited,
            mode: None,
            linked: vec![],
        }))
    }

    /// The text of the start's date field.
    #[cfg(test)]
    pub fn start_date(&self) -> String {
        match &self.field {
            Field::Times(t) => t.start.input.date.clone(),
            _ => panic!("no times"),
        }
    }

    /// The entry as it was when the editor opened.
    pub fn original(&self) -> &TimeEntry {
        &self.original
    }

    pub fn update(&mut self, msg: Msg, core: &AppState, now: Timestamp) -> Outcome {
        let original = &self.original;
        match (msg, &mut self.field) {
            (Msg::Pick(choice), Field::Names { picked, .. }) => {
                let edited = apply(original, &choice, &core.catalog);
                *picked = Some(choice);
                self.save_now(edited, core, now)
            }
            (Msg::Description(d), Field::Description(text)) => {
                *text = d;
                self.problem = None;
                Outcome::Stay
            }
            (Msg::Accept, Field::Description(text)) => {
                let edited = TimeEntry {
                    description: text.trim().to_owned(),
                    ..original.clone()
                };
                self.save_now(edited, core, now)
            }
            (Msg::Accept, Field::Times(t)) => {
                // Not over the notice why it cannot save.
                t.close_calendars();
                t.save(original, core, now, false)
            }
            (Msg::SaveAnyway, Field::Times(t)) => t.save(original, core, now, true),
            (msg, Field::Times(t)) => {
                let mut need = None;
                match msg {
                    Msg::Start(m) => {
                        let asked = t.start.input.apply(m, &mut t.start.picker);
                        need = asked.map(|need| (need, START_DATE_ID));
                        if let Some(end) = &mut t.end {
                            end.picker = Picker::Closed;
                        }
                    }
                    Msg::End(m) => {
                        if let Some(end) = &mut t.end {
                            let asked = end.input.apply(m, &mut end.picker);
                            need = asked.map(|need| (need, END_DATE_ID));
                        }
                        t.start.picker = Picker::Closed;
                    }
                    Msg::Mode(m) => t.mode = Some(m),
                    Msg::Adjust => {
                        let adjusted = t.edited(original).ok().and_then(|e| {
                            t.fresh_preview(&e)
                                .and_then(|p| p.overlap.as_ref())
                                .map(|o| o.adjusted)
                        });
                        if let Some((start, end)) = adjusted {
                            t.start = TimeField::at(start);
                            if let (Some(field), Some(end)) = (&mut t.end, end) {
                                *field = TimeField::at(end);
                            }
                        }
                    }
                    _ => return Outcome::Stay,
                }
                t.accept_pending = false;
                match need {
                    Some((Need::Focus, id)) => return Outcome::Focus(id),
                    Some((Need::Reveal, id)) => return Outcome::Reveal(id),
                    None => {}
                }
                t.ask_preview(original).map_or(Outcome::Stay, Outcome::Send)
            }
            _ => Outcome::Stay,
        }
    }

    /// Accepts core's preview for this entry; saves when Enter was waiting
    /// for it and it shows nothing to confirm.
    pub fn preview(&mut self, preview: EditPreview, core: &AppState, now: Timestamp) -> Outcome {
        let Field::Times(t) = &mut self.field else {
            return Outcome::Stay;
        };
        if preview.id != self.original.id {
            return Outcome::Stay;
        }
        // An overlap waits for Adjust or Save anyway (`save` stays).
        let clear = preview.linked.is_empty();
        t.preview = Some(preview);
        let fresh = t
            .edited(&self.original)
            .is_ok_and(|e| t.fresh_preview(&e).is_some());
        if t.accept_pending && fresh {
            t.accept_pending = false;
            if clear {
                return t.save(&self.original, core, now, false);
            }
        }
        Outcome::Stay
    }

    /// Reopens the editor after core refused its save, as `serial`.
    pub fn refused(&mut self, serial: u64) {
        self.dismissal.serial = serial;
        if let Field::Times(t) = &mut self.field {
            // Ask again: the neighbours may have changed.
            t.requested = None;
            t.preview = None;
            t.start.picker = Picker::Closed;
            if let Some(end) = &mut t.end {
                end.picker = Picker::Closed;
            }
        }
    }

    /// A preview request for the times after opening, unless already asked.
    pub fn ask_preview(&mut self) -> Option<Command> {
        match &mut self.field {
            Field::Times(t) => t.ask_preview(&self.original),
            _ => None,
        }
    }

    pub fn cancel<M>(&self, wrap: impl Fn(Msg) -> M) -> M {
        wrap(Msg::Cancel(self.dismissal.serial))
    }
}

/// The open editor of entry `id`, if `editing` is it.
fn open_for(editing: Option<&InlineEdit>, id: EntryId) -> Option<&InlineEdit> {
    editing.filter(|e| e.id == id)
}

/// A value that opens its editor on a click (`open`), or plain content.
pub fn value<'a, M: Clone + 'a>(
    content: impl iced::widget::Widget<M> + 'a,
    open: Option<M>,
) -> Element<'a, M> {
    match open {
        None => content.boxed(),
        Some(msg) => style::field(content).on_press(msg).boxed(),
    }
}

/// The names label (on `color`, one line); with `id` set a click turns it
/// into the drop-down, shown while `editing` is its editor. `lean`: the
/// label's padding inside its touch area.
pub fn names<'a, M: Clone + 'static>(
    label: &str,
    color: Option<Rgb>,
    size: f32,
    id: Option<EntryId>,
    editing: Option<&'a InlineEdit>,
    lean: Padding,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    if let Some(edit) = id.and_then(|id| open_for(editing, id))
        && let Field::Names { state, picked } = &edit.field
    {
        // On a touch screen Cancel is under it (see `notice`).
        return combo(
            state,
            label,
            picked.as_ref(),
            size,
            edit.cancel(wrap),
            move |c| wrap(Msg::Pick(c)),
        );
    }
    let open = id.map(|id| wrap(Msg::Open(id, Target::Names)));
    if label.is_empty() && open.is_some() && style::is_touch() {
        return value(container(placeholder(NO_PROJECT)).padding(lean), open);
    }
    let label = match one_line(label, color, size) {
        // Nothing: takes no line, not even an empty one.
        nothing if label.is_empty() => nothing,
        names => container(names).padding(lean).boxed(),
    };
    value(label, open)
}

/// A names drop-down that takes focus by [`NAMES_ID`]: typing filters,
/// Enter or a click picks, losing focus sends `close`.
pub fn combo<'a, M: Clone + 'static>(
    state: &'a combo_box::State<Choice>,
    placeholder: &str,
    selection: Option<&Choice>,
    size: f32,
    close: M,
    pick: impl Fn(Choice) -> M + 'static,
) -> Element<'a, M> {
    combo_box(state, placeholder.to_owned(), selection, pick)
        .id(NAMES_ID)
        .on_close(close)
        .size(size)
        .padding(style::touch_padding(size, text_input::DEFAULT_PADDING))
        .width(Length::Fill)
        .boxed()
}

/// Shown on a touch screen in place of an empty value: no hover shows
/// where to tap.
pub const NO_DESCRIPTION: &str = "Add description";
pub const NO_PROJECT: &str = "Add project";

fn placeholder<'a, M: 'a>(text: &'static str) -> Element<'a, M> {
    small(text).style(iced::widget::text::secondary).boxed()
}

/// The description: a click turns it into a text field (Enter saves).
pub fn description<'a, M: Clone + 'static>(
    text: &str,
    id: Option<EntryId>,
    editing: Option<&'a InlineEdit>,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    if let Some(edit) = id.and_then(|id| open_for(editing, id))
        && let Field::Description(value) = &edit.field
    {
        return style::input("Description", value, STYLE.small_text_size)
            .id(DESCRIPTION_ID)
            .on_input(move |d| wrap(Msg::Description(d)))
            .on_submit(wrap(Msg::Accept))
            .boxed();
    }
    let label: Element<'a, M> = if text.is_empty() && id.is_some() && style::is_touch() {
        placeholder(NO_DESCRIPTION)
    } else if text.is_empty() {
        // Still a target to click: one empty line.
        space()
            .width(Length::Fill)
            .height(STYLE.small_text_size * 1.3)
            .boxed()
    } else {
        one_line(text, None, STYLE.small_text_size)
    };
    match id {
        None => label,
        Some(id) => style::field(label)
            .width(Length::Fill)
            .on_press(wrap(Msg::Open(id, Target::Description)))
            .boxed(),
    }
}

/// The times editor of entry `id`, while `editing` is it.
pub fn times_editor<'a, M: Clone + 'static>(
    id: EntryId,
    editing: Option<&'a InlineEdit>,
    modes: &[SyncMode],
    now: Timestamp,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Option<Element<'a, M>> {
    let edit = open_for(editing, id)?;
    let Field::Times(t) = &edit.field else {
        return None;
    };
    let line = |label, field: &'a TimeField, ids, msg| {
        let inline = Inline {
            ids,
            picker: &field.picker,
            dismissal: &edit.dismissal,
            now,
        };
        time_line(label, &field.input, inline, msg, wrap)
    };
    let mut col = column![line(
        "Start",
        &t.start,
        (START_DATE_ID, START_TIME_ID),
        Msg::Start
    )]
    .spacing(STYLE.spacing / 2.0);
    if let Some(end) = &t.end {
        col = col.push(line("End", end, (END_DATE_ID, END_TIME_ID), Msg::End));
    }
    if modes.len() > 1 && t.initial_mode.is_some() {
        col = col.push(
            row![
                small("Sync as").width(LABEL_WIDTH),
                style::drop_down_sized(
                    modes.to_vec(),
                    t.mode,
                    move |m| wrap(Msg::Mode(m)),
                    STYLE.small_text_size,
                ),
            ]
            .spacing(STYLE.spacing)
            .align_y(Alignment::Center)
            .boxed(),
        );
    }
    Some(col.boxed())
}

/// "Start  [date] [time]", the label of a fixed width so lines align.
fn time_line<'a, M: Clone + 'static>(
    label: &'static str,
    input: &'a TimeInput,
    inline: Inline<'a>,
    msg: fn(time_input::Msg) -> Msg,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    row![
        small(label).width(LABEL_WIDTH),
        time_input::fields(
            input,
            Some(inline),
            STYLE.small_text_size,
            move |m| wrap(msg(m)),
            Some(wrap(Msg::Accept)),
        ),
    ]
    .spacing(STYLE.spacing / 2.0)
    .align_y(Alignment::Center)
    .boxed()
}

/// "Project A will end at 10:15 instead of 10:30."
pub fn linked_text(change: &LinkedChange, time: TimeFormat) -> Vec<String> {
    let mut lines = Vec::new();
    if change.start.0 != change.start.1 {
        lines.push(format!(
            "{} will start at {} instead of {}.",
            change.label,
            time.clock(change.start.1),
            time.clock(change.start.0)
        ));
    }
    if change.end.0 != change.end.1 {
        lines.push(format!(
            "{} will end at {} instead of {}.",
            change.label,
            time.clock_or_now(change.end.1),
            time.clock_or_now(change.end.0)
        ));
    }
    lines
}

fn overlap_warning<'a, M: 'a>(
    o: &Overlap,
    provider: &str,
    time: TimeFormat,
) -> Column<Element<'a, M>> {
    let mut col = column![small(format!(
        "This overlaps {} ({} – {}).",
        o.label,
        time.clock(o.other_start),
        time.clock_or_now(o.other_end)
    ))]
    .spacing(STYLE.spacing / 2.0);
    if !o.allowed {
        col = col.push(small(edit::overlap_refused(provider)).boxed());
    }
    col
}

/// Save, if there is something to press it for, and Cancel under an editor
/// on a touch screen, which has no Enter and Escape.
pub fn touch_buttons<'a, M: Clone + 'a>(save: Option<M>, cancel: M) -> Option<Element<'a, M>> {
    style::is_touch().then(|| {
        row![
            save.map(|m| small_button("Save").on_press(m)),
            small_button("Cancel").on_press(cancel),
        ]
        .spacing(STYLE.spacing)
        .boxed()
    })
}

/// What the open editor of entry `id` has to say under it: why it cannot
/// save, "Checking…", the provider's linked changes, an overlap; the times
/// add Save and Cancel, or over an overlap Adjust, Save anyway and Cancel.
/// On a touch screen, without Enter and Escape, the description has Save and
/// Cancel too, and the names, where a pick saves, Cancel.
pub fn notice<'a, M: Clone + 'static>(
    id: EntryId,
    editing: Option<&'a InlineEdit>,
    core: &AppState,
    now: Timestamp,
    time: TimeFormat,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Option<Element<'a, M>> {
    let edit = open_for(editing, id)?;
    let Field::Times(t) = &edit.field else {
        let problem = edit.problem.as_ref().map(|p| small(p.clone()));
        let save = matches!(edit.field, Field::Description(_)).then(|| wrap(Msg::Accept));
        let buttons = touch_buttons(save, edit.cancel(wrap));
        return (problem.is_some() || buttons.is_some()).then(|| {
            column![problem, buttons]
                .spacing(STYLE.spacing / 2.0)
                .boxed()
        });
    };
    let mut col: Column<Element<'a, M>> = column![].spacing(STYLE.spacing / 2.0);
    let mut save = Some(small_button("Save"));
    let mut buttons = row![].spacing(STYLE.spacing);
    match t.check(&edit.original, core, now) {
        Err(problem) => col = col.push(small(problem).boxed()),
        Ok(edited) => match t.fresh_preview(&edited) {
            None => col = col.push(small("Checking…").boxed()),
            Some(preview) => {
                for line in preview.linked.iter().flat_map(|c| linked_text(c, time)) {
                    col = col.push(small(line).boxed());
                }
                match &preview.overlap {
                    Some(o) => {
                        col = col.push(overlap_warning(o, &core.provider_name, time).boxed());
                        buttons = buttons.push(small_button("Adjust").on_press(wrap(Msg::Adjust)));
                        save = o
                            .allowed
                            .then(|| small_button("Save anyway").on_press(wrap(Msg::SaveAnyway)));
                    }
                    None => save = save.map(|s| s.on_press(wrap(Msg::Accept))),
                }
            }
        },
    }
    let buttons = buttons
        .extend(save)
        .push(small_button("Cancel").on_press(edit.cancel(wrap)));
    Some(col.push(buttons.boxed()).boxed())
}

/// `content` (an open editor's entry or value, with its notice): presses
/// inside it do not count as a click elsewhere for [`root`]. On a touch
/// screen iced scrolls all of it, not only its field, above the keyboard.
/// Plain content without `open`.
pub fn area<'a, M: Clone + 'a>(
    content: impl iced::widget::Widget<M> + 'a,
    open: Option<&Dismissal>,
) -> Element<'a, M> {
    let content = content.boxed();
    match open {
        None => content,
        Some(d) => Wrapper {
            content,
            role: Role::Area(d.inside.clone()),
        }
        .boxed(),
    }
}

/// `content` (the window or dialog) while an editor is `open`: Escape, and
/// a press outside its [`area`], send `cancel` with its serial. Presses over
/// a drop-down menu (an overlay) do not count.
pub fn root<'a, M: Clone + 'a>(
    content: impl iced::widget::Widget<M> + 'a,
    open: Option<&Dismissal>,
    cancel: impl Fn(u64) -> M,
) -> Element<'a, M> {
    root_with(content, open, &cancel, &cancel)
}

/// [`root`] with separate messages for Escape (`escape`) and a press
/// outside (`away`).
pub fn root_with<'a, M: Clone + 'a>(
    content: impl iced::widget::Widget<M> + 'a,
    open: Option<&Dismissal>,
    escape: impl Fn(u64) -> M,
    away: impl Fn(u64) -> M,
) -> Element<'a, M> {
    let content = content.boxed();
    match open {
        None => content,
        Some(d) => Wrapper {
            content,
            role: Role::Root {
                inside: d.inside.clone(),
                outside: d.outside.clone(),
                bounds: d.bounds.clone(),
                escape: escape(d.serial),
                away: away(d.serial),
            },
        }
        .boxed(),
    }
}

/// A date field with the widget id `id`: a click sends `click`, Down while
/// it has the focus `down`.
pub(super) fn on_date<'a, M: Clone + 'a>(
    content: impl iced::widget::Widget<M> + 'a,
    id: &'static str,
    open: &Dismissal,
    click: Option<M>,
    down: Option<M>,
) -> Element<'a, M> {
    Wrapper {
        content: content.boxed(),
        role: Role::Date {
            id,
            pressed: open.on_date.clone(),
            click,
            down,
        },
    }
    .boxed()
}

/// `content` (an overlay's), whose `keys` come before the window's.
pub(super) fn on_keys<'a, M: Clone + 'a>(
    content: impl iced::widget::Widget<M> + 'a,
    keys: impl Fn(&keyboard::Key, keyboard::Modifiers) -> Option<M> + 'a,
) -> Element<'a, M> {
    Wrapper {
        content: content.boxed(),
        role: Role::Keys(Box::new(keys)),
    }
    .boxed()
}

/// `content` in an [`area`]: its overlay has the room of the whole [`root`],
/// not only of the scrolled part around it. Sends the message of `sight` while
/// it is in sight (true; on a touch screen wholly) or out of it.
pub(super) fn in_window<'a, M: Clone + 'a>(
    content: impl iced::widget::Widget<M> + 'a,
    open: &Dismissal,
    sight: Option<(bool, M)>,
) -> Element<'a, M> {
    Wrapper {
        content: content.boxed(),
        role: Role::Within {
            bounds: open.bounds.clone(),
            sight,
        },
    }
    .boxed()
}

/// `content`, not drawn while an opaque layer covers it.
pub fn layer<'a, M: Clone + 'a>(content: Element<'a, M>, covered: bool) -> Element<'a, M> {
    Wrapper {
        content,
        role: Role::Layer { covered },
    }
    .boxed()
}

/// A transparent wrapper with one extra duty.
struct Wrapper<'a, M> {
    content: Element<'a, M>,
    role: Role<'a, M>,
}

/// Turns a key into a message.
type Keys<'a, M> = Box<dyn Fn(&keyboard::Key, keyboard::Modifiers) -> Option<M> + 'a>;

enum Role<'a, M> {
    /// Marks presses inside.
    Area(Arc<AtomicBool>),
    /// Sends `escape` on Escape and `away` on presses no area marked.
    Root {
        inside: Arc<AtomicBool>,
        outside: Pressed,
        bounds: Arc<Mutex<Option<Rectangle>>>,
        escape: M,
        away: M,
    },
    /// See [`on_date`].
    Date {
        id: &'static str,
        pressed: Pressed,
        click: Option<M>,
        down: Option<M>,
    },
    /// See [`on_keys`].
    Keys(Keys<'a, M>),
    /// See [`in_window`].
    Within {
        bounds: Arc<Mutex<Option<Rectangle>>>,
        sight: Option<(bool, M)>,
    },
    Layer {
        covered: bool,
    },
}

/// Passes an operation on, with the bounds of the whole area for its fields.
struct WholeArea<'a> {
    operation: &'a mut dyn Operation,
    bounds: Rectangle,
}

impl Operation for WholeArea<'_> {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        let bounds = self.bounds;
        self.operation
            .traverse(&mut |operation| operate(&mut WholeArea { operation, bounds }));
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle, viewport: &Rectangle) {
        self.operation.container(id, bounds, viewport);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content: Size,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        self.operation
            .scrollable(id, bounds, content, translation, state);
    }

    fn focusable(&mut self, id: Option<&Id>, _: Rectangle, state: &mut dyn Focusable) {
        self.operation.focusable(id, self.bounds, state);
    }

    fn text_input(&mut self, id: Option<&Id>, bounds: Rectangle, state: &mut dyn TextInput) {
        self.operation.text_input(id, bounds, state);
    }

    fn text(&mut self, id: Option<&Id>, bounds: Rectangle, text: &mut dyn Text) {
        self.operation.text(id, bounds, text);
    }

    fn custom(&mut self, id: Option<&Id>, bounds: Rectangle, state: &mut dyn Any) {
        self.operation.custom(id, bounds, state);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn is_press(event: &Event) -> bool {
    matches!(
        event,
        Event::Mouse(mouse::Event::ButtonPressed(_))
            | Event::Touch(touch::Event::FingerPressed { .. })
    )
}

/// On a touch screen wholly.
fn in_sight(bounds: Rectangle, viewport: &Rectangle) -> bool {
    if style::is_touch() {
        bounds.is_within(viewport)
    } else {
        bounds.intersects(viewport)
    }
}

/// A repeated Enter or Escape.
fn is_held_key(event: &Event) -> bool {
    matches!(
        event,
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(keyboard::key::Named::Enter | keyboard::key::Named::Escape),
            repeat: true,
            ..
        })
    )
}

/// The finger `pressed` on `field`, forgotten, if it is lifted without having
/// scrolled.
fn tap(
    event: &Event,
    pressed: &Mutex<Option<Press>>,
    field: Option<&'static str>,
) -> Option<Press> {
    let Event::Touch(
        touch::Event::FingerLifted { id, position, .. }
        | touch::Event::FingerLost { id, position, .. },
    ) = event
    else {
        return None;
    };
    let press = lock(pressed).take_if(|p| p.finger == *id && p.field == field)?;
    let lifted = matches!(event, Event::Touch(touch::Event::FingerLifted { .. }));
    (lifted && press.origin.distance(*position) <= TAP_SLOP).then_some(press)
}

/// A left click, or a short tap, on the date `field`, if the pointer
/// `is_over` it; remembers the `pressed` finger.
fn is_click(
    event: &Event,
    pressed: &Mutex<Option<Press>>,
    field: &'static str,
    is_over: bool,
) -> bool {
    match event {
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => is_over,
        Event::Touch(touch::Event::FingerPressed { id, position, .. }) => {
            if is_over {
                *lock(pressed) = Some(Press::new(Some(field), *id, *position));
            }
            false
        }
        _ => {
            tap(event, pressed, Some(field)).is_some_and(|p| p.at.elapsed() < LONG_PRESS) && is_over
        }
    }
}

impl<M> Meta for Wrapper<'_, M> {}

impl<M: Clone> Widget<M, Theme, Renderer> for Wrapper<'_, M> {
    fn size(&self) -> Size<Length> {
        self.content.size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        self.content.layout(tree, renderer, limits);
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        if matches!(self.role, Role::Layer { covered: true }) {
            return;
        }
        self.content
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn tag(&self) -> tree::Tag {
        self.content.tag()
    }

    fn state(&self) -> tree::State {
        self.content.state()
    }

    fn diff(&mut self, tree: &mut Tree) {
        self.content.diff(tree);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let bounds = layout.bounds();
        let fits = bounds.height <= viewport.height;
        if matches!(self.role, Role::Area(_)) && style::is_touch() && fits {
            let mut whole = WholeArea { operation, bounds };
            self.content
                .operate(tree, layout, viewport, renderer, &mut whole);
        } else {
            self.content
                .operate(tree, layout, viewport, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let press = is_press(event) && cursor.position().is_some();
        match &self.role {
            Role::Area(inside) => {
                if press && cursor.is_over(layout.bounds()) {
                    inside.store(true, Ordering::Relaxed);
                }
            }
            Role::Root { inside, .. } if press => inside.store(false, Ordering::Relaxed),
            Role::Root { escape, .. } => {
                if let Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    // Held, it may have closed a calendar.
                    repeat: false,
                    ..
                }) = event
                {
                    shell.publish(escape.clone());
                }
            }
            // Held, it may have picked a day or closed the calendar.
            Role::Date { .. } if is_held_key(event) => {
                shell.capture_event();
                return;
            }
            Role::Date {
                id,
                pressed,
                click,
                down,
            } => {
                if is_click(event, pressed, id, cursor.is_over(layout.bounds())) {
                    if let Some(click) = click {
                        shell.publish(click.clone());
                    }
                } else if let Some(down) = down
                    && let Event::Keyboard(keyboard::Event::KeyPressed {
                        key: keyboard::Key::Named(keyboard::key::Named::ArrowDown),
                        modifiers,
                        ..
                    }) = event
                    && modifiers.is_empty()
                {
                    let mut focused = operation::focusable::is_focused(Id::new(id));
                    self.content.operate(
                        tree,
                        layout,
                        viewport,
                        renderer,
                        &mut operation::black_box(&mut focused),
                    );
                    if let operation::Outcome::Some(true) = focused.finish() {
                        shell.publish(down.clone());
                        shell.capture_event();
                    }
                }
            }
            Role::Keys(keys) => {
                if let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event
                    && let Some(msg) = keys(key, *modifiers)
                {
                    shell.publish(msg);
                    shell.capture_event();
                    return;
                }
            }
            Role::Within { sight, .. } => {
                if let Some((wanted, msg)) = sight
                    && matches!(event, Event::Window(window::Event::RedrawRequested(_)))
                    && in_sight(layout.bounds(), viewport) == *wanted
                {
                    shell.publish(msg.clone());
                }
            }
            Role::Layer { .. } => {}
        }
        // Before the content's messages for the same tap.
        if let Role::Root { outside, away, .. } = &self.role
            && tap(event, outside, None).is_some()
        {
            shell.publish(away.clone());
        }
        self.content
            .update(tree, event, layout, cursor, renderer, shell, viewport);
        if let Role::Root {
            inside,
            outside,
            away,
            ..
        } = &self.role
            && press
        {
            let away = (!inside.load(Ordering::Relaxed)).then_some(away);
            if let Event::Touch(touch::Event::FingerPressed { id, position, .. }) = event {
                *lock(outside) = away.map(|_| Press::new(None, *id, *position));
            } else if let Some(away) = away {
                shell.publish(away.clone());
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, M, Theme, Renderer>> {
        // The root's part comes before that of the content in it.
        let within = match &self.role {
            Role::Root { bounds, .. } => {
                *lock(bounds) = Some(layout.bounds() + translation);
                None
            }
            // Not beside a field that is scrolled out of sight.
            Role::Within { .. } if !layout.bounds().intersects(viewport) => return vec![],
            Role::Within { bounds, .. } => lock(bounds).map(|b| b - translation),
            _ => None,
        };
        let viewport = within.as_ref().unwrap_or(viewport);
        self.content
            .overlay(tree, layout, renderer, viewport, translation, window)
    }
}

#[cfg(test)]
mod tests {
    use iced::keyboard::Key;
    use iced::keyboard::key::Named;
    use iced::widget::column;
    use iced::widget::{container, text};
    use iced_test::core::widget::operation::focusable;
    use iced_test::runtime::user_interface::{Cache, UserInterface};
    use jiff::SignedDuration;
    use tt_core::model::{Activity, BreakType, Project};

    use super::*;

    const H24: TimeFormat = TimeFormat { h24: true };

    fn now() -> Timestamp {
        Timestamp::now()
    }

    fn project(id: &str, name: &str) -> Project {
        Project {
            id: id.into(),
            name: name.into(),
            client_id: None,
            archived: false,
            color: None,
        }
    }

    fn activity(name: &str, project: Option<&str>) -> Activity {
        Activity {
            id: name.into(),
            name: name.into(),
            project_id: project.map(Into::into),
            archived: false,
        }
    }

    fn core() -> AppState {
        AppState {
            catalog: Arc::new(Catalog {
                projects: vec![project("p1", "Website"), project("p2", "Intranet")],
                activities: vec![activity("Review", Some("p2")), activity("Meeting", None)],
                ..Catalog::default()
            }),
            ..AppState::default()
        }
    }

    /// A finished entry an hour long, yesterday at 10:00:20 (clear of
    /// midnight and of now).
    fn entry() -> TimeEntry {
        let tz = jiff::tz::TimeZone::system();
        let ten = jiff::civil::Time::strptime("%H:%M:%S", "10:00:20").unwrap();
        let start = now()
            .to_zoned_datetime(tz.clone())
            .date()
            .yesterday()
            .unwrap()
            .to_datetime(ten)
            .to_zoned_datetime(tz)
            .unwrap()
            .timestamp();
        let mut e = TimeEntry::started(start);
        e.end = Some(start + SignedDuration::from_hours(1));
        e.project = Some("Intranet".into());
        e.description = "old".into();
        e
    }

    /// Opens like the app: the times ask for a preview.
    fn open(
        serial: u64,
        entry: &TimeEntry,
        target: Target,
        core: &AppState,
    ) -> (InlineEdit, Option<Command>) {
        let mut edit = InlineEdit::open(serial, entry.clone(), target, core);
        let preview = edit.ask_preview();
        (edit, preview)
    }

    fn saved_of(outcome: Outcome) -> (TimeEntry, Option<SyncMode>, Vec<LinkedChange>) {
        match outcome {
            Outcome::Save(Command::Change(Change::Edit {
                entry,
                mode,
                linked,
            })) => (entry, mode, linked),
            other => panic!("not saved: {other:?}"),
        }
    }

    impl InlineEdit {
        /// Core's answer for the current times.
        fn answer(&mut self, linked: Vec<LinkedChange>, overlap: Option<Overlap>) -> Outcome {
            let Field::Times(t) = &self.field else {
                panic!("no times")
            };
            let e = t.edited(&self.original).unwrap();
            let mode = t.new_mode();
            self.preview(
                EditPreview {
                    id: e.id,
                    start: e.start,
                    end: e.end,
                    mode,
                    linked,
                    overlap,
                },
                &core(),
                now(),
            )
        }
    }

    #[test]
    fn choices_read_client_first_and_apply_keeps_allowed_activities() {
        let mut catalog = core().catalog.as_ref().clone();
        catalog.clients.push(tt_core::model::Client {
            id: "c1".into(),
            name: "Acme".into(),
            archived: false,
            color: None,
        });
        catalog.projects[0].client_id = Some("c1".into());
        let all = choices(&catalog, true, &[]);
        let labels: Vec<String> = all.iter().map(ToString::to_string).collect();
        assert_eq!(
            labels,
            [
                "Acme / Website",
                "Acme / Website · Meeting",
                "Intranet",
                "Intranet · Meeting",
                "Intranet · Review"
            ]
        );
        let mut e = entry();
        e.activity = Some("Review".into());
        let moved = apply(&e, &all[0], &catalog);
        assert_eq!(
            (
                moved.client.as_deref(),
                moved.project.as_deref(),
                moved.activity
            ),
            (Some("Acme"), Some("Website"), None),
            "Intranet's activity cleared"
        );
        e.activity = Some("meeting".into());
        assert_eq!(
            apply(&e, &all[0], &catalog).activity.as_deref(),
            Some("meeting"),
            "a global activity stays"
        );
        assert_eq!(
            apply(&e, &all[4], &catalog).activity.as_deref(),
            Some("Review"),
            "the picked activity"
        );
    }

    #[test]
    fn names_pick_saves_at_once_and_unchanged_closes() {
        let e = entry();
        let core = core();
        let (mut edit, preview) = open(1, &e, Target::Names, &core);
        assert_eq!(preview, None, "names need no preview");
        assert_eq!(edit.focus_id, NAMES_ID);
        let same = Choice::Project {
            client: None,
            project: "Intranet".into(),
            activity: None,
        };
        assert_eq!(edit.update(Msg::Pick(same), &core, now()), Outcome::Close);
        let website = Choice::Project {
            client: None,
            project: "Website".into(),
            activity: None,
        };
        let (entry, mode, linked) = saved_of(edit.update(Msg::Pick(website), &core, now()));
        assert_eq!(
            (entry.project.as_deref(), mode, linked),
            (Some("Website"), None, vec![])
        );
    }

    #[test]
    fn a_refused_pick_shows_why_in_place() {
        let e = entry();
        let mut core = core();
        core.capabilities.required_fields = vec![tt_core::provider::RequiredField::Activity];
        core.capabilities.activities = true;
        let (mut edit, _) = open(1, &e, Target::Names, &core);
        let website = Choice::Project {
            client: None,
            project: "Website".into(),
            activity: None,
        };
        assert_eq!(edit.update(Msg::Pick(website), &core, now()), Outcome::Stay);
        let problem = edit.problem.clone().expect("a reason");
        let ui = notice(e.id, Some(&edit), &core, now(), H24, |m| m).unwrap();
        assert!(iced_test::simulator(ui).find(problem.as_str()).is_ok());
    }

    #[test]
    fn break_label_offers_break_types() {
        let lunch = tt_core::breaks::entry("Lunch", entry().start, entry().start);
        let mut core = core();
        core.capabilities.breaks = true;
        Arc::make_mut(&mut core.catalog).break_types = vec![BreakType {
            id: "b1".into(),
            name: "Coffee".into(),
            planned_minutes: Some(15),
            paid: true,
        }];
        assert_eq!(
            break_choices(&core, "Lunch"),
            [
                Choice::Break("Lunch".into()),
                Choice::Break("Coffee".into())
            ]
        );
        let (mut edit, _) = open(1, &lunch, Target::Names, &core);
        let (saved, ..) =
            saved_of(edit.update(Msg::Pick(Choice::Break("Coffee".into())), &core, now()));
        assert_eq!(tt_core::breaks::name(&saved), "Coffee");
        // A break without type: its generic name is the current value.
        let untyped = TimeEntry {
            kind: EntryKind::Break { break_type: None },
            ..lunch
        };
        let (mut edit, _) = open(1, &untyped, Target::Names, &core);
        let generic = Choice::Break(tt_core::breaks::name(&untyped).to_owned());
        assert_eq!(
            edit.update(Msg::Pick(generic), &core, now()),
            Outcome::Close
        );
    }

    #[test]
    fn description_enter_trims_and_saves() {
        let e = entry();
        let core = core();
        let (mut edit, _) = open(1, &e, Target::Description, &core);
        edit.update(Msg::Description(" new ".into()), &core, now());
        let (saved, ..) = saved_of(edit.update(Msg::Accept, &core, now()));
        assert_eq!(saved.description, "new");
        assert_eq!(saved.start, e.start, "exact times kept");
    }

    #[test]
    fn enter_on_times_waits_for_a_clear_preview() {
        let e = entry();
        let core = core();
        let (mut edit, preview) = open(1, &e, Target::Start, &core);
        assert!(matches!(preview, Some(Command::PreviewEdit { .. })));
        assert_eq!(
            edit.update(Msg::Accept, &core, now()),
            Outcome::Close,
            "unchanged"
        );
        let earlier = TimeInput::local(e.start - SignedDuration::from_mins(30));
        let asked = edit.update(
            Msg::Start(time_input::Msg::Time(earlier.time.clone())),
            &core,
            now(),
        );
        assert!(matches!(asked, Outcome::Send(Command::PreviewEdit { .. })));
        assert_eq!(
            edit.update(
                Msg::Start(time_input::Msg::Time(earlier.time.clone())),
                &core,
                now()
            ),
            Outcome::Stay,
            "same values: not asked again"
        );
        // Enter before core answered: saved once the answer is clear.
        assert_eq!(edit.update(Msg::Accept, &core, now()), Outcome::Stay);
        let (saved, ..) = saved_of(edit.answer(vec![], None));
        assert_eq!(saved.start, earlier.parse("start").unwrap());
        assert_eq!(saved.end, e.end, "untouched end keeps its seconds");
    }

    #[test]
    fn linked_changes_are_shown_not_saved_unseen() {
        let e = entry();
        let core = core();
        let (mut edit, _) = open(1, &e, Target::Start, &core);
        let earlier = TimeInput::local(e.start - SignedDuration::from_mins(15));
        edit.update(
            Msg::Start(time_input::Msg::Time(earlier.time.clone())),
            &core,
            now(),
        );
        edit.update(Msg::Accept, &core, now());
        let new_start = earlier.parse("start").unwrap();
        let change = LinkedChange {
            id: EntryId::new(),
            label: "Project A".into(),
            start: (
                e.start - SignedDuration::from_hours(1),
                e.start - SignedDuration::from_hours(1),
            ),
            end: (Some(e.start), Some(new_start)),
        };
        assert_eq!(
            edit.answer(vec![change.clone()], None),
            Outcome::Stay,
            "linked changes are shown first"
        );
        let line = format!(
            "Project A will end at {} instead of {}.",
            H24.clock(new_start),
            H24.clock(e.start)
        );
        assert_eq!(linked_text(&change, H24), std::slice::from_ref(&line));
        {
            let ui = notice(e.id, Some(&edit), &core, now(), H24, |m| m).unwrap();
            assert!(iced_test::simulator(ui).find(line.as_str()).is_ok());
        }
        let (_, _, linked) = saved_of(edit.update(Msg::Accept, &core, now()));
        assert_eq!(linked, [change], "the shown changes go with the save");
    }

    fn overlap(allowed: bool, e: &TimeEntry) -> Overlap {
        Overlap {
            label: "Next one".into(),
            other_start: e.end.unwrap() - SignedDuration::from_mins(15),
            other_end: e.end.map(|t| t + SignedDuration::from_mins(30)),
            adjusted: (e.start, e.end.map(|t| t - SignedDuration::from_mins(15))),
            allowed,
        }
    }

    #[test]
    fn overlap_offers_adjust_and_save_anyway_only_when_allowed() {
        let e = entry();
        let core = AppState {
            provider_name: "Jibble".into(),
            ..core()
        };
        let (mut edit, _) = open(1, &e, Target::End, &core);
        let later = TimeInput::local(e.end.unwrap() + SignedDuration::from_mins(5));
        edit.update(
            Msg::End(time_input::Msg::Time(later.time.clone())),
            &core,
            now(),
        );
        edit.answer(vec![], Some(overlap(false, &e)));
        {
            let mut ui =
                iced_test::simulator(notice(e.id, Some(&edit), &core, now(), H24, |m| m).unwrap());
            assert!(ui.find("Save anyway").is_err());
            assert!(ui.find(edit::overlap_refused("Jibble").as_str()).is_ok());
            assert!(ui.find("Save").is_err(), "no Save over an overlap");
        }
        assert_eq!(edit.update(Msg::Accept, &core, now()), Outcome::Stay);
        assert_eq!(edit.update(Msg::SaveAnyway, &core, now()), Outcome::Stay);
        edit.answer(vec![], Some(overlap(true, &e)));
        {
            let mut ui =
                iced_test::simulator(notice(e.id, Some(&edit), &core, now(), H24, |m| m).unwrap());
            let [adjust, save, cancel] =
                ["Adjust", "Save anyway", "Cancel"].map(|l| ui.find(l).unwrap().bounds());
            let same_line = |a: f32, b: f32| (a - b).abs() < 1.0;
            assert!(same_line(adjust.y, save.y) && same_line(save.y, cancel.y));
            assert!(adjust.x < save.x && save.x < cancel.x);
        }
        let (saved, ..) = saved_of(edit.update(Msg::SaveAnyway, &core, now()));
        assert_eq!(saved.end, Some(later.parse("end").unwrap()));
        // Adjust moves the end to the other entry's start.
        let (mut edit, _) = open(2, &e, Target::End, &core);
        edit.update(
            Msg::End(time_input::Msg::Time(
                TimeInput::local(e.end.unwrap() + SignedDuration::from_mins(5)).time,
            )),
            &core,
            now(),
        );
        edit.answer(vec![], Some(overlap(true, &e)));
        assert!(matches!(
            edit.update(Msg::Adjust, &core, now()),
            Outcome::Send(_)
        ));
        edit.answer(vec![], None);
        let (saved, ..) = saved_of(edit.update(Msg::Accept, &core, now()));
        assert_eq!(saved.end, e.end.map(|t| t - SignedDuration::from_mins(15)));
    }

    #[test]
    fn sync_mode_only_with_several_modes_and_saved_with_the_times() {
        let account = tt_core::model::AccountId::new();
        let mut e = entry();
        e.targets.push(tt_core::model::SyncTarget::new(
            account,
            SyncMode::ClockInOut,
        ));
        let mut core = core();
        core.current = Some(account);
        let (mut edit, _) = open(1, &e, Target::Start, &core);
        {
            let ui = times_editor(
                e.id,
                Some(&edit),
                &core.capabilities.sync_modes,
                now(),
                |m| m,
            )
            .unwrap();
            assert!(iced_test::simulator(ui).find("Sync as").is_err());
        }
        core.capabilities.sync_modes = vec![SyncMode::ClockInOut, SyncMode::HourEntry];
        {
            let ui = times_editor(
                e.id,
                Some(&edit),
                &core.capabilities.sync_modes,
                now(),
                |m| m,
            )
            .unwrap();
            assert!(iced_test::simulator(ui).find("Sync as").is_ok());
        }
        assert!(matches!(
            edit.update(Msg::Mode(SyncMode::HourEntry), &core, now()),
            Outcome::Send(Command::PreviewEdit {
                mode: Some(SyncMode::HourEntry),
                ..
            })
        ));
        edit.answer(vec![], None);
        let (_, mode, _) = saved_of(edit.update(Msg::Accept, &core, now()));
        assert_eq!(mode, Some(SyncMode::HourEntry));
    }

    #[test]
    fn running_entry_has_no_end() {
        let mut e = entry();
        e.end = None;
        let core = core();
        let (edit, _) = open(1, &e, Target::Start, &core);
        let mut ui =
            iced_test::simulator(times_editor(e.id, Some(&edit), &[], now(), |m| m).unwrap());
        assert!(ui.find(Id::new(START_TIME_ID)).is_ok());
        assert!(ui.find(Id::new(END_TIME_ID)).is_err());
    }

    #[derive(Debug, Clone, PartialEq)]
    enum Probe {
        Inline(Msg),
        Outside,
    }

    /// A window with the edited value (an area) and a button outside it.
    fn window(edit: &InlineEdit) -> Element<'_, Probe> {
        let inside = area(
            column![
                text("inside"),
                names(
                    "Intranet",
                    None,
                    16.0,
                    Some(edit.id),
                    Some(edit),
                    Padding::ZERO,
                    Probe::Inline
                ),
            ],
            Some(&edit.dismissal),
        );
        root(
            column![
                inside,
                iced::widget::button(text("outside")).on_press(Probe::Outside),
                container(text("blank")).padding(20)
            ],
            Some(&edit.dismissal),
            |s| Probe::Inline(Msg::Cancel(s)),
        )
    }

    #[test]
    fn escape_and_clicks_outside_cancel_clicks_inside_do_not() {
        let e = entry();
        let core = core();
        let (edit, _) = open(7, &e, Target::Names, &core);
        let cancel = Probe::Inline(Msg::Cancel(7));
        let mut ui = iced_test::simulator(window(&edit));
        ui.click("inside").unwrap();
        assert_eq!(ui.into_messages().count(), 0, "inside: stays open");
        let mut ui = iced_test::simulator(window(&edit));
        ui.click("blank").unwrap();
        assert_eq!(
            ui.into_messages().collect::<Vec<_>>(),
            std::slice::from_ref(&cancel)
        );
        let mut ui = iced_test::simulator(window(&edit));
        ui.click("outside").unwrap();
        let msgs: Vec<_> = ui.into_messages().collect();
        assert!(
            msgs.contains(&Probe::Outside) && msgs.contains(&cancel),
            "the other button acts, and the editor closes: {msgs:?}"
        );
        let mut ui = iced_test::simulator(window(&edit));
        ui.tap_key(Key::Named(Named::Escape));
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [cancel]);
    }

    #[test]
    fn focus_reaches_the_drop_down_and_enter_picks_over_the_menu() {
        let e = entry();
        let core = core();
        let (edit, _) = open(3, &e, Target::Names, &core);
        let mut renderer = crate::ui::testing::headless_renderer();
        let mut ui = UserInterface::build(
            window(&edit),
            Size::new(400.0, 300.0),
            Cache::default(),
            &mut renderer,
        );
        ui.operate(&renderer, &mut focusable::focus(Id::new(NAMES_ID)));
        // Focused: typing filters and Enter picks without a click first.
        let events: Vec<Event> = iced_test::simulator::typewrite("web")
            .chain(iced_test::simulator::tap_key(
                Key::Named(Named::Enter),
                None,
            ))
            .collect();
        let messages = crate::ui::testing::send_events(
            &mut ui,
            &mut renderer,
            &events,
            mouse::Cursor::Unavailable,
        );
        assert!(
            messages.contains(&Probe::Inline(Msg::Pick(Choice::Project {
                client: None,
                project: "Website".into(),
                activity: None,
            }))),
            "{messages:?}"
        );
    }
}
