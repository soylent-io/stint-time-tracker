//! Edit dialog: times, client/project/activity, description and sync mode,
//! validated with the core rules. Shows the provider's linked changes to
//! other entries and warns about overlaps before saving.

use iced::widget::{Column, button, column, pick_list, row, text_input};
use iced::{Alignment, Element, Length};
use jiff::Timestamp;
use tt_core::edit::{self, EditPreview, LinkedChange, Overlap};
use tt_core::model::{EntryKind, SyncMode, TimeEntry};
use tt_core::timer;
use tt_core::worker::{AppState, Change, Command};

use super::TimeFormat;
use super::names::{self, Names};
use super::style::{self, STYLE, body, small, title};
use super::time_input::{self, TimeInput};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Names(names::Msg),
    Description(String),
    Start(time_input::Msg),
    End(time_input::Msg),
    Mode(SyncMode),
    /// A break's type.
    BreakType(String),
    /// Move the times to the overlapping entry's boundary.
    Adjust,
    /// Save although the entry overlaps another one.
    SaveAnyway,
    Save,
    Cancel,
}

/// A time field that keeps the exact instant (with seconds) while its text
/// is unchanged, so an untouched field saves the original time.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TimeField {
    input: TimeInput,
    shown: TimeInput,
    exact: Timestamp,
}

impl TimeField {
    fn at(t: Timestamp) -> Self {
        let input = TimeInput::local(t);
        Self {
            shown: input.clone(),
            input,
            exact: t,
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

pub struct EditDialog {
    original: TimeEntry,
    names: Names,
    /// A break's type name; `None` for work entries.
    break_type: Option<String>,
    description: String,
    start: TimeField,
    /// `None` for the running entry.
    end: Option<TimeField>,
    /// The entry's sync mode at the current provider, when opened and now.
    initial_mode: Option<SyncMode>,
    mode: Option<SyncMode>,
    preview: Option<EditPreview>,
    /// The last preview asked for (not asked again while unchanged).
    requested: Option<PreviewKey>,
}

/// What the app does after a message.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Stay,
    Send(Command),
    /// Close, optionally sending a command.
    Close(Option<Command>),
}

impl EditDialog {
    /// Opens the dialog for `entry` and asks core for a preview.
    pub fn open(entry: &TimeEntry, core: &AppState) -> (Self, Command) {
        let mode = core
            .current
            .and_then(|a| entry.target(a))
            .map(|t| t.sync_mode);
        let mut dialog = Self {
            names: Names::with(
                entry.client.clone(),
                entry.project.clone(),
                entry.activity.clone(),
                core,
            ),
            break_type: entry
                .is_break()
                .then(|| tt_core::breaks::name(entry).to_owned()),
            description: entry.description.clone(),
            start: TimeField::at(entry.start),
            end: entry.end.map(TimeField::at),
            initial_mode: mode,
            mode,
            original: entry.clone(),
            preview: None,
            requested: None,
        };
        let command = dialog.ask_preview().expect("unchanged entry parses");
        (dialog, command)
    }

    /// The entry with the dialog's values, or why the times do not parse.
    fn edited(&self) -> Result<TimeEntry, String> {
        let start = self.start.parse("start")?;
        let end = self.end.as_ref().map(|f| f.parse("end")).transpose()?;
        if let Some(name) = &self.break_type {
            return Ok(TimeEntry {
                start,
                end,
                kind: EntryKind::Break {
                    break_type: Some(name.clone()),
                },
                ..self.original.clone()
            });
        }
        Ok(TimeEntry {
            start,
            end,
            client: self.names.client.clone(),
            project: self.names.project.clone(),
            activity: self.names.activity.clone(),
            description: self.description.trim().to_owned(),
            ..self.original.clone()
        })
    }

    /// The mode to send: only a change.
    fn new_mode(&self) -> Option<SyncMode> {
        self.mode.filter(|_| self.mode != self.initial_mode)
    }

    fn key(&self, edited: &TimeEntry) -> PreviewKey {
        (edited.start, edited.end, self.new_mode())
    }

    /// A preview request for the current values, unless already asked.
    fn ask_preview(&mut self) -> Option<Command> {
        let entry = self.edited().ok()?;
        let key = self.key(&entry);
        if self.requested == Some(key) {
            return None;
        }
        self.requested = Some(key);
        Some(Command::PreviewEdit { entry, mode: key.2 })
    }

    /// Accepts core's preview for this entry.
    pub fn preview(&mut self, preview: EditPreview) {
        if preview.id == self.original.id {
            self.preview = Some(preview);
        }
    }

    /// The preview, if it was computed for these values.
    fn fresh_preview(&self, edited: &TimeEntry) -> Option<&EditPreview> {
        let key = self.key(edited);
        self.preview
            .as_ref()
            .filter(|p| (p.start, p.end, p.mode) == key)
    }

    /// The edited entry, or why Save is not possible.
    fn check(&self, core: &AppState, now: Timestamp) -> Result<TimeEntry, String> {
        let edited = self.edited()?;
        timer::check_edit(
            &self.original,
            &edited,
            now,
            &core.capabilities,
            &core.provider_name,
        )
        .map_err(|e| e.to_string())?;
        Ok(edited)
    }

    /// Saves when the values are valid and a fresh preview shows no
    /// overlap, or one the user accepts.
    fn save(&self, core: &AppState, now: Timestamp, anyway: bool) -> Outcome {
        let Ok(entry) = self.check(core, now) else {
            return Outcome::Stay;
        };
        let Some(preview) = self.fresh_preview(&entry) else {
            return Outcome::Stay;
        };
        match &preview.overlap {
            Some(o) if !(anyway && o.allowed) => return Outcome::Stay,
            None if anyway => return Outcome::Stay,
            _ => {}
        }
        Outcome::Close(Some(Command::Change(Change::Edit {
            mode: self.new_mode(),
            linked: preview.linked.clone(),
            entry,
        })))
    }

    pub fn update(&mut self, msg: Msg, core: &AppState, now: Timestamp) -> Outcome {
        match msg {
            Msg::Names(m) => self.names.update(m, core),
            Msg::Description(d) => self.description = d,
            Msg::Start(m) => self.start.input.apply(m),
            Msg::End(m) => {
                if let Some(end) = &mut self.end {
                    end.input.apply(m);
                }
            }
            Msg::Mode(m) => self.mode = Some(m),
            Msg::BreakType(name) => self.break_type = Some(name),
            Msg::Adjust => {
                let adjusted = self.edited().ok().and_then(|e| {
                    self.fresh_preview(&e)
                        .and_then(|p| p.overlap.as_ref())
                        .map(|o| o.adjusted)
                });
                if let Some((start, end)) = adjusted {
                    self.start = TimeField::at(start);
                    if let (Some(field), Some(end)) = (&mut self.end, end) {
                        *field = TimeField::at(end);
                    }
                }
            }
            Msg::SaveAnyway => return self.save(core, now, true),
            Msg::Save => return self.save(core, now, false),
            Msg::Cancel => return Outcome::Close(None),
        }
        self.ask_preview().map_or(Outcome::Stay, Outcome::Send)
    }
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

fn overlap_warning<'a, M: Clone + 'a>(
    o: &Overlap,
    provider: &str,
    time: TimeFormat,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Column<'a, M> {
    let mut col = column![body(format!(
        "This overlaps {} ({} – {}).",
        o.label,
        time.clock(o.other_start),
        time.clock_or_now(o.other_end)
    ))]
    .spacing(STYLE.spacing);
    if !o.allowed {
        col = col.push(small(edit::overlap_refused(provider)));
    }
    let mut buttons =
        row![button(body("Adjust")).on_press(wrap(Msg::Adjust))].spacing(STYLE.spacing);
    if o.allowed {
        buttons = buttons.push(button(body("Save anyway")).on_press(wrap(Msg::SaveAnyway)));
    }
    col.push(buttons)
}

pub fn view<'a, M: Clone + 'a>(
    dialog: &'a EditDialog,
    core: &'a AppState,
    now: Timestamp,
    time: TimeFormat,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let heading = if dialog.break_type.is_some() {
        "Edit break"
    } else {
        "Edit entry"
    };
    let mut col: Column<'a, M> = column![
        title(heading),
        time_input::view(&dialog.start.input, "Start", move |m| wrap(Msg::Start(m))),
    ]
    .spacing(STYLE.spacing);
    if let Some(end) = &dialog.end {
        col = col.push(time_input::view(&end.input, "End", move |m| {
            wrap(Msg::End(m))
        }));
    }
    if let Some(current) = &dialog.break_type {
        // The provider's types, plus the break's own when it is not listed.
        let mut types: Vec<String> = tt_core::breaks::available(&core.capabilities, &core.catalog)
            .into_iter()
            .map(|t| t.name)
            .collect();
        if !types.contains(current) {
            types.insert(0, current.clone());
        }
        col = col.push(
            row![
                small("Break type"),
                pick_list(types, Some(current.clone()), move |t| {
                    wrap(Msg::BreakType(t))
                })
                .text_size(STYLE.text_size),
            ]
            .spacing(STYLE.spacing)
            .align_y(Alignment::Center),
        );
    } else {
        col = col
            .push(
                dialog
                    .names
                    .view(core.capabilities.activities, move |m| wrap(Msg::Names(m))),
            )
            .push(
                text_input("Description", &dialog.description)
                    .size(STYLE.text_size)
                    .on_input(move |d| wrap(Msg::Description(d))),
            );
    }
    if core.capabilities.sync_modes.len() > 1 {
        col = col.push(
            row![
                small("Sync as"),
                pick_list(
                    core.capabilities.sync_modes.clone(),
                    dialog.mode,
                    move |m| { wrap(Msg::Mode(m)) }
                )
                .text_size(STYLE.text_size),
            ]
            .spacing(STYLE.spacing)
            .align_y(Alignment::Center),
        );
    }
    let mut save = button(body("Save"));
    match dialog.check(core, now) {
        Err(problem) => col = col.push(small(problem)),
        Ok(edited) => match dialog.fresh_preview(&edited) {
            None => col = col.push(small("Checking…")),
            Some(preview) => {
                for line in preview.linked.iter().flat_map(|c| linked_text(c, time)) {
                    col = col.push(small(line));
                }
                match &preview.overlap {
                    Some(o) => col = col.push(overlap_warning(o, &core.provider_name, time, wrap)),
                    None => save = save.on_press(wrap(Msg::Save)),
                }
            }
        },
    }
    let buttons =
        row![save, button(body("Cancel")).on_press(wrap(Msg::Cancel))].spacing(STYLE.spacing);
    style::dialog(col.push(buttons))
        .width(Length::Fixed(480.0))
        .into()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use jiff::SignedDuration;
    use tt_core::model::{AccountId, Catalog, Project, SyncTarget};
    use tt_core::provider::Capabilities;

    use super::*;
    use crate::ui::names::Pick;

    const H24: TimeFormat = TimeFormat { h24: true };

    fn now() -> Timestamp {
        Timestamp::now()
    }

    impl EditDialog {
        /// Core's answer for the current values.
        fn answer(&mut self, linked: Vec<LinkedChange>, overlap: Option<Overlap>) {
            let e = self.edited().unwrap();
            self.preview(EditPreview {
                id: e.id,
                start: e.start,
                end: e.end,
                mode: self.new_mode(),
                linked,
                overlap,
            });
        }

        fn problem(&self, core: &AppState) -> Option<String> {
            self.check(core, now()).err()
        }
    }

    /// A finished entry yesterday 10:00:20–11:00:20 local time: in the past and
    /// clear of midnight whatever time the tests run.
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
        e.project = Some("Web".into());
        e.description = "old".into();
        e
    }

    fn core() -> AppState {
        let project = |id: &str, name: &str| Project {
            id: id.into(),
            name: name.into(),
            client_id: None,
            archived: false,
            color: None,
        };
        AppState {
            catalog: Arc::new(Catalog {
                projects: vec![project("p-web", "Web"), project("p-ops", "Ops")],
                ..Catalog::default()
            }),
            ..AppState::default()
        }
    }

    fn edit_of(outcome: Outcome) -> (TimeEntry, Option<SyncMode>, Vec<LinkedChange>) {
        match outcome {
            Outcome::Close(Some(Command::Change(Change::Edit {
                entry,
                mode,
                linked,
            }))) => (entry, mode, linked),
            other => panic!("no edit: {other:?}"),
        }
    }

    #[test]
    fn unchanged_fields_keep_exact_times() {
        let e = entry();
        let (mut d, preview) = EditDialog::open(&e, &core());
        assert!(matches!(preview, Command::PreviewEdit { .. }));
        assert_eq!(
            d.update(Msg::Save, &core(), now()),
            Outcome::Stay,
            "waits for the preview"
        );
        d.answer(vec![], None);
        let (saved, mode, _) = edit_of(d.update(Msg::Save, &core(), now()));
        assert_eq!((saved.start, saved.end, mode), (e.start, e.end, None));
    }

    #[test]
    fn edits_every_field_in_one_update() {
        let e = entry();
        let core = core();
        let (mut d, _) = EditDialog::open(&e, &core);
        let mut ui = iced_test::simulator(view(&d, &core, now(), H24, |m| m));
        // The field shows the current description.
        ui.click("old").unwrap();
        ui.typewrite(" new");
        let msgs: Vec<Msg> = ui.into_messages().collect();
        for m in msgs {
            d.update(m, &core, now());
        }
        d.update(
            Msg::Names(names::Msg::Project(Pick(Some("Ops".into())))),
            &core,
            now(),
        );
        let new_start = e.start - SignedDuration::from_mins(30);
        let shown = TimeInput::local(new_start);
        let asked = d.update(
            Msg::Start(time_input::Msg::Time(shown.time.clone())),
            &core,
            now(),
        );
        assert!(
            matches!(asked, Outcome::Send(Command::PreviewEdit { .. })),
            "times ask for a preview"
        );
        assert_eq!(
            d.update(Msg::Description("old new".into()), &core, now()),
            Outcome::Stay,
            "same times: not asked again"
        );
        d.update(Msg::Start(time_input::Msg::Date(shown.date)), &core, now());
        let new_end = TimeInput::local(e.end.unwrap() + SignedDuration::from_mins(10));
        d.update(Msg::End(time_input::Msg::Time(new_end.time)), &core, now());
        d.answer(vec![], None);
        let (saved, _, _) = edit_of(d.update(Msg::Save, &core, now()));
        assert_eq!(saved.description, "old new");
        assert_eq!(saved.project.as_deref(), Some("Ops"));
        assert_eq!(
            saved.start,
            TimeInput::local(new_start).parse("start").unwrap()
        );
        assert_eq!(saved.id, e.id);
    }

    #[test]
    fn stale_previews_are_ignored() {
        let e = entry();
        let core = core();
        let (mut d, _) = EditDialog::open(&e, &core);
        d.answer(vec![], None);
        // A later change makes the preview stale until core answers again.
        let later = TimeInput::local(e.start - SignedDuration::from_mins(5));
        d.update(Msg::Start(time_input::Msg::Time(later.time)), &core, now());
        assert_eq!(d.update(Msg::Save, &core, now()), Outcome::Stay);
        assert!(
            iced_test::simulator(view(&d, &core, now(), H24, |m| m))
                .find("Checking…")
                .is_ok()
        );
        d.answer(vec![], None);
        assert!(matches!(
            d.update(Msg::Save, &core, now()),
            Outcome::Close(Some(_))
        ));
    }

    #[test]
    fn invalid_times_disable_save_with_the_reason() {
        let e = entry();
        let core = core();
        let (mut d, _) = EditDialog::open(&e, &core);
        let before_start = TimeInput::local(e.start - SignedDuration::from_hours(1));
        d.update(
            Msg::End(time_input::Msg::Time(before_start.time)),
            &core,
            now(),
        );
        assert_eq!(
            d.problem(&core).as_deref(),
            Some("The end must be after the start.")
        );
        assert_eq!(d.update(Msg::Save, &core, now()), Outcome::Stay);
        {
            let mut ui = iced_test::simulator(view(&d, &core, now(), H24, |m| m));
            assert!(ui.find("The end must be after the start.").is_ok());
        }
        let future = TimeInput::local(now() + SignedDuration::from_hours(2));
        d.update(Msg::End(time_input::Msg::Date(future.date)), &core, now());
        d.update(Msg::End(time_input::Msg::Time(future.time)), &core, now());
        assert_eq!(
            d.problem(&core).as_deref(),
            Some("The time cannot be in the future.")
        );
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
    fn overlap_offers_adjust_and_save_anyway() {
        let e = entry();
        let core = core();
        let (mut d, _) = EditDialog::open(&e, &core);
        d.answer(vec![], Some(overlap(true, &e)));
        {
            let mut ui = iced_test::simulator(view(&d, &core, now(), H24, |m| m));
            assert!(ui.find("Adjust").is_ok());
            assert!(ui.find("Save anyway").is_ok());
        }
        assert_eq!(
            d.update(Msg::Save, &core, now()),
            Outcome::Stay,
            "plain Save is off"
        );
        let (saved, _, _) = edit_of(d.update(Msg::SaveAnyway, &core, now()));
        assert_eq!(saved.end, e.end);
        // Adjust moves the end to the other entry's start.
        let (mut d, _) = EditDialog::open(&e, &core);
        d.answer(vec![], Some(overlap(true, &e)));
        assert!(matches!(
            d.update(Msg::Adjust, &core, now()),
            Outcome::Send(_)
        ));
        d.answer(vec![], None);
        let (saved, _, _) = edit_of(d.update(Msg::Save, &core, now()));
        assert_eq!(saved.end, e.end.map(|t| t - SignedDuration::from_mins(15)));
    }

    #[test]
    fn no_save_anyway_when_the_mode_cannot_overlap() {
        let e = entry();
        let core = AppState {
            provider_name: "Jibble".into(),
            ..core()
        };
        let (mut d, _) = EditDialog::open(&e, &core);
        d.answer(vec![], Some(overlap(false, &e)));
        {
            let mut ui = iced_test::simulator(view(&d, &core, now(), H24, |m| m));
            assert!(ui.find("Save anyway").is_err());
            assert!(ui.find(edit::overlap_refused("Jibble").as_str()).is_ok());
        }
        assert_eq!(d.update(Msg::SaveAnyway, &core, now()), Outcome::Stay);
    }

    #[test]
    fn linked_changes_are_listed_and_sent() {
        let e = entry();
        let core = core();
        let (mut d, _) = EditDialog::open(&e, &core);
        let ten_thirty: Timestamp = "2026-11-02T10:30:00Z".parse().unwrap();
        let quarter_past = ten_thirty - SignedDuration::from_mins(15);
        let change = LinkedChange {
            id: tt_core::model::EntryId::new(),
            label: "Project A".into(),
            start: (
                ten_thirty - SignedDuration::from_hours(1),
                ten_thirty - SignedDuration::from_hours(1),
            ),
            end: (Some(ten_thirty), Some(quarter_past)),
        };
        let line = format!(
            "Project A will end at {} instead of {}.",
            H24.clock(quarter_past),
            H24.clock(ten_thirty)
        );
        assert_eq!(linked_text(&change, H24), std::slice::from_ref(&line));
        d.answer(vec![change.clone()], None);
        {
            let mut ui = iced_test::simulator(view(&d, &core, now(), H24, |m| m));
            assert!(ui.find(line.as_str()).is_ok());
        }
        let (_, _, linked) = edit_of(d.update(Msg::Save, &core, now()));
        assert_eq!(linked, [change], "the shown changes go with the save");
    }

    #[test]
    fn shorten_a_break_shows_the_moved_work_entry_and_saves_the_type() {
        let mut lunch = entry();
        lunch.project = None;
        lunch.description.clear();
        lunch.kind = EntryKind::Break {
            break_type: Some("Lunch".into()),
        };
        let mut core = core();
        core.catalog = Arc::new(Catalog {
            break_types: vec![tt_core::model::BreakType {
                id: "b-coffee".into(),
                name: "Coffee".into(),
                planned_minutes: Some(15),
                paid: true,
            }],
            ..Catalog::default()
        });
        let (mut d, _) = EditDialog::open(&lunch, &core);
        let end = lunch.end.unwrap();
        d.update(
            Msg::End(time_input::Msg::Time(
                H24.clock(end - SignedDuration::from_mins(10)),
            )),
            &core,
            now(),
        );
        let earlier = d.edited().unwrap().end.unwrap();
        assert!(earlier < end);
        // Core reports that the following work entry moves with the break.
        let after = LinkedChange {
            id: tt_core::model::EntryId::new(),
            label: "Project A".into(),
            start: (end, earlier),
            end: (
                Some(end + SignedDuration::from_hours(4)),
                Some(end + SignedDuration::from_hours(4)),
            ),
        };
        d.answer(vec![after.clone()], None);
        let line = format!(
            "Project A will start at {} instead of {}.",
            H24.clock(earlier),
            H24.clock(end)
        );
        {
            let mut ui = iced_test::simulator(view(&d, &core, now(), H24, |m| m));
            assert!(ui.find("Edit break").is_ok());
            assert!(ui.find(line.as_str()).is_ok(), "the edit view shows it");
            assert!(ui.find("Description").is_err(), "breaks have no names");
        }
        d.update(Msg::BreakType("Coffee".into()), &core, now());
        let (saved, _, linked) = edit_of(d.update(Msg::Save, &core, now()));
        assert_eq!(saved.end, Some(earlier));
        assert_eq!(
            saved.kind,
            EntryKind::Break {
                break_type: Some("Coffee".into())
            }
        );
        assert_eq!(linked, [after]);
    }

    #[test]
    fn mode_selector_only_with_several_modes() {
        let (a, b) = (AccountId::new(), AccountId::new());
        let mut e = entry();
        e.targets.push(SyncTarget::new(a, SyncMode::ClockInOut));
        // Another account already uses the mode chosen below.
        e.targets.push(SyncTarget::new(b, SyncMode::HourEntry));
        let mut core = core();
        core.current = Some(a);
        let (d, _) = EditDialog::open(&e, &core);
        assert!(
            iced_test::simulator(view(&d, &core, now(), H24, |m| m))
                .find("Sync as")
                .is_err()
        );
        core.capabilities = Capabilities {
            sync_modes: vec![SyncMode::ClockInOut, SyncMode::HourEntry],
            ..Capabilities::default()
        };
        let (mut d, _) = EditDialog::open(&e, &core);
        assert!(
            iced_test::simulator(view(&d, &core, now(), H24, |m| m))
                .find("Sync as")
                .is_ok()
        );
        d.update(Msg::Mode(SyncMode::HourEntry), &core, now());
        d.answer(vec![], None);
        let (_, mode, _) = edit_of(d.update(Msg::Save, &core, now()));
        assert_eq!(mode, Some(SyncMode::HourEntry));
    }

    #[test]
    fn running_entry_has_no_end_field() {
        let mut e = entry();
        e.end = None;
        let core = core();
        let (mut d, _) = EditDialog::open(&e, &core);
        assert!(
            iced_test::simulator(view(&d, &core, now(), H24, |m| m))
                .find("End")
                .is_err()
        );
        let earlier = TimeInput::local(e.start - SignedDuration::from_mins(15));
        d.update(
            Msg::Start(time_input::Msg::Time(earlier.time)),
            &core,
            now(),
        );
        d.answer(vec![], None);
        let (saved, _, _) = edit_of(d.update(Msg::Save, &core, now()));
        assert_eq!(saved.end, None);
        assert_eq!(
            (e.start - saved.start).as_mins(),
            15,
            "15 minutes earlier (seconds dropped)"
        );
    }
}
