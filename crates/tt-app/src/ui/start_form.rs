//! Start form: client, project (filtered by client), activity (when the
//! provider has activities), start time (now or a custom time), description.
//! Validation uses the core rules (`tt_core::timer::check_start`), so the form
//! and core agree.

use std::fmt;
use std::sync::Arc;

use iced::widget::{Column, button, column, combo_box, row, text_input};
use iced::{Alignment, Element, Length};
use jiff::Timestamp;
use tt_core::model::{Catalog, same_name};
use tt_core::timer::{self, StartRequest, TimeError};
use tt_core::worker::{AppState, Command, Recent};

use super::TimeFormat;
use super::style::{STYLE, body, small};
use super::time_input::{self, TimeInput};

/// A selector choice: a name or "None".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick(pub Option<String>);

impl fmt::Display for Pick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.as_deref().unwrap_or("None"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Client(Pick),
    Project(Pick),
    Activity(Pick),
    Description(String),
    /// Use a custom start time (`true`) or now.
    CustomTime(bool),
    Time(time_input::Msg),
    Start,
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
    pub client: Option<String>,
    pub project: Option<String>,
    pub activity: Option<String>,
    pub description: String,
    /// `None` = start now.
    pub custom: Option<TimeInput>,
    clients: combo_box::State<Pick>,
    projects: combo_box::State<Pick>,
    activities: combo_box::State<Pick>,
    /// Catalog and recent names the options were built from.
    built_from: Option<(Arc<Catalog>, Recent)>,
}

/// "None", then `recent` (in order), then the rest alphabetically; names are
/// compared ignoring case.
pub fn ordered(recent: &[String], all: impl IntoIterator<Item = String>) -> Vec<Pick> {
    let mut first: Vec<&String> = Vec::new();
    for r in recent {
        if !first.iter().any(|f| same_name(f, r)) {
            first.push(r);
        }
    }
    let mut rest: Vec<String> = all
        .into_iter()
        .filter(|n| !recent.iter().any(|r| same_name(r, n)))
        .collect();
    rest.sort_by_cached_key(|n| n.trim().to_lowercase());
    rest.dedup_by(|a, b| same_name(a, b));
    std::iter::once(Pick(None))
        .chain(
            first
                .into_iter()
                .chain(&rest)
                .map(|n| Pick(Some(n.clone()))),
        )
        .collect()
}

/// Project names for the chosen client (all without one).
pub fn project_names(catalog: &Catalog, client: Option<&str>) -> Vec<String> {
    let client_id = client.map(|c| catalog.client_by_name(c).map(|x| x.id.as_str()));
    catalog
        .projects
        .iter()
        .filter(|p| match client_id {
            None => true,
            Some(id) => id.is_some() && p.client_id.as_deref() == id,
        })
        .map(|p| p.name.clone())
        .collect()
}

/// The client a project belongs to, by name.
pub fn client_of(catalog: &Catalog, project: &str) -> Option<String> {
    let client_id = catalog.project_by_name(project)?.client_id.as_deref()?;
    catalog.client_name(client_id).map(str::to_owned)
}

/// Activity names for the chosen project: workspace-wide ones plus the
/// project's own.
pub fn activity_names(catalog: &Catalog, project: Option<&str>) -> Vec<String> {
    let project_id = project
        .and_then(|p| catalog.project_by_name(p))
        .map(|p| p.id.as_str());
    catalog
        .activities
        .iter()
        .filter(|a| {
            a.project_id.is_none()
                || (project_id.is_some() && a.project_id.as_deref() == project_id)
        })
        .map(|a| a.name.clone())
        .collect()
}

impl StartForm {
    /// Rebuilds the selector options when the catalog or recent names changed;
    /// on the first state, applies the last used project.
    pub fn refresh(&mut self, core: &AppState) {
        let same = self
            .built_from
            .as_ref()
            .is_some_and(|(c, r)| Arc::ptr_eq(c, &core.catalog) && *r == core.recent);
        if same {
            return;
        }
        if self.built_from.is_none() {
            self.project = core.recent.projects.first().cloned();
            self.client = self
                .project
                .as_deref()
                .and_then(|p| client_of(&core.catalog, p));
        }
        self.built_from = Some((core.catalog.clone(), core.recent.clone()));
        self.clients = combo_box::State::new(ordered(
            &core.recent.clients,
            core.catalog.clients.iter().map(|x| x.name.clone()),
        ));
        self.rebuild_projects(core);
    }

    /// Projects follow the client; activities follow the project.
    fn rebuild_projects(&mut self, core: &AppState) {
        let allowed = project_names(&core.catalog, self.client.as_deref());
        let recent: Vec<String> = core
            .recent
            .projects
            .iter()
            .filter(|p| self.client.is_none() || allowed.iter().any(|a| same_name(a, p)))
            .cloned()
            .collect();
        self.projects = combo_box::State::new(ordered(&recent, allowed));
        self.activities = combo_box::State::new(ordered(
            &core.recent.activities,
            activity_names(&core.catalog, self.project.as_deref()),
        ));
    }

    fn request(&self, start: Option<Timestamp>) -> StartRequest {
        StartRequest {
            client: self.client.clone(),
            project: self.project.clone(),
            activity: self.activity.clone(),
            description: self.description.trim().to_owned(),
            start,
        }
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
            &self.request(start),
            start.unwrap_or(now),
            now,
            running,
            core.last_end,
            &core.capabilities,
            &core.provider_name,
        )
    }

    /// The start command; the form keeps client and project (now the last used).
    fn start(&mut self, start: Option<Timestamp>) -> Command {
        let request = self.request(start);
        self.description.clear();
        self.activity = None;
        self.custom = None;
        Command::Start {
            request,
            mode: None,
        }
    }

    pub fn update(&mut self, msg: Msg, core: &AppState, now: Timestamp) -> Option<Command> {
        match msg {
            Msg::Client(Pick(c)) => {
                self.client = c;
                // A project of another client no longer fits.
                let allowed = project_names(&core.catalog, self.client.as_deref());
                if self
                    .project
                    .as_ref()
                    .is_some_and(|p| !allowed.iter().any(|a| same_name(a, p)))
                {
                    self.project = None;
                }
                self.rebuild_projects(core);
            }
            Msg::Project(Pick(p)) => {
                if let Some(client) = p.as_deref().and_then(|p| client_of(&core.catalog, p)) {
                    self.client = Some(client);
                }
                self.project = p;
                self.rebuild_projects(core);
            }
            Msg::Activity(Pick(a)) => self.activity = a,
            Msg::Description(d) => self.description = d,
            Msg::CustomTime(on) => time_input::toggle(&mut self.custom, on, now),
            Msg::Time(m) => time_input::edit(&mut self.custom, m),
            Msg::Start => {
                let start = self.check(core, now).ok()?;
                return Some(self.start(start));
            }
            Msg::StartAtPreviousEnd => {
                // Exactly at the end: the time fields have only minutes.
                if let Err(Problem::Time(TimeError::Overlap { previous_end })) =
                    self.check(core, now)
                {
                    self.check_at(Some(previous_end), core, now).ok()?;
                    return Some(self.start(Some(previous_end)));
                }
            }
        }
        None
    }
}

fn selector<'a, M: Clone + 'a>(
    label: &'static str,
    state: &'a combo_box::State<Pick>,
    value: Option<&String>,
    on_pick: impl Fn(Pick) -> M + 'static,
) -> Element<'a, M> {
    // Nothing chosen shows the placeholder.
    let selected = value.map(|n| Pick(Some(n.clone())));
    column![
        small(label),
        combo_box(state, "None", selected.as_ref(), on_pick).size(STYLE.text_size)
    ]
    .spacing(2)
    .width(Length::Fill)
    .into()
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

pub fn view<'a, M: Clone + 'a>(
    form: &'a StartForm,
    core: &'a AppState,
    now: Timestamp,
    time: TimeFormat,
    wrap: impl Fn(Msg) -> M + Copy + 'static,
) -> Element<'a, M> {
    let mut selectors = row![
        selector(
            "Client",
            &form.clients,
            form.client.as_ref(),
            move |p| wrap(Msg::Client(p))
        ),
        selector("Project", &form.projects, form.project.as_ref(), move |p| {
            wrap(Msg::Project(p))
        }),
    ]
    .spacing(STYLE.spacing);
    if core.capabilities.activities {
        selectors = selectors.push(selector(
            "Activity",
            &form.activities,
            form.activity.as_ref(),
            move |p| wrap(Msg::Activity(p)),
        ));
    }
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
                    button(body("Cancel")).on_press(wrap(Msg::CustomTime(false))),
                ]
                .spacing(STYLE.spacing),
            )
            .into()
        }
        Err(problem) => col
            .push(small(problem.to_string()))
            .push(button(body("Start")))
            .into(),
        Ok(_) => col
            .push(button(body("Start")).on_press(wrap(Msg::Start)))
            .into(),
    }
}

#[cfg(test)]
mod tests {
    use tt_core::model::{Activity, Client, Project};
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
                },
                Client {
                    id: "c-globex".into(),
                    name: "Globex".into(),
                    archived: false,
                },
            ],
            projects: vec![
                Project {
                    id: "p-web".into(),
                    name: "Website".into(),
                    client_id: Some("c-acme".into()),
                    archived: false,
                },
                Project {
                    id: "p-shop".into(),
                    name: "Shop".into(),
                    client_id: Some("c-acme".into()),
                    archived: false,
                },
                Project {
                    id: "p-ops".into(),
                    name: "Ops".into(),
                    client_id: Some("c-globex".into()),
                    archived: false,
                },
                Project {
                    id: "p-int".into(),
                    name: "Internal".into(),
                    client_id: None,
                    archived: false,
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
        form.update(Msg::Project(Pick(Some("Ops".into()))), &core, at(10, 0));
        assert_eq!(form.client.as_deref(), Some("Globex"));
        // Choosing another client drops a project that does not belong to it.
        form.update(Msg::Client(Pick(Some("Acme".into()))), &core, at(10, 0));
        assert_eq!(form.project, None);
        let offered: Vec<String> = form
            .projects
            .options()
            .iter()
            .map(ToString::to_string)
            .collect();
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
        form.update(Msg::Project(Pick(Some("Website".into()))), &core, at(10, 0));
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
            form.project.as_deref(),
            Some("Website"),
            "project kept: it is the last used"
        );
    }

    #[test]
    fn last_used_project_is_the_first_default() {
        let mut core = state();
        let mut form = StartForm::default();
        form.refresh(&core);
        assert_eq!(form.project, None, "empty history: none");
        core.recent = Recent {
            projects: vec!["Website".into(), "Ops".into()],
            ..Recent::default()
        };
        let mut form = StartForm::default();
        form.refresh(&core);
        assert_eq!(
            (form.project.as_deref(), form.client.as_deref()),
            (Some("Website"), Some("Acme"))
        );
        let first: Vec<String> = form
            .projects
            .options()
            .iter()
            .take(3)
            .map(ToString::to_string)
            .collect();
        assert_eq!(first, ["None", "Website", "Shop"]);
    }

    #[test]
    fn unchanged_state_keeps_the_options() {
        let core = state();
        let mut form = StartForm::default();
        form.refresh(&core);
        form.update(Msg::Client(Pick(Some("Acme".into()))), &core, at(10, 0));
        // Another snapshot with the same catalog and history (e.g. a status change).
        form.refresh(&AppState {
            pings: 5,
            ..core.clone()
        });
        let offered: Vec<String> = form
            .projects
            .options()
            .iter()
            .map(ToString::to_string)
            .collect();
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
            Msg::Project(Pick(Some("Internal".into()))),
            &core,
            at(10, 0),
        );
        let mut ui =
            iced_test::simulator(view(&form, &core, at(10, 0), TimeFormat::default(), |m| m));
        ui.click("Description").unwrap();
        ui.typewrite("planning");
        let msgs: Vec<Msg> = ui.into_messages().collect();
        for m in msgs {
            form.update(m, &core, at(10, 0));
        }
        let mut ui =
            iced_test::simulator(view(&form, &core, at(10, 0), TimeFormat::default(), |m| m));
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
            iced_test::simulator(view(&form, &core, at(10, 0), TimeFormat::default(), |m| m))
                .find("Activity")
                .is_ok()
        );
        core.capabilities.activities = false;
        assert!(
            iced_test::simulator(view(&form, &core, at(10, 0), TimeFormat::default(), |m| m))
                .find("Activity")
                .is_err()
        );
    }
}
