//! Start view: the new entry in the main window's top row, laid out like
//! the running entry. The start (elapsed time and "now"/"since") and the
//! project (with client and activity) are values that open in place on a
//! click (Enter accepts, Escape restores; a click elsewhere keeps a readable
//! start time and restores the project); the description is an open field
//! (Enter starts). Start and Cancel stand where Stop and "Stop at…" do.
//! Validation uses the core rules (`tt_core::timer::check_start`), so the
//! view and core agree.

use std::fmt;

use iced::widget::Widget as _;
use iced::widget::{Column, column, combo_box, row};
use iced::{Alignment, Element};
use jiff::Timestamp;
use tt_core::history::local_date;
use tt_core::model::TimeEntry;
use tt_core::timer::{self, StartRequest, TimeError};
use tt_core::worker::{AppState, Command};

use super::TimeFormat;
use super::calendar::Picker;
use super::inline_edit::{self, Choice, Dismissal};
use super::names::client_of;
use super::running_entry;
use super::style::{STYLE, action_button, actions, input, one_line, small, small_button};
use super::time_input::{self, Inline, TimeInput};

/// Widget id of the description field (focused when the view opens).
pub const DESCRIPTION_ID: &str = "start-description";

/// A value of the view that opens in place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Project,
    Time,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Open(Field),
    /// A pick in the project drop-down.
    Pick(Choice),
    /// An edit of the open start time.
    Time(time_input::Msg),
    /// Enter in the open start time.
    AcceptTime,
    /// The project drop-down closed, for the value opened as this serial.
    Cancel(u64),
    /// Escape: restores the value opened as this serial, or with none open
    /// closes the view.
    Escape(u64),
    /// A click elsewhere, for the value opened as this serial.
    Away(u64),
    /// Start now instead of at a chosen time.
    Now,
    Description(String),
    Start,
    /// Start, and start a Pomodoro with it.
    StartPomodoro,
    /// Overlap prompt: start at the previous entry's end.
    StartAtPreviousEnd,
}

/// Why Start is not possible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The custom time does not parse.
    Unreadable(String),
    Time(TimeError),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(m) => f.write_str(m),
            Self::Time(e) => e.fmt(f),
        }
    }
}

/// What the app does after a message.
#[derive(Debug, PartialEq)]
#[allow(clippy::large_enum_variant, reason = "a short-lived return value")]
pub enum Outcome {
    Stay,
    /// Start: send this and close the view.
    Send(Command),
    /// A value opened: focus this input.
    Focus(&'static str),
    /// Escape with no value open: close the view.
    Close,
}

/// The open value.
enum Editing {
    Project(combo_box::State<Choice>),
    /// With the date's calendar.
    Time(TimeInput, Picker),
}

#[derive(Default)]
pub struct StartForm {
    pub project: Choice,
    pub description: String,
    /// `None` = start now.
    pub custom: Option<TimeInput>,
    editing: Option<Editing>,
    dismissal: Dismissal,
    /// The default project was picked (on the first state).
    defaulted: bool,
}

impl StartForm {
    /// On the first state, picks the last used project (with its client).
    pub fn refresh(&mut self, core: &AppState) {
        if self.defaulted {
            return;
        }
        self.defaulted = true;
        if let Some(project) = core.recent.projects.first() {
            self.project = Choice::Project {
                client: client_of(&core.catalog, project),
                project: project.clone(),
                activity: None,
            };
        }
    }

    /// Back to the defaults (the view closed or opens): no values, start
    /// now, the last used project on the next [`Self::refresh`]. The serial
    /// keeps growing, so messages for an old value stay stale.
    pub fn reset(&mut self) {
        *self = Self {
            dismissal: Dismissal::new(self.dismissal.serial + 1),
            ..Self::default()
        };
    }

    /// The request; an activity the provider does not offer does not count.
    fn request(&self, start: Option<Timestamp>, core: &AppState) -> StartRequest {
        let (client, project, activity) = match &self.project {
            Choice::Project {
                client,
                project,
                activity,
            } => (client.clone(), Some(project.clone()), activity.clone()),
            _ => (None, None, None),
        };
        StartRequest {
            client,
            project,
            activity: activity.filter(|_| core.capabilities.activities),
            description: self.description.trim().to_owned(),
            start,
        }
    }

    /// The start time: the open inputs, else the chosen one (`None` = now).
    fn start_input(&self) -> Option<&TimeInput> {
        match &self.editing {
            Some(Editing::Time(input, _)) => Some(input),
            _ => self.custom.as_ref(),
        }
    }

    /// Names the open value (or none) in [`Msg::Escape`].
    pub fn serial(&self) -> u64 {
        self.dismissal.serial
    }

    /// Closes the open value (a dialog covers the view).
    pub fn close_value(&mut self) {
        self.close();
    }

    /// Closes the open value; messages for it become stale.
    fn close(&mut self) {
        if self.editing.take().is_some() {
            self.dismissal.serial += 1;
        }
    }

    /// Closes the open start time if it reads, keeping it.
    fn accept_time(&mut self) {
        if let Some(Editing::Time(input, picker)) = &mut self.editing {
            // Not over why it does not read.
            *picker = Picker::Closed;
            if input.parse("start").is_ok() {
                self.custom = Some(input.clone());
                self.close();
            }
        }
    }

    /// The start to send (`None` = now), or why Start is not possible.
    pub fn check(&self, core: &AppState, now: Timestamp) -> Result<Option<Timestamp>, Problem> {
        let start = self
            .start_input()
            .map(|i| i.parse("start"))
            .transpose()
            .map_err(Problem::Unreadable)?;
        self.check_at(start, core, now).map_err(Problem::Time)?;
        Ok(start)
    }

    fn check_at(
        &self,
        start: Option<Timestamp>,
        core: &AppState,
        now: Timestamp,
    ) -> Result<(), TimeError> {
        let running = core.running.as_ref().map(|r| r.start);
        timer::check_start(
            &self.request(start, core),
            start.unwrap_or(now),
            now,
            running,
            core.last_end,
            &core.capabilities,
            &core.provider_name,
        )
    }

    fn start(&self, start: Option<Timestamp>, core: &AppState) -> Outcome {
        Outcome::Send(Command::Start {
            request: self.request(start, core),
            mode: None,
        })
    }

    /// Whether a value is open.
    #[cfg(test)]
    fn editing(&self) -> bool {
        self.editing.is_some()
    }

    pub fn update(&mut self, msg: Msg, core: &AppState, now: Timestamp) -> Outcome {
        let current = |serial| serial == self.dismissal.serial;
        match msg {
            Msg::Open(field) => {
                self.dismissal.serial += 1;
                self.editing = Some(match field {
                    Field::Project => {
                        let mut all = inline_edit::choices(
                            &core.catalog,
                            core.capabilities.activities,
                            &core.recent.projects,
                        );
                        all.insert(0, Choice::NoProject);
                        Editing::Project(combo_box::State::new(all))
                    }
                    Field::Time => {
                        let at = self.custom.clone();
                        Editing::Time(at.unwrap_or_else(|| TimeInput::local(now)), Picker::Closed)
                    }
                });
                return Outcome::Focus(match field {
                    Field::Project => inline_edit::NAMES_ID,
                    Field::Time => inline_edit::START_TIME_ID,
                });
            }
            Msg::Pick(choice) => {
                self.project = choice;
                self.close();
            }
            Msg::Time(m) => {
                if let Some(Editing::Time(input, picker)) = &mut self.editing
                    && input.apply(m, picker)
                {
                    return Outcome::Focus(inline_edit::START_DATE_ID);
                }
            }
            Msg::AcceptTime => self.accept_time(),
            Msg::Cancel(serial) if current(serial) => self.close(),
            Msg::Escape(serial) if current(serial) => {
                if self.editing.is_none() {
                    return Outcome::Close;
                }
                // Android's Back closes the calendar first, like Escape.
                if let Some(Editing::Time(_, picker)) = &mut self.editing
                    && picker.is_open()
                {
                    *picker = Picker::Closed;
                    return Outcome::Stay;
                }
                self.close();
            }
            Msg::Away(serial) if current(serial) => {
                if matches!(self.editing, Some(Editing::Time(..))) {
                    // An unreadable one stays open, so Start stays blocked.
                    self.accept_time();
                } else {
                    self.close();
                }
            }
            Msg::Cancel(_) | Msg::Escape(_) | Msg::Away(_) => {}
            Msg::Now => {
                self.custom = None;
                self.close();
            }
            Msg::Description(d) => self.description = d,
            Msg::Start | Msg::StartPomodoro => {
                if let Ok(start) = self.check(core, now) {
                    return self.start(start, core);
                }
            }
            Msg::StartAtPreviousEnd => {
                // Exactly at the end: the time fields have only minutes.
                if let Err(Problem::Time(TimeError::Overlap { previous_end })) =
                    self.check(core, now)
                    && self.check_at(Some(previous_end), core, now).is_ok()
                {
                    return self.start(Some(previous_end), core);
                }
            }
        }
        Outcome::Stay
    }
}

/// The start: its date and time inputs while open (with why they do not
/// read), else the elapsed time over "now (10:05)" or "since 09:30" (with
/// Now to go back), which opens them unless the provider only starts now.
fn start_value<'a, M: Clone + 'static>(
    form: &'a StartForm,
    core: &AppState,
    now: Timestamp,
    time: TimeFormat,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    if let Some(Editing::Time(input, picker)) = &form.editing {
        let inline = Inline {
            ids: (inline_edit::START_DATE_ID, inline_edit::START_TIME_ID),
            picker,
            dismissal: &form.dismissal,
            now,
        };
        let inputs = time_input::fields(
            input,
            Some(inline),
            STYLE.small_text_size,
            move |m| wrap(Msg::Time(m)),
            Some(wrap(Msg::AcceptTime)),
        );
        let mut col = column![inputs].spacing(STYLE.spacing / 2.0);
        if let Err(problem) = input.parse("start") {
            col = col.push(small(problem).boxed());
        }
        col = col.extend(inline_edit::touch_buttons(
            Some(wrap(Msg::AcceptTime)),
            wrap(Msg::Cancel(form.dismissal.serial)),
        ));
        return inline_edit::area(col, Some(&form.dismissal));
    }
    // A closed start time always reads (it is kept only then).
    let start = form.custom.as_ref().and_then(|i| i.parse("start").ok());
    let tz = jiff::tz::TimeZone::system();
    let since = match start {
        None => format!("now ({})", time.clock(now)),
        // Another day: with its date.
        Some(t) if local_date(t, &tz) != local_date(now, &tz) => {
            format!("since {}", time.date_time(t))
        }
        Some(t) => format!("since {}", time.clock(t)),
    };
    let value = running_entry::elapsed(
        now.duration_since(start.unwrap_or(now)),
        since,
        core.capabilities
            .backdated_start
            .then(|| wrap(Msg::Open(Field::Time))),
    );
    match start {
        None => value,
        Some(_) => row![
            value,
            small_button("Now")
                .style(iced::widget::button::text)
                .on_press(wrap(Msg::Now)),
        ]
        .align_y(Alignment::Center)
        .boxed(),
    }
}

/// The project names on the project's color, or the drop-down while open.
fn project_value<'a, M: Clone + 'static>(
    form: &'a StartForm,
    core: &AppState,
    now: Timestamp,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let label = form.project.to_string();
    if let Some(Editing::Project(state)) = &form.editing {
        let cancel = wrap(Msg::Cancel(form.dismissal.serial));
        let combo = inline_edit::combo(
            state,
            &label,
            None,
            STYLE.text_size,
            cancel.clone(),
            move |c| wrap(Msg::Pick(c)),
        );
        let editor =
            column![combo, inline_edit::touch_buttons(None, cancel)].spacing(STYLE.spacing / 2.0);
        return inline_edit::area(editor, Some(&form.dismissal));
    }
    let entry = inline_edit::apply(&TimeEntry::started(now), &form.project, &core.catalog);
    let color = tt_core::catalog::entry_color(&core.catalog, &entry, core.current);
    inline_edit::value(
        one_line(&label, color, STYLE.text_size),
        Some(wrap(Msg::Open(Field::Project))),
    )
}

/// The view's parts of the main window: the middle of the top row (laid
/// out like the running entry: start, names, the description field where
/// Enter starts); its right (Start, Start Pomodoro when `pomodoro`, and
/// `cancel`, stacked like Stop and "Stop at…"; Start only while possible);
/// and what goes under the top row: that the provider only starts now, why
/// Start is not possible (an unreadable open time says so under itself),
/// or the overlap choices. Without `live` (a dialog covers the view) the
/// description takes no input.
#[allow(clippy::too_many_arguments)]
pub fn top<'a, M: Clone + 'static>(
    form: &'a StartForm,
    core: &AppState,
    now: Timestamp,
    time: TimeFormat,
    pomodoro: bool,
    live: bool,
    cancel: M,
    compact: bool,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> (Element<'a, M>, Element<'a, M>, Option<Element<'a, M>>) {
    let summary = running_entry::layout(
        start_value(form, core, now, time, wrap),
        project_value(form, core, now, wrap),
        input("Description", &form.description, STYLE.small_text_size)
            .id(DESCRIPTION_ID)
            .on_input_maybe(live.then_some(move |d| wrap(Msg::Description(d))))
            .on_submit_maybe(live.then(|| wrap(Msg::Start))),
        compact,
    );
    let check = form.check(core, now);
    let enabled = check.is_ok();
    let mut buttons = vec![action_button("Start", enabled.then(|| wrap(Msg::Start)))];
    let cancel = action_button("Cancel", Some(cancel));
    if pomodoro {
        buttons.push(action_button(
            super::pomodoro::START,
            enabled.then(|| wrap(Msg::StartPomodoro)),
        ));
    }
    // In a line of two, the long label gets a line of its own.
    buttons.insert(if compact { 1 } else { buttons.len() }, cancel);
    let actions = actions(buttons, compact);
    let mut lines: Vec<Element<'a, M>> = Vec::new();
    if !core.capabilities.backdated_start {
        lines.push(
            small(
                TimeError::BackdatingUnsupported {
                    provider: core.provider_name.clone(),
                }
                .to_string(),
            )
            .boxed(),
        );
    }
    match check {
        Ok(_) => {}
        Err(Problem::Time(TimeError::Overlap { previous_end })) => {
            let at = time.clock(previous_end);
            lines.push(
                small(format!(
                    "The start overlaps the previous entry, which ended at {at}."
                ))
                .boxed(),
            );
            lines.push(
                row![
                    small_button("Use now").on_press(wrap(Msg::Now)),
                    small_button(format!("Start at {at}")).on_press(wrap(Msg::StartAtPreviousEnd)),
                ]
                .spacing(STYLE.spacing)
                .boxed(),
            );
        }
        // Shown under the open start time.
        Err(Problem::Unreadable(_)) if matches!(form.editing, Some(Editing::Time(..))) => {}
        Err(problem) => lines.push(small(problem.to_string()).boxed()),
    }
    let notice = (!lines.is_empty()).then(|| {
        Column::with_children(lines)
            .spacing(STYLE.spacing / 2.0)
            .boxed()
    });
    (summary, actions, notice)
}

/// `content` (the main window) while the view is shown: Escape sends
/// [`Msg::Escape`], a press outside the open value [`Msg::Away`].
pub fn root<'a, M: Clone + 'a>(
    form: &StartForm,
    content: impl iced::widget::Widget<M> + 'a,
    wrap: impl Fn(Msg) -> M,
) -> Element<'a, M> {
    inline_edit::root_with(
        content,
        Some(&form.dismissal),
        |serial| wrap(Msg::Escape(serial)),
        |serial| wrap(Msg::Away(serial)),
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use iced::keyboard::Key;
    use iced::keyboard::key::Named;
    use iced::widget::Id;
    use tt_core::model::{Activity, Catalog, Client, Project};
    use tt_core::provider::Capabilities;
    use tt_core::worker::Recent;

    use super::*;

    /// Cancel's message in the tests.
    const CANCEL: Msg = Msg::Description(String::new());

    fn at(h: u32, m: u32) -> Timestamp {
        format!("2026-11-02T{h:02}:{m:02}:00Z").parse().unwrap()
    }

    fn catalog() -> Catalog {
        let client = |id: &str, name: &str| Client {
            id: id.into(),
            name: name.into(),
            archived: false,
            color: None,
        };
        let project = |id: &str, name: &str, client: Option<&str>| Project {
            id: id.into(),
            name: name.into(),
            client_id: client.map(Into::into),
            archived: false,
            color: None,
        };
        Catalog {
            clients: vec![client("c-acme", "Acme"), client("c-globex", "Globex")],
            projects: vec![
                project("p-web", "Website", Some("c-acme")),
                project("p-shop", "Shop", Some("c-acme")),
                project("p-ops", "Ops", Some("c-globex")),
                project("p-int", "Internal", None),
            ],
            activities: vec![
                Activity {
                    id: "a-dev".into(),
                    name: "Development".into(),
                    project_id: None,
                    archived: false,
                },
                Activity {
                    id: "a-qa".into(),
                    name: "QA".into(),
                    project_id: Some("p-shop".into()),
                    archived: false,
                },
            ],
            break_types: vec![],
        }
    }

    fn state() -> AppState {
        AppState {
            catalog: Arc::new(catalog()),
            ..AppState::default()
        }
    }

    fn project(client: Option<&str>, project: &str, activity: Option<&str>) -> Choice {
        Choice::Project {
            client: client.map(Into::into),
            project: project.into(),
            activity: activity.map(Into::into),
        }
    }

    fn ui<'a>(form: &'a StartForm, core: &'a AppState, now: Timestamp) -> Element<'a, Msg> {
        ui_with(form, core, now, false)
    }

    /// The view as the main window lays it out (top row, notice under it,
    /// the root around both), with Start Pomodoro when `pomodoro`.
    fn ui_with<'a>(
        form: &'a StartForm,
        core: &'a AppState,
        now: Timestamp,
        pomodoro: bool,
    ) -> Element<'a, Msg> {
        let (summary, actions, notice) = top(
            form,
            core,
            now,
            TimeFormat::default(),
            pomodoro,
            true,
            CANCEL,
            false,
            |m| m,
        );
        let content = iced::widget::column![row![summary, actions]].push(notice.boxed());
        root(form, content, |m| m)
    }

    /// The messages of a click on `target` (a label or an id).
    fn click<S>(view: Element<'_, Msg>, target: S) -> Vec<Msg>
    where
        S: iced_test::Selector + Send,
        S::Output: iced_test::selector::Bounded + Clone + Send + Sync + 'static,
    {
        let mut sim = iced_test::simulator(view);
        sim.click(target).unwrap();
        sim.into_messages().collect()
    }

    /// Feeds the simulator's messages back into the form; the last outcome.
    fn feed(form: &mut StartForm, core: &AppState, now: Timestamp, msgs: Vec<Msg>) -> Outcome {
        msgs.into_iter()
            .map(|m| form.update(m, core, now))
            .last()
            .unwrap_or(Outcome::Stay)
    }

    #[test]
    fn project_list_recent_first_client_first_with_activities() {
        let c = catalog();
        let labels = |all: Vec<Choice>| all.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(
            labels(inline_edit::choices(&c, false, &["Ops".into()])),
            ["Globex / Ops", "Acme / Shop", "Acme / Website", "Internal"],
            "recent first, then alphabetically by client / project"
        );
        assert_eq!(
            labels(inline_edit::choices(&c, true, &[]))[..4],
            [
                "Acme / Shop",
                "Acme / Shop · Development",
                "Acme / Shop · QA",
                "Acme / Website"
            ],
            "each project with the activities it allows"
        );
    }

    #[test]
    fn laid_out_like_the_running_entry() {
        let core = state();
        let now = at(10, 5);
        let mut form = StartForm::default();
        form.refresh(&core);
        let mut sim = iced_test::simulator(ui_with(&form, &core, now, true));
        let since = format!("now ({})", TimeFormat::default().clock(now));
        let elapsed = sim.find("00:00:00").unwrap().bounds();
        let start_value = sim.find(since.as_str()).unwrap().bounds();
        let names = sim.find("No project").unwrap().bounds();
        let description = sim.find(Id::new(DESCRIPTION_ID)).unwrap().bounds();
        assert!(elapsed.y < start_value.y, "elapsed over the start");
        assert!(elapsed.x < names.x && names.y < description.y);
        let start = sim.find("Start").unwrap().bounds();
        let pomodoro = sim.find(super::super::pomodoro::START).unwrap().bounds();
        let cancel = sim.find("Cancel").unwrap().bounds();
        assert!(names.x + names.width < start.x, "buttons at the right");
        assert!(
            start.y < pomodoro.y && pomodoro.y < cancel.y,
            "Start, Start Pomodoro, Cancel from the top"
        );
        assert!(sim.find("Set time").is_err(), "no Set time button");
        assert_eq!(click(ui(&form, &core, now), "Cancel").last(), Some(&CANCEL));
    }

    #[test]
    fn project_value_opens_a_drop_down_and_picks_client_with_project() {
        let core = state();
        let mut form = StartForm::default();
        form.refresh(&core);
        let msgs = click(ui(&form, &core, at(10, 0)), "No project");
        assert_eq!(msgs.last(), Some(&Msg::Open(Field::Project)));
        assert_eq!(
            feed(&mut form, &core, at(10, 0), msgs),
            Outcome::Focus(inline_edit::NAMES_ID)
        );
        // Typing a client's name narrows to its projects; Enter picks.
        let mut sim = iced_test::simulator(ui(&form, &core, at(10, 0)));
        sim.click(Id::new(inline_edit::NAMES_ID)).unwrap();
        sim.typewrite("globex");
        sim.tap_key(Key::Named(Named::Enter));
        let msgs: Vec<Msg> = sim.into_messages().collect();
        feed(&mut form, &core, at(10, 0), msgs);
        assert_eq!(form.project, project(Some("Globex"), "Ops", None));
        assert!(!form.editing(), "closed after the pick");
        let Outcome::Send(Command::Start { request, .. }) =
            form.update(Msg::Start, &core, at(10, 0))
        else {
            panic!("not started")
        };
        assert_eq!(
            (request.client.as_deref(), request.project.as_deref()),
            (Some("Globex"), Some("Ops"))
        );
    }

    #[test]
    fn escape_restores_and_click_away_closes_the_project() {
        let core = state();
        let mut form = StartForm {
            project: project(Some("Acme"), "Website", None),
            ..StartForm::default()
        };
        form.update(Msg::Open(Field::Project), &core, at(10, 0));
        let mut sim = iced_test::simulator(ui(&form, &core, at(10, 0)));
        sim.click(Id::new(inline_edit::NAMES_ID)).unwrap();
        sim.typewrite("glob");
        sim.tap_key(Key::Named(Named::Escape));
        let msgs: Vec<Msg> = sim.into_messages().collect();
        assert!(
            msgs.iter()
                .all(|m| matches!(m, Msg::Cancel(_) | Msg::Escape(_))),
            "{msgs:?}"
        );
        // The drop-down's close and the root's Escape: only the value closes.
        assert!(msgs.len() > 1, "{msgs:?}");
        assert_eq!(feed(&mut form, &core, at(10, 0), msgs), Outcome::Stay);
        assert!(!form.editing());
        assert_eq!(form.project, project(Some("Acme"), "Website", None));
        // A click elsewhere closes the drop-down, also without a pick.
        form.update(Msg::Open(Field::Project), &core, at(10, 0));
        let msgs = click(ui(&form, &core, at(10, 0)), Id::new(DESCRIPTION_ID));
        feed(&mut form, &core, at(10, 0), msgs);
        assert!(!form.editing());
        assert_eq!(form.project, project(Some("Acme"), "Website", None));
        // The start time: typed, then Escape restores now.
        form.update(Msg::Open(Field::Time), &core, at(10, 0));
        form.update(
            Msg::Time(time_input::Msg::Time("09:30".into())),
            &core,
            at(10, 0),
        );
        let mut sim = iced_test::simulator(ui(&form, &core, at(10, 0)));
        sim.tap_key(Key::Named(Named::Escape));
        let msgs: Vec<Msg> = sim.into_messages().collect();
        assert_eq!(feed(&mut form, &core, at(10, 0), msgs), Outcome::Stay);
        assert!(!form.editing());
        assert_eq!(form.custom, None, "Escape: still now");
    }

    #[test]
    fn escape_with_nothing_open_closes_and_enter_starts() {
        let core = state();
        let now = at(10, 0);
        let mut form = StartForm::default();
        let mut sim = iced_test::simulator(ui(&form, &core, now));
        sim.tap_key(Key::Named(Named::Escape));
        let msgs: Vec<Msg> = sim.into_messages().collect();
        assert_eq!(feed(&mut form, &core, now, msgs), Outcome::Close);
        // A stale Escape (for a value closed since) does nothing.
        form.update(Msg::Open(Field::Project), &core, now);
        let stale = Msg::Escape(form.dismissal.serial);
        form.update(Msg::Cancel(form.dismissal.serial), &core, now);
        assert_eq!(form.update(stale, &core, now), Outcome::Stay);
        // Enter in the description starts.
        let mut sim = iced_test::simulator(ui(&form, &core, now));
        sim.click(Id::new(DESCRIPTION_ID)).unwrap();
        sim.typewrite("planning");
        sim.tap_key(Key::Named(Named::Enter));
        let msgs: Vec<Msg> = sim.into_messages().collect();
        let Outcome::Send(Command::Start { request, .. }) = feed(&mut form, &core, now, msgs)
        else {
            panic!("not started")
        };
        assert_eq!(request.description, "planning");
    }

    /// Opens the start time and types 09:30 (`at(9, 30)`) without Enter.
    fn type_half_past_nine(form: &mut StartForm, core: &AppState, now: Timestamp) -> TimeInput {
        let typed = TimeInput::local(at(9, 30));
        form.update(Msg::Open(Field::Time), core, now);
        form.update(
            Msg::Time(time_input::Msg::Date(typed.date.clone())),
            core,
            now,
        );
        form.update(
            Msg::Time(time_input::Msg::Time(typed.time.clone())),
            core,
            now,
        );
        typed
    }

    #[test]
    fn typed_start_time_counts_without_enter() {
        let core = state();
        let now = at(10, 5);
        // Start pressed right away: the press outside arrives first.
        for button in ["Start", super::super::pomodoro::START] {
            let mut form = StartForm::default();
            type_half_past_nine(&mut form, &core, now);
            assert_eq!(form.check(&core, now), Ok(Some(at(9, 30))));
            let msgs = click(ui_with(&form, &core, now, true), button);
            let Outcome::Send(Command::Start { request, .. }) = feed(&mut form, &core, now, msgs)
            else {
                panic!("{button}: not started")
            };
            assert_eq!(request.start, Some(at(9, 30)), "{button}");
        }
        // A click on the description keeps it, like Enter.
        let mut form = StartForm::default();
        let typed = type_half_past_nine(&mut form, &core, now);
        let msgs = click(ui(&form, &core, now), Id::new(DESCRIPTION_ID));
        feed(&mut form, &core, now, msgs);
        assert!(!form.editing());
        assert_eq!(form.custom, Some(typed));
        // The view closed (Cancel): the next opening starts now.
        form.description = "planning".into();
        form.reset();
        assert_eq!(form.check(&core, now), Ok(None));
        assert_eq!(form.description, "");
    }

    #[test]
    fn unreadable_typed_start_time_blocks_start() {
        let core = state();
        let now = at(10, 5);
        let mut form = StartForm::default();
        form.update(Msg::Open(Field::Time), &core, now);
        form.update(Msg::Time(time_input::Msg::Time("9".into())), &core, now);
        assert!(matches!(
            form.check(&core, now),
            Err(Problem::Unreadable(_))
        ));
        assert_eq!(form.update(Msg::Start, &core, now), Outcome::Stay);
        assert_eq!(form.update(Msg::StartPomodoro, &core, now), Outcome::Stay);
        let msgs = click(ui(&form, &core, now), "Start");
        assert!(!msgs.contains(&Msg::Start), "Start disabled: {msgs:?}");
        feed(&mut form, &core, now, msgs);
        assert!(form.editing(), "the click elsewhere leaves it open");
        assert_eq!(form.custom, None);
    }

    #[test]
    fn start_time_in_place_enter_accepts_and_now_goes_back() {
        let core = state();
        let mut form = StartForm::default();
        let now = at(10, 5);
        let shown = format!("now ({})", TimeFormat::default().clock(now));
        let msgs = click(ui(&form, &core, now), shown.as_str());
        assert_eq!(
            feed(&mut form, &core, now, msgs),
            Outcome::Focus(inline_edit::START_TIME_ID)
        );
        let half_past_nine = TimeInput::local(at(9, 30));
        form.update(
            Msg::Time(time_input::Msg::Date(half_past_nine.date.clone())),
            &core,
            now,
        );
        form.update(Msg::Time(time_input::Msg::Time("9".into())), &core, now);
        {
            let mut sim = iced_test::simulator(ui(&form, &core, now));
            assert!(sim.find("Enter the start as YYYY-MM-DD and HH:MM.").is_ok());
        }
        form.update(Msg::AcceptTime, &core, now);
        assert!(form.editing(), "unreadable: stays open");
        form.update(
            Msg::Time(time_input::Msg::Time(half_past_nine.time.clone())),
            &core,
            now,
        );
        form.update(Msg::AcceptTime, &core, now);
        assert!(!form.editing());
        assert_eq!(form.custom, Some(half_past_nine));
        assert_eq!(form.check(&core, now), Ok(Some(at(9, 30))));
        {
            let mut sim = iced_test::simulator(ui(&form, &core, now));
            let since = format!("since {}", TimeFormat::default().clock(at(9, 30)));
            assert!(sim.find(since.as_str()).is_ok());
            assert!(sim.find("00:35:00").is_ok(), "elapsed from the start");
        }
        let msgs = click(ui(&form, &core, now), "Now");
        feed(&mut form, &core, now, msgs);
        assert_eq!(form.custom, None);
        // Another day: with its date.
        let yesterday = at(9, 30) - jiff::SignedDuration::from_hours(24);
        form.custom = Some(TimeInput::local(yesterday));
        let mut sim = iced_test::simulator(ui(&form, &core, now));
        let since = format!("since {}", TimeFormat::default().date_time(yesterday));
        assert!(sim.find(since.as_str()).is_ok(), "{since}");
    }

    #[test]
    fn start_with_defaults_and_with_fields() {
        let core = state();
        let mut form = StartForm::default();
        form.refresh(&core);
        assert_eq!(
            form.update(Msg::Start, &core, at(10, 0)),
            Outcome::Send(Command::Start {
                request: StartRequest::default(),
                mode: None
            })
        );
        form.update(
            Msg::Pick(project(Some("Acme"), "Shop", Some("QA"))),
            &core,
            at(10, 0),
        );
        form.update(Msg::Description(" homepage ".into()), &core, at(10, 0));
        let Outcome::Send(Command::Start { request, .. }) =
            form.update(Msg::Start, &core, at(10, 0))
        else {
            panic!()
        };
        assert_eq!(
            (
                request.client.as_deref(),
                request.project.as_deref(),
                request.activity.as_deref(),
                request.description.as_str()
            ),
            (Some("Acme"), Some("Shop"), Some("QA"), "homepage")
        );
        form.update(Msg::Pick(Choice::NoProject), &core, at(10, 0));
        assert_eq!(form.project, Choice::NoProject);
    }

    #[test]
    fn last_used_project_is_the_default() {
        let mut core = state();
        let mut form = StartForm::default();
        form.refresh(&core);
        assert_eq!(form.project, Choice::NoProject, "empty history: none");
        core.recent = Recent {
            projects: vec!["Website".into(), "Ops".into()],
            ..Recent::default()
        };
        let mut form = StartForm::default();
        form.refresh(&core);
        assert_eq!(form.project, project(Some("Acme"), "Website", None));
        // Later snapshots keep the user's choice.
        form.update(Msg::Pick(Choice::NoProject), &core, at(10, 0));
        form.refresh(&core);
        assert_eq!(form.project, Choice::NoProject);
        // Reset: the last used one again.
        form.reset();
        form.refresh(&core);
        assert_eq!(form.project, project(Some("Acme"), "Website", None));
    }

    #[test]
    fn validation_messages() {
        let mut core = state();
        let now = at(10, 0);
        let mut form = StartForm::default();
        form.refresh(&core);
        // Future start.
        form.custom = Some(TimeInput::local(at(10, 30)));
        assert_eq!(
            form.check(&core, now).unwrap_err().to_string(),
            "The time cannot be in the future."
        );
        assert_eq!(form.update(Msg::Start, &core, now), Outcome::Stay);
        {
            let mut sim = iced_test::simulator(ui(&form, &core, now));
            assert!(sim.find("The time cannot be in the future.").is_ok());
            sim.click("Start").unwrap();
            assert!(
                !sim.into_messages().any(|m| m == Msg::Start),
                "Start disabled"
            );
        }
        // Overlap: previous ended 10:00, start 09:45 → choices; "Start at" uses 10:00.
        core.last_end = Some(at(10, 0));
        form.custom = Some(TimeInput::local(at(9, 45)));
        assert_eq!(
            form.check(&core, at(10, 5)),
            Err(Problem::Time(TimeError::Overlap {
                previous_end: at(10, 0)
            }))
        );
        let start_at = format!("Start at {}", TimeFormat::default().clock(at(10, 0)));
        {
            let mut sim = iced_test::simulator(ui(&form, &core, at(10, 5)));
            let use_now = sim.find("Use now").unwrap().bounds();
            let start_at = sim.find(start_at.as_str()).unwrap().bounds();
            let start = sim.find("Start").unwrap().bounds();
            assert!((use_now.y - start_at.y).abs() < 1.0 && use_now.x < start_at.x);
            assert!(start.y < use_now.y, "under the top row");
        }
        assert_eq!(
            click(ui(&form, &core, at(10, 5)), "Use now").last(),
            Some(&Msg::Now)
        );
        let msgs = click(ui(&form, &core, at(10, 5)), start_at.as_str());
        let Outcome::Send(Command::Start { request, .. }) = feed(&mut form, &core, at(10, 5), msgs)
        else {
            panic!()
        };
        assert_eq!(request.start, Some(at(10, 0)));
        // An end with seconds (minute fields cannot show it) still starts exactly there.
        let end = at(10, 0) + jiff::SignedDuration::from_secs(30);
        core.last_end = Some(end);
        form.custom = Some(TimeInput::local(at(9, 45)));
        let Outcome::Send(Command::Start { request, .. }) =
            form.update(Msg::StartAtPreviousEnd, &core, at(10, 5))
        else {
            panic!()
        };
        assert_eq!(request.start, Some(end));
        // Provider without backdating: the start is plain text, with a note.
        core.capabilities = Capabilities {
            backdated_start: false,
            ..Capabilities::default()
        };
        core.provider_name = "Jibble".into();
        core.last_end = None;
        form.custom = Some(TimeInput::local(at(9, 0)));
        assert_eq!(
            form.check(&core, now).unwrap_err().to_string(),
            "Jibble only starts entries now."
        );
        form.custom = None;
        let mut sim = iced_test::simulator(ui(&form, &core, now));
        assert!(sim.find("Jibble only starts entries now.").is_ok());
        sim.click(format!("now ({})", TimeFormat::default().clock(now)).as_str())
            .unwrap();
        assert!(
            !sim.into_messages().any(|m| matches!(m, Msg::Open(_))),
            "not editable"
        );
    }

    #[test]
    fn hidden_activity_is_left_out() {
        let mut core = state();
        core.capabilities.activities = false;
        let mut form = StartForm {
            project: project(None, "Internal", Some("Development")),
            ..StartForm::default()
        };
        let Outcome::Send(Command::Start { request, .. }) =
            form.update(Msg::Start, &core, at(10, 0))
        else {
            panic!("not started");
        };
        assert_eq!(request.activity, None);
    }

    #[test]
    fn start_pomodoro_button_only_with_pomodoro_on() {
        let core = state();
        let form = StartForm::default();
        let mut off = iced_test::simulator(ui_with(&form, &core, at(10, 0), false));
        assert!(off.find(super::super::pomodoro::START).is_err());
        let msgs = click(
            ui_with(&form, &core, at(10, 0), true),
            super::super::pomodoro::START,
        );
        assert_eq!(msgs.last(), Some(&Msg::StartPomodoro));
    }
}
