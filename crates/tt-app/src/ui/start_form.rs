//! Start form: the project (with client and activity) and the start time
//! shown as values that open in place on a click (Enter accepts, Escape
//! restores; a click elsewhere keeps a readable start time and restores the
//! project), and the description. Validation uses the core
//! rules (`tt_core::timer::check_start`), so the form and core agree.

use std::fmt;

use iced::widget::{Column, button, column, combo_box, row, text_input};
use iced::{Alignment, Element, Length};
use jiff::Timestamp;
use tt_core::timer::{self, StartRequest, TimeError};
use tt_core::worker::{AppState, Command};

use super::TimeFormat;
use super::inline_edit::{self, Choice, Dismissal};
use super::names::client_of;
use super::style::{STYLE, body, dialog_button, dialog_buttons, small};
use super::time_input::{self, TimeInput};

/// Width of the "Project" and "Start time" labels.
const LABEL_WIDTH: f32 = 64.0;

/// A value of the form that opens in place.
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
    /// Escape, for the field opened as this serial.
    Cancel(u64),
    /// A click elsewhere, for the field opened as this serial.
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
    /// Start: send this and close the dialog.
    Send(Command),
    /// A value opened: focus this input.
    Focus(&'static str),
}

/// The open value.
enum Editing {
    Project(combo_box::State<Choice>),
    Time(TimeInput),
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
            Some(Editing::Time(input)) => Some(input),
            _ => self.custom.as_ref(),
        }
    }

    /// Closes the open start time if it reads, keeping it.
    fn accept_time(&mut self) {
        if let Some(Editing::Time(input)) = &self.editing
            && input.parse("start").is_ok()
        {
            self.custom = Some(input.clone());
            self.editing = None;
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

    /// The start command; the form keeps the project (now the last used)
    /// without its activity.
    fn start(&mut self, start: Option<Timestamp>, core: &AppState) -> Command {
        let request = self.request(start, core);
        self.description.clear();
        if let Choice::Project { activity, .. } = &mut self.project {
            *activity = None;
        }
        self.custom = None;
        self.editing = None;
        Command::Start {
            request,
            mode: None,
        }
    }

    /// Closes the open value and goes back to now (the dialog closed), so
    /// the next opening does not start at an old time.
    pub fn close_value(&mut self) {
        self.editing = None;
        self.custom = None;
    }

    /// Whether a value is open.
    #[cfg(test)]
    fn editing(&self) -> bool {
        self.editing.is_some()
    }

    pub fn update(&mut self, msg: Msg, core: &AppState, now: Timestamp) -> Outcome {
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
                        Editing::Time(self.custom.clone().unwrap_or_else(|| TimeInput::local(now)))
                    }
                });
                return Outcome::Focus(match field {
                    Field::Project => inline_edit::NAMES_ID,
                    Field::Time => inline_edit::START_TIME_ID,
                });
            }
            Msg::Pick(choice) => {
                self.project = choice;
                self.editing = None;
            }
            Msg::Time(m) => {
                if let Some(Editing::Time(input)) = &mut self.editing {
                    input.apply(m);
                }
            }
            Msg::AcceptTime => self.accept_time(),
            Msg::Cancel(serial) => {
                if serial == self.dismissal.serial {
                    self.editing = None;
                }
            }
            Msg::Away(serial) => {
                if serial == self.dismissal.serial {
                    if matches!(self.editing, Some(Editing::Time(_))) {
                        // An unreadable one stays open, so Start stays blocked.
                        self.accept_time();
                    } else {
                        self.editing = None;
                    }
                }
            }
            Msg::Now => {
                self.custom = None;
                self.editing = None;
            }
            Msg::Description(d) => self.description = d,
            Msg::Start | Msg::StartPomodoro => {
                if let Ok(start) = self.check(core, now) {
                    return Outcome::Send(self.start(start, core));
                }
            }
            Msg::StartAtPreviousEnd => {
                // Exactly at the end: the time fields have only minutes.
                if let Err(Problem::Time(TimeError::Overlap { previous_end })) =
                    self.check(core, now)
                    && self.check_at(Some(previous_end), core, now).is_ok()
                {
                    return Outcome::Send(self.start(Some(previous_end), core));
                }
            }
        }
        Outcome::Stay
    }
}

/// "Project" with the project value, or its drop-down while open.
fn project_row<M: Clone + 'static>(
    form: &StartForm,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'_, M> {
    let label = form.project.to_string();
    let value = match &form.editing {
        Some(Editing::Project(state)) => inline_edit::area(
            inline_edit::combo(
                state,
                &label,
                None,
                STYLE.text_size,
                wrap(Msg::Cancel(form.dismissal.serial)),
                move |c| wrap(Msg::Pick(c)),
            ),
            Some(&form.dismissal),
        ),
        _ => inline_edit::value(body(label), Some(wrap(Msg::Open(Field::Project)))),
    };
    row![small("Project").width(LABEL_WIDTH), value]
        .spacing(STYLE.spacing)
        .align_y(Alignment::Center)
        .into()
}

/// "Start time" with "now (10:05)" or the chosen time (with Now to go back),
/// or its date and time inputs while open; fixed to now without backdating.
fn time_row<'a, M: Clone + 'static>(
    form: &'a StartForm,
    core: &'a AppState,
    now: Timestamp,
    time: TimeFormat,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let mut line = row![small("Start time").width(LABEL_WIDTH)]
        .spacing(STYLE.spacing)
        .align_y(Alignment::Center);
    if let Some(Editing::Time(input)) = &form.editing {
        let inputs = time_input::fields(
            input,
            Some((inline_edit::START_DATE_ID, inline_edit::START_TIME_ID)),
            STYLE.text_size,
            move |m| wrap(Msg::Time(m)),
            Some(wrap(Msg::AcceptTime)),
        );
        let mut col = column![inputs].spacing(STYLE.spacing / 2.0);
        if let Err(problem) = input.parse("start") {
            col = col.push(small(problem));
        }
        line = line.push(inline_edit::area(col, Some(&form.dismissal)));
        return line.into();
    }
    let shown = match &form.custom {
        None => format!("now ({})", time.clock(now)),
        Some(input) => input
            .parse("start")
            .map_or_else(|e| e, |t| time.date_time(t)),
    };
    let open = core
        .capabilities
        .backdated_start
        .then(|| wrap(Msg::Open(Field::Time)));
    line = line.push(inline_edit::value(body(shown), open));
    if form.custom.is_some() {
        line = line.push(
            button(small("Now"))
                .style(button::text)
                .on_press(wrap(Msg::Now)),
        );
    }
    line.into()
}

/// The form with its buttons in one row (Start, Start Pomodoro when
/// `pomodoro`, `cancel`); while a value is open, Escape restores it and a
/// click outside it sends [`Msg::Away`].
pub fn view<'a, M: Clone + 'static>(
    form: &'a StartForm,
    core: &'a AppState,
    now: Timestamp,
    time: TimeFormat,
    pomodoro: bool,
    cancel: M,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let mut col: Column<'a, M> = column![
        project_row(form, wrap),
        time_row(form, core, now, time, wrap),
        text_input("Description", &form.description)
            .size(STYLE.text_size)
            .on_input(move |d| wrap(Msg::Description(d)))
            .on_submit(wrap(Msg::Start)),
    ]
    .spacing(STYLE.spacing);
    if !core.capabilities.backdated_start {
        col = col.push(small(
            TimeError::BackdatingUnsupported {
                provider: core.provider_name.clone(),
            }
            .to_string(),
        ));
    }
    let col = match form.check(core, now) {
        Err(Problem::Time(TimeError::Overlap { previous_end })) => {
            let at = time.clock(previous_end);
            col.push(body(format!(
                "The start overlaps the previous entry, which ended at {at}."
            )))
            .push(dialog_buttons([
                dialog_button("Cancel", Some(cancel)),
                dialog_button("Use now", Some(wrap(Msg::Now))),
                dialog_button(
                    format!("Start at {at}"),
                    Some(wrap(Msg::StartAtPreviousEnd)),
                ),
            ]))
        }
        // Shown under the open start time.
        Err(Problem::Unreadable(_)) if matches!(form.editing, Some(Editing::Time(_))) => {
            col.push(buttons(false, pomodoro, cancel, wrap))
        }
        Err(problem) => col
            .push(small(problem.to_string()))
            .push(buttons(false, pomodoro, cancel, wrap)),
        Ok(_) => col.push(buttons(true, pomodoro, cancel, wrap)),
    };
    inline_edit::root_with(
        col.width(Length::Fill),
        form.editing.as_ref().map(|_| &form.dismissal),
        move |serial| wrap(Msg::Cancel(serial)),
        move |serial| wrap(Msg::Away(serial)),
    )
}

/// Cancel, "Start Pomodoro" when `pomodoro`, and Start, in one row.
fn buttons<'a, M: Clone + 'a>(
    enabled: bool,
    pomodoro: bool,
    cancel: M,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let buttons = [
        Some(dialog_button("Cancel", Some(cancel))),
        pomodoro.then(|| {
            dialog_button(
                super::pomodoro::START,
                enabled.then(|| wrap(Msg::StartPomodoro)),
            )
        }),
        Some(dialog_button("Start", enabled.then(|| wrap(Msg::Start)))),
    ];
    dialog_buttons(buttons.into_iter().flatten())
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

    /// [`ui`] with Start Pomodoro when `pomodoro`.
    fn ui_with<'a>(
        form: &'a StartForm,
        core: &'a AppState,
        now: Timestamp,
        pomodoro: bool,
    ) -> Element<'a, Msg> {
        view(
            form,
            core,
            now,
            TimeFormat::default(),
            pomodoro,
            Msg::Now,
            |m| m,
        )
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
    fn project_value_opens_a_drop_down_and_picks_client_with_project() {
        let core = state();
        let mut form = StartForm::default();
        form.refresh(&core);
        let mut sim = iced_test::simulator(ui(&form, &core, at(10, 0)));
        assert!(sim.find("Set time").is_err(), "no Set time button");
        sim.click("No project").unwrap();
        let msgs: Vec<Msg> = sim.into_messages().collect();
        assert_eq!(msgs, [Msg::Open(Field::Project)]);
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
        assert!(msgs.iter().all(|m| matches!(m, Msg::Cancel(_))), "{msgs:?}");
        feed(&mut form, &core, at(10, 0), msgs);
        assert!(!form.editing());
        assert_eq!(form.project, project(Some("Acme"), "Website", None));
        // A click elsewhere closes the drop-down, also without a pick.
        form.update(Msg::Open(Field::Project), &core, at(10, 0));
        let mut sim = iced_test::simulator(ui(&form, &core, at(10, 0)));
        sim.click("Description").unwrap();
        let msgs: Vec<Msg> = sim.into_messages().collect();
        feed(&mut form, &core, at(10, 0), msgs);
        assert!(!form.editing());
        assert_eq!(form.project, project(Some("Acme"), "Website", None));
        // The start time: typed, then a click on the description closes it.
        form.update(Msg::Open(Field::Time), &core, at(10, 0));
        form.update(
            Msg::Time(time_input::Msg::Time("09:30".into())),
            &core,
            at(10, 0),
        );
        let mut sim = iced_test::simulator(ui(&form, &core, at(10, 0)));
        sim.tap_key(Key::Named(Named::Escape));
        let msgs: Vec<Msg> = sim.into_messages().collect();
        feed(&mut form, &core, at(10, 0), msgs);
        assert!(!form.editing());
        assert_eq!(form.custom, None, "Escape: still now");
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
            let mut sim = iced_test::simulator(ui_with(&form, &core, now, true));
            sim.click(button).unwrap();
            let msgs: Vec<Msg> = sim.into_messages().collect();
            let Outcome::Send(Command::Start { request, .. }) = feed(&mut form, &core, now, msgs)
            else {
                panic!("{button}: not started")
            };
            assert_eq!(request.start, Some(at(9, 30)), "{button}");
        }
        // A click on the description keeps it, like Enter.
        let mut form = StartForm::default();
        let typed = type_half_past_nine(&mut form, &core, now);
        let mut sim = iced_test::simulator(ui(&form, &core, now));
        sim.click("Description").unwrap();
        let msgs: Vec<Msg> = sim.into_messages().collect();
        feed(&mut form, &core, now, msgs);
        assert!(!form.editing());
        assert_eq!(form.custom, Some(typed));
        // The dialog closed (Cancel): the next opening starts now.
        form.close_value();
        assert_eq!(form.check(&core, now), Ok(None));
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
        let mut sim = iced_test::simulator(ui(&form, &core, now));
        sim.click("Start").unwrap();
        let msgs: Vec<Msg> = sim.into_messages().collect();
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
        let mut sim = iced_test::simulator(ui(&form, &core, now));
        let shown = format!("now ({})", TimeFormat::default().clock(now));
        sim.click(shown.as_str()).unwrap();
        let msgs: Vec<Msg> = sim.into_messages().collect();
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
        let mut sim = iced_test::simulator(ui(&form, &core, now));
        sim.click("Now").unwrap();
        let msgs: Vec<Msg> = sim.into_messages().collect();
        feed(&mut form, &core, now, msgs);
        assert_eq!(form.custom, None);
    }

    #[test]
    fn start_and_cancel_share_one_row() {
        let core = state();
        let form = StartForm::default();
        let mut sim = iced_test::simulator(ui_with(&form, &core, at(10, 0), true));
        let start = sim.find("Start").unwrap().bounds();
        let pomodoro = sim.find(super::super::pomodoro::START).unwrap().bounds();
        let cancel = sim.find("Cancel").unwrap().bounds();
        assert!((start.y - cancel.y).abs() < 1.0 && (pomodoro.y - cancel.y).abs() < 1.0);
        assert!(
            cancel.x < pomodoro.x && pomodoro.x < start.x,
            "Cancel first, Start last"
        );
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
        assert_eq!(form.description, "", "description cleared after start");
        assert_eq!(
            form.project,
            project(Some("Acme"), "Shop", None),
            "project kept: it is the last used"
        );
        form.update(Msg::Pick(Choice::NoProject), &core, at(10, 0));
        assert_eq!(form.project, Choice::NoProject);
    }

    #[test]
    fn last_used_project_is_the_first_default() {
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
            assert_eq!(sim.into_messages().count(), 0, "Start disabled");
        }
        // Overlap: previous ended 10:00, start 09:45 → prompt; "Start at" uses 10:00.
        core.last_end = Some(at(10, 0));
        form.custom = Some(TimeInput::local(at(9, 45)));
        assert_eq!(
            form.check(&core, at(10, 5)),
            Err(Problem::Time(TimeError::Overlap {
                previous_end: at(10, 0)
            }))
        );
        {
            let mut sim = iced_test::simulator(ui(&form, &core, at(10, 5)));
            let labels = [
                "Cancel",
                "Use now",
                &*format!("Start at {}", TimeFormat::default().clock(at(10, 0))),
            ];
            let found: Vec<_> = labels
                .iter()
                .map(|l| sim.find(*l).unwrap().bounds())
                .collect();
            // The default simulator window is 1024 wide; the form fills it.
            crate::ui::style::tests::assert_dialog_row(&labels, &found, 1024.0);
        }
        let Outcome::Send(Command::Start { request, .. }) =
            form.update(Msg::StartAtPreviousEnd, &core, at(10, 5))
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
        // Provider without backdating: the start is plain text.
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
        sim.click(format!("now ({})", TimeFormat::default().clock(now)).as_str())
            .unwrap();
        assert_eq!(sim.into_messages().count(), 0, "not editable");
    }

    #[test]
    fn ui_fills_description_and_starts() {
        let core = state();
        let mut form = StartForm::default();
        form.update(Msg::Pick(project(None, "Internal", None)), &core, at(10, 0));
        let mut sim = iced_test::simulator(ui(&form, &core, at(10, 0)));
        sim.click("Description").unwrap();
        sim.typewrite("planning");
        let msgs: Vec<Msg> = sim.into_messages().collect();
        feed(&mut form, &core, at(10, 0), msgs);
        let mut sim = iced_test::simulator(ui(&form, &core, at(10, 0)));
        sim.click("Start").unwrap();
        let msgs: Vec<Msg> = sim.into_messages().collect();
        assert_eq!(msgs, [Msg::Start]);
        let Outcome::Send(Command::Start { request, .. }) =
            form.update(Msg::Start, &core, at(10, 0))
        else {
            panic!()
        };
        assert_eq!(
            (request.project.as_deref(), request.description.as_str()),
            (Some("Internal"), "planning")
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
        let mut off = iced_test::simulator(buttons(true, false, Msg::Now, |m| m));
        assert!(off.find(super::super::pomodoro::START).is_err());
        let mut on = iced_test::simulator(buttons(true, true, Msg::Now, |m| m));
        on.click(super::super::pomodoro::START).unwrap();
        assert_eq!(on.into_messages().collect::<Vec<_>>(), [Msg::StartPomodoro]);
    }
}
