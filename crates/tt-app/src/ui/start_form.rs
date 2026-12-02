//! Start form: client, project (filtered by client), activity (when the
//! provider has activities), start time (now or a custom time), description.
//! Validation uses the core rules (`tt_core::timer::check_start`), so the form
//! and core agree.

use std::fmt;

use iced::widget::{Column, button, column, row, text_input};
use iced::{Alignment, Element};
use jiff::Timestamp;
use tt_core::timer::{self, StartRequest, TimeError};
use tt_core::worker::{AppState, Command};

use super::TimeFormat;
use super::names::{self, Names};
use super::style::{STYLE, body, small};
use super::time_input::{self, TimeInput};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Names(names::Msg),
    Description(String),
    /// Use a custom start time (`true`) or now.
    CustomTime(bool),
    Time(time_input::Msg),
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

#[derive(Default)]
pub struct StartForm {
    pub names: Names,
    pub description: String,
    /// `None` = start now.
    pub custom: Option<TimeInput>,
}

impl StartForm {
    /// Rebuilds the selector options when the catalog or recent names changed;
    /// on the first state, applies the last used project.
    pub fn refresh(&mut self, core: &AppState) {
        self.names.refresh(core, true);
    }

    /// The request; a hidden activity field (e.g. after a catalog refresh
    /// archived the activities) does not count.
    fn request(&self, start: Option<Timestamp>, core: &AppState) -> StartRequest {
        let mut request = self.names.request(&self.description, start);
        if !core.capabilities.activities {
            request.activity = None;
        }
        request
    }

    /// The start to send (`None` = now), or why Start is not possible.
    pub fn check(&self, core: &AppState, now: Timestamp) -> Result<Option<Timestamp>, Problem> {
        let start = self
            .custom
            .as_ref()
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

    /// The start command; the form keeps client and project (now the last used).
    fn start(&mut self, start: Option<Timestamp>, core: &AppState) -> Command {
        let request = self.request(start, core);
        self.description.clear();
        self.names.activity = None;
        self.custom = None;
        Command::Start {
            request,
            mode: None,
        }
    }

    pub fn update(&mut self, msg: Msg, core: &AppState, now: Timestamp) -> Option<Command> {
        match msg {
            Msg::Names(m) => self.names.update(m, core),
            Msg::Description(d) => self.description = d,
            Msg::CustomTime(on) => time_input::toggle(&mut self.custom, on, now),
            Msg::Time(m) => time_input::edit(&mut self.custom, m),
            Msg::Start | Msg::StartPomodoro => {
                let start = self.check(core, now).ok()?;
                return Some(self.start(start, core));
            }
            Msg::StartAtPreviousEnd => {
                // Exactly at the end: the time fields have only minutes.
                if let Err(Problem::Time(TimeError::Overlap { previous_end })) =
                    self.check(core, now)
                {
                    self.check_at(Some(previous_end), core, now).ok()?;
                    return Some(self.start(Some(previous_end), core));
                }
            }
        }
        None
    }
}

/// "Start: now" with Set time, or the custom date and time with Now.
fn time_row<'a, M: Clone + 'a>(
    form: &'a StartForm,
    core: &'a AppState,
    now: Timestamp,
    time: TimeFormat,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let row = match &form.custom {
        None => row![
            small(format!("Start: now ({})", time.clock(now))),
            button(small("Set time")).on_press_maybe(
                core.capabilities
                    .backdated_start
                    .then(|| wrap(Msg::CustomTime(true)))
            ),
        ],
        Some(input) => row![
            time_input::view(input, "Start", move |m| wrap(Msg::Time(m))),
            button(small("Now")).on_press(wrap(Msg::CustomTime(false))),
        ],
    };
    row.spacing(STYLE.spacing).align_y(Alignment::Center).into()
}

/// The form; `pomodoro` adds "Start Pomodoro" next to Start.
pub fn view<'a, M: Clone + 'a>(
    form: &'a StartForm,
    core: &'a AppState,
    now: Timestamp,
    time: TimeFormat,
    pomodoro: bool,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let selectors = form
        .names
        .view(core.capabilities.activities, move |m| wrap(Msg::Names(m)));
    let mut col: Column<'a, M> = column![
        selectors,
        text_input("Description", &form.description)
            .size(STYLE.text_size)
            .on_input(move |d| wrap(Msg::Description(d)))
            .on_submit(wrap(Msg::Start)),
        time_row(form, core, now, time, wrap),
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
    match form.check(core, now) {
        Err(Problem::Time(TimeError::Overlap { previous_end })) => {
            let at = time.clock(previous_end);
            col.push(body(format!(
                "The start overlaps the previous entry, which ended at {at}."
            )))
            .push(
                row![
                    button(body(format!("Start at {at}"))).on_press(wrap(Msg::StartAtPreviousEnd)),
                    button(body("Use now")).on_press(wrap(Msg::CustomTime(false))),
                ]
                .spacing(STYLE.spacing),
            )
            .into()
        }
        Err(problem) => col
            .push(small(problem.to_string()))
            .push(start_buttons(false, pomodoro, wrap))
            .into(),
        Ok(_) => col.push(start_buttons(true, pomodoro, wrap)).into(),
    }
}

/// Start, and "Start Pomodoro" when `pomodoro`.
fn start_buttons<'a, M: Clone + 'a>(
    enabled: bool,
    pomodoro: bool,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let mut buttons = row![button(body("Start")).on_press_maybe(enabled.then(|| wrap(Msg::Start)))];
    if pomodoro {
        buttons = buttons.push(
            button(body(super::pomodoro::START))
                .on_press_maybe(enabled.then(|| wrap(Msg::StartPomodoro))),
        );
    }
    buttons.spacing(STYLE.spacing).into()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tt_core::model::{Activity, Catalog, Client, Project};
    use tt_core::worker::Recent;

    use super::names::{Pick, activity_names, client_of, ordered, project_names};
    use tt_core::provider::Capabilities;

    use super::*;

    fn at(h: u32, m: u32) -> Timestamp {
        format!("2026-11-02T{h:02}:{m:02}:00Z").parse().unwrap()
    }

    fn catalog() -> Catalog {
        Catalog {
            clients: vec![
                Client {
                    id: "c-acme".into(),
                    name: "Acme".into(),
                    archived: false,
                    color: None,
                },
                Client {
                    id: "c-globex".into(),
                    name: "Globex".into(),
                    archived: false,
                    color: None,
                },
            ],
            projects: vec![
                Project {
                    id: "p-web".into(),
                    name: "Website".into(),
                    client_id: Some("c-acme".into()),
                    archived: false,
                    color: None,
                },
                Project {
                    id: "p-shop".into(),
                    name: "Shop".into(),
                    client_id: Some("c-acme".into()),
                    archived: false,
                    color: None,
                },
                Project {
                    id: "p-ops".into(),
                    name: "Ops".into(),
                    client_id: Some("c-globex".into()),
                    archived: false,
                    color: None,
                },
                Project {
                    id: "p-int".into(),
                    name: "Internal".into(),
                    client_id: None,
                    archived: false,
                    color: None,
                },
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

    #[test]
    fn options_put_recent_first() {
        let opts = ordered(
            &["Website".into(), "website ".into()],
            ["Shop".into(), "website".into(), "Internal".into()],
        );
        let names: Vec<String> = opts.iter().map(ToString::to_string).collect();
        assert_eq!(names, ["None", "Website", "Internal", "Shop"]);
    }

    #[test]
    fn client_narrows_projects_and_project_fills_client() {
        let c = catalog();
        assert_eq!(project_names(&c, Some("acme")), ["Website", "Shop"]);
        assert_eq!(project_names(&c, None).len(), 4);
        assert_eq!(project_names(&c, Some("Unknown")), Vec::<String>::new());
        assert_eq!(client_of(&c, "Ops").as_deref(), Some("Globex"));
        assert_eq!(client_of(&c, "Internal"), None);
        assert_eq!(activity_names(&c, Some("Shop")), ["Development", "QA"]);
        assert_eq!(activity_names(&c, None), ["Development"]);

        let core = state();
        let mut form = StartForm::default();
        form.refresh(&core);
        form.update(
            Msg::Names(names::Msg::Project(Pick(Some("Ops".into())))),
            &core,
            at(10, 0),
        );
        assert_eq!(form.names.client.as_deref(), Some("Globex"));
        // Choosing another client drops a project that does not belong to it.
        form.update(
            Msg::Names(names::Msg::Client(Pick(Some("Acme".into())))),
            &core,
            at(10, 0),
        );
        assert_eq!(form.names.project, None);
        let offered: Vec<String> = form.names.project_options();
        assert_eq!(offered, ["None", "Shop", "Website"]);
    }

    #[test]
    fn start_with_defaults_and_with_fields() {
        let core = state();
        let mut form = StartForm::default();
        form.refresh(&core);
        assert_eq!(
            form.update(Msg::Start, &core, at(10, 0)),
            Some(Command::Start {
                request: StartRequest::default(),
                mode: None
            })
        );
        form.update(
            Msg::Names(names::Msg::Project(Pick(Some("Website".into())))),
            &core,
            at(10, 0),
        );
        form.update(Msg::Description(" homepage ".into()), &core, at(10, 0));
        let Some(Command::Start { request, .. }) = form.update(Msg::Start, &core, at(10, 0)) else {
            panic!()
        };
        assert_eq!(
            (
                request.client.as_deref(),
                request.project.as_deref(),
                request.description.as_str()
            ),
            (Some("Acme"), Some("Website"), "homepage")
        );
        assert_eq!(form.description, "", "description cleared after start");
        assert_eq!(
            form.names.project.as_deref(),
            Some("Website"),
            "project kept: it is the last used"
        );
    }

    #[test]
    fn last_used_project_is_the_first_default() {
        let mut core = state();
        let mut form = StartForm::default();
        form.refresh(&core);
        assert_eq!(form.names.project, None, "empty history: none");
        core.recent = Recent {
            projects: vec!["Website".into(), "Ops".into()],
            ..Recent::default()
        };
        let mut form = StartForm::default();
        form.refresh(&core);
        assert_eq!(
            (form.names.project.as_deref(), form.names.client.as_deref()),
            (Some("Website"), Some("Acme"))
        );
        let first: Vec<String> = form.names.project_options().into_iter().take(3).collect();
        assert_eq!(first, ["None", "Website", "Shop"]);
    }

    #[test]
    fn unchanged_state_keeps_the_options() {
        let core = state();
        let mut form = StartForm::default();
        form.refresh(&core);
        form.update(
            Msg::Names(names::Msg::Client(Pick(Some("Acme".into())))),
            &core,
            at(10, 0),
        );
        // Another snapshot with the same catalog and history (e.g. a status change).
        form.refresh(&AppState {
            pings: 5,
            ..core.clone()
        });
        let offered: Vec<String> = form.names.project_options();
        assert_eq!(offered, ["None", "Shop", "Website"]);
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
        assert_eq!(form.update(Msg::Start, &core, now), None);
        // Unreadable.
        form.custom = Some(TimeInput {
            date: "x".into(),
            time: "y".into(),
        });
        assert!(
            form.check(&core, now)
                .unwrap_err()
                .to_string()
                .contains("YYYY-MM-DD")
        );
        // Overlap: previous ended 10:00, start 09:45 → prompt; "Start at" uses 10:00.
        core.last_end = Some(at(10, 0));
        form.custom = Some(TimeInput::local(at(9, 45)));
        assert_eq!(
            form.check(&core, at(10, 5)),
            Err(Problem::Time(TimeError::Overlap {
                previous_end: at(10, 0)
            }))
        );
        let Some(Command::Start { request, .. }) =
            form.update(Msg::StartAtPreviousEnd, &core, at(10, 5))
        else {
            panic!()
        };
        assert_eq!(request.start, Some(at(10, 0)));
        // An end with seconds (minute fields cannot show it) still starts exactly there.
        let end = at(10, 0) + jiff::SignedDuration::from_secs(30);
        core.last_end = Some(end);
        form.custom = Some(TimeInput::local(at(9, 45)));
        let Some(Command::Start { request, .. }) =
            form.update(Msg::StartAtPreviousEnd, &core, at(10, 5))
        else {
            panic!()
        };
        assert_eq!(request.start, Some(end));
        // Provider without backdating.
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
    }

    #[test]
    fn ui_fills_fields_and_starts() {
        let core = state();
        let mut form = StartForm::default();
        form.refresh(&core);
        form.update(
            Msg::Names(names::Msg::Project(Pick(Some("Internal".into())))),
            &core,
            at(10, 0),
        );
        let mut ui = iced_test::simulator(view(
            &form,
            &core,
            at(10, 0),
            TimeFormat::default(),
            false,
            |m| m,
        ));
        ui.click("Description").unwrap();
        ui.typewrite("planning");
        let msgs: Vec<Msg> = ui.into_messages().collect();
        for m in msgs {
            form.update(m, &core, at(10, 0));
        }
        let mut ui = iced_test::simulator(view(
            &form,
            &core,
            at(10, 0),
            TimeFormat::default(),
            false,
            |m| m,
        ));
        ui.click("Start").unwrap();
        let msgs: Vec<Msg> = ui.into_messages().collect();
        assert_eq!(msgs, [Msg::Start]);
        let Some(Command::Start { request, .. }) = form.update(Msg::Start, &core, at(10, 0)) else {
            panic!()
        };
        assert_eq!(
            (request.project.as_deref(), request.description.as_str()),
            (Some("Internal"), "planning")
        );
    }

    #[test]
    fn activity_field_follows_capabilities() {
        let mut core = state();
        let form = StartForm::default();
        assert!(
            iced_test::simulator(view(
                &form,
                &core,
                at(10, 0),
                TimeFormat::default(),
                false,
                |m| m
            ))
            .find("Activity")
            .is_ok()
        );
        core.capabilities.activities = false;
        assert!(
            iced_test::simulator(view(
                &form,
                &core,
                at(10, 0),
                TimeFormat::default(),
                false,
                |m| m
            ))
            .find("Activity")
            .is_err()
        );
    }

    #[test]
    fn hidden_activity_is_left_out() {
        let mut core = state();
        core.capabilities.activities = false;
        let mut form = StartForm::default();
        form.names.activity = Some("Development".into());
        let Some(Command::Start { request, .. }) = form.update(Msg::Start, &core, at(10, 0)) else {
            panic!("not started");
        };
        assert_eq!(request.activity, None);
    }

    #[test]
    fn start_pomodoro_button_only_with_pomodoro_on() {
        let mut off = iced_test::simulator(start_buttons(true, false, |m| m));
        assert!(off.find(super::super::pomodoro::START).is_err());
        let mut on = iced_test::simulator(start_buttons(true, true, |m| m));
        on.click(super::super::pomodoro::START).unwrap();
        assert_eq!(on.into_messages().collect::<Vec<_>>(), [Msg::StartPomodoro]);
    }
}
