//! Client, project and activity selectors (idle prompt): recently used
//! first, projects filtered by client, the client filled in from the project.

use std::fmt;
use std::sync::Arc;

use iced::widget::Widget as _;
use iced::widget::{column, combo_box, row};
use iced::{Element, Length};
use tt_core::model::{Catalog, same_name};
use tt_core::timer::StartRequest;
use tt_core::worker::{AppState, Recent};

use super::style::{STYLE, small};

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
}

#[derive(Default)]
pub struct Names {
    pub client: Option<String>,
    pub project: Option<String>,
    pub activity: Option<String>,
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

/// Active activities a project allows: workspace-wide ones and its own.
pub fn allowed_activities<'c>(
    catalog: &'c Catalog,
    project_id: Option<&'c str>,
) -> impl Iterator<Item = &'c str> {
    catalog
        .activities
        .iter()
        .filter(move |a| {
            !a.archived && (a.project_id.is_none() || a.project_id.as_deref() == project_id)
        })
        .map(|a| a.name.as_str())
}

/// [`allowed_activities`] of the chosen project, by name.
pub fn activity_names(catalog: &Catalog, project: Option<&str>) -> Vec<String> {
    let project_id = project
        .and_then(|p| catalog.project_by_name(p))
        .map(|p| p.id.as_str());
    allowed_activities(catalog, project_id)
        .map(str::to_owned)
        .collect()
}

impl Names {
    /// Selectors showing these names.
    pub fn with(
        client: Option<String>,
        project: Option<String>,
        activity: Option<String>,
        core: &AppState,
    ) -> Self {
        let mut names = Self {
            client,
            project,
            activity,
            ..Self::default()
        };
        names.refresh(core);
        names
    }

    /// Rebuilds the options when the catalog or recent names changed.
    pub fn refresh(&mut self, core: &AppState) {
        let same = self
            .built_from
            .as_ref()
            .is_some_and(|(c, r)| Arc::ptr_eq(c, &core.catalog) && *r == core.recent);
        if same {
            return;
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

    pub fn update(&mut self, msg: Msg, core: &AppState) {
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
        }
    }

    /// A start request with these names, `description` trimmed.
    pub fn request(&self, description: &str, start: Option<jiff::Timestamp>) -> StartRequest {
        StartRequest {
            client: self.client.clone(),
            project: self.project.clone(),
            activity: self.activity.clone(),
            description: description.trim().to_owned(),
            start,
        }
    }

    /// Client and project selectors, plus activity when the provider has
    /// activities.
    pub fn view<'a, M: Clone + 'a>(
        &'a self,
        activities: bool,
        wrap: impl Fn(Msg) -> M + Copy + 'static,
    ) -> Element<'a, M> {
        let mut selectors = row![
            selector("Client", &self.clients, self.client.as_ref(), move |p| {
                wrap(Msg::Client(p))
            }),
            selector("Project", &self.projects, self.project.as_ref(), move |p| {
                wrap(Msg::Project(p))
            }),
        ]
        .spacing(STYLE.spacing);
        if activities {
            selectors = selectors.push(selector(
                "Activity",
                &self.activities,
                self.activity.as_ref(),
                move |p| wrap(Msg::Activity(p)),
            ));
        }
        selectors.boxed()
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
    .spacing(super::style::LINE_GAP)
    .width(Length::Fill)
    .boxed()
}

#[cfg(test)]
mod tests {
    use tt_core::model::{Activity, Client, Project};

    use super::*;

    fn catalog() -> Catalog {
        let project = |id: &str, name: &str, client: Option<&str>| Project {
            id: id.into(),
            name: name.into(),
            client_id: client.map(Into::into),
            archived: false,
            color: None,
        };
        let activity = |id: &str, name: &str, project: Option<&str>, archived| Activity {
            id: id.into(),
            name: name.into(),
            project_id: project.map(Into::into),
            archived,
        };
        Catalog {
            clients: vec![Client {
                id: "c-acme".into(),
                name: "Acme".into(),
                archived: false,
                color: None,
            }],
            projects: vec![
                project("p-web", "Website", Some("c-acme")),
                project("p-shop", "Shop", Some("c-acme")),
                project("p-int", "Internal", None),
            ],
            activities: vec![
                activity("a-dev", "Development", None, false),
                activity("a-qa", "QA", Some("p-shop"), false),
                activity("a-old", "Old", None, true),
            ],
            break_types: vec![],
        }
    }

    #[test]
    fn helpers() {
        let opts = ordered(
            &["Website".into(), "website ".into()],
            ["Shop".into(), "website".into(), "Internal".into()],
        );
        let names: Vec<String> = opts.iter().map(ToString::to_string).collect();
        assert_eq!(names, ["None", "Website", "Internal", "Shop"]);
        let c = catalog();
        assert_eq!(project_names(&c, Some("acme")), ["Website", "Shop"]);
        assert_eq!(client_of(&c, "Shop").as_deref(), Some("Acme"));
        assert_eq!(client_of(&c, "Internal"), None);
        assert_eq!(activity_names(&c, Some("Shop")), ["Development", "QA"]);
        assert_eq!(activity_names(&c, None), ["Development"]);
        assert_eq!(Pick(None).to_string(), "None");
    }
}
