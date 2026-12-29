//! Settings → Local catalog: a client drop-down with Manage (rename or
//! delete the client; "Add new…" creates one), and the chosen client's
//! projects. A click on a project's name edits it in place (Enter saves,
//! Escape or a click elsewhere restores it); its bin icon deletes it after a
//! question; the last line adds one. Deleting asks with the number of time
//! entries, which core counts.

use iced::widget::Widget as _;
use iced::widget::{Column, button, column, container, row};
use iced::{Alignment, Element, Length};
use tt_core::local_only::{LocalEdit, LocalItem};
use tt_core::model::Catalog;
use tt_core::worker::{Command, EntryCount};

use super::icons::{self, Icon};
use super::inline_edit::{self, Dismissal};
use super::style::{
    self, STYLE, body, body_button, dialog_button, dialog_buttons, drop_down, labeled, small, title,
};

/// Widget ids, for focus and tests.
pub const NAME_ID: &str = "local-client-name";
pub const PROJECT_ID: &str = "local-project-name";
pub const NEW_PROJECT_ID: &str = "local-new-project";
pub const MANAGE_ID: &str = "local-manage";
pub const NO_CLIENT: &str = "No client";

/// An entry of the client drop-down.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientChoice {
    Client {
        id: String,
        name: String,
    },
    /// Projects without a client (offered only when there are some).
    NoClient,
    AddNew,
}

impl std::fmt::Display for ClientChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Client { name, .. } => name,
            Self::NoClient => NO_CLIENT,
            Self::AddNew => super::settings::ADD_NEW,
        })
    }
}

impl ClientChoice {
    fn id(&self) -> Option<&str> {
        match self {
            Self::Client { id, .. } => Some(id),
            _ => None,
        }
    }

    fn name(&self) -> Option<&str> {
        match self {
            Self::Client { name, .. } => Some(name),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Choose(ClientChoice),
    /// Open the dialog for the chosen client.
    Manage,
    /// The dialog's name.
    ClientName(String),
    /// Enter or Save / Add in the dialog.
    SaveClient,
    DeleteClient,
    /// The answer to the client's delete question.
    ConfirmDeleteClient(bool),
    /// Cancel in the dialog.
    CloseDialog,
    /// Edit the name of the project with this id.
    EditProject(String),
    ProjectName(String),
    /// Enter in the edited name.
    AcceptProject,
    /// Escape or a click elsewhere, for the editor with this serial.
    CancelProject(u64),
    DeleteProject(String),
    ConfirmDeleteProject(bool),
    NewProject(String),
    AddProject,
}

/// What the app does after a message.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Stay,
    Focus(&'static str),
    Send(Box<Command>),
}

/// The section's state while Settings is open.
#[derive(Debug, Default)]
pub struct LocalCatalog {
    /// The chosen entry of the drop-down; unset: the first.
    client: Option<ClientChoice>,
    /// The name of a client just added: chosen once it appears.
    added: Option<String>,
    dialog: Option<ClientDialog>,
    editing: Option<Editing>,
    new_project: String,
    /// The project the delete question is about.
    confirm_project: Option<String>,
    /// The (client, project) the open delete question counts entries of.
    asked: (Option<String>, Option<String>),
    /// Time entries counted for it.
    entries: Option<usize>,
    /// Grows with every opened editor.
    serial: u64,
}

/// The Manage / Add new dialog.
#[derive(Debug)]
struct ClientDialog {
    /// `None`: a new client.
    id: Option<String>,
    name: String,
    confirm_delete: bool,
}

#[derive(Debug)]
struct Editing {
    id: String,
    name: String,
    dismissal: Dismissal,
}

/// The clients by name, "No client" when projects have none, "Add new…".
fn choices(catalog: &Catalog) -> Vec<ClientChoice> {
    let mut clients: Vec<ClientChoice> = catalog
        .clients
        .iter()
        .map(|c| ClientChoice::Client {
            id: c.id.clone(),
            name: c.name.clone(),
        })
        .collect();
    clients.sort_by_cached_key(|c| c.to_string().to_lowercase());
    let has_client = |id: &str| catalog.clients.iter().any(|c| c.id == id);
    if catalog
        .projects
        .iter()
        .any(|p| !p.client_id.as_deref().is_some_and(has_client))
    {
        clients.push(ClientChoice::NoClient);
    }
    clients.push(ClientChoice::AddNew);
    clients
}

/// The projects of `client` (`None`: without an existing client) by name,
/// as (id, name).
fn projects<'a>(catalog: &'a Catalog, client: Option<&str>) -> Vec<(&'a str, &'a str)> {
    let has_client = |id: &str| catalog.clients.iter().any(|c| c.id == id);
    let mut list: Vec<(&str, &str)> = catalog
        .projects
        .iter()
        .filter(|p| match client {
            Some(id) => p.client_id.as_deref() == Some(id),
            None => !p.client_id.as_deref().is_some_and(has_client),
        })
        .map(|p| (p.id.as_str(), p.name.as_str()))
        .collect();
    list.sort_by_cached_key(|(_, name)| name.to_lowercase());
    list
}

fn send(command: Command) -> Outcome {
    Outcome::Send(Box::new(command))
}

fn edit(edit: LocalEdit) -> Outcome {
    send(Command::EditLocalCatalog(edit))
}

impl LocalCatalog {
    /// The chosen entry of the drop-down: the remembered one while it
    /// exists, else the first client (or "No client").
    pub fn chosen(&self, catalog: &Catalog) -> Option<ClientChoice> {
        let choices = choices(catalog);
        // By id: a renamed client stays chosen.
        let remembered = self.client.as_ref().and_then(|client| {
            choices
                .iter()
                .find(|c| c.id() == client.id() && (c.id().is_some() || c == &client))
        });
        remembered
            .or_else(|| choices.first().filter(|c| **c != ClientChoice::AddNew))
            .cloned()
    }

    /// After a new catalog arrived: chooses a client just added.
    pub fn catalog_changed(&mut self, catalog: &Catalog) {
        if let Some(name) = &self.added
            && let Some(c) = catalog
                .clients
                .iter()
                .find(|c| c.name.to_lowercase() == name.to_lowercase())
        {
            self.client = Some(ClientChoice::Client {
                id: c.id.clone(),
                name: c.name.clone(),
            });
            self.added = None;
        }
    }

    /// Core counted `count` entries with `client` / `project`: shown when
    /// the open delete question asked for them.
    pub fn counted(&mut self, counted: EntryCount) {
        if self.asked == (counted.client, counted.project) {
            self.entries = Some(counted.count);
        }
    }

    /// The question asks core for the entries with `client` / `project`.
    fn count(&mut self, client: Option<&str>, project: Option<&str>) -> Outcome {
        self.entries = None;
        self.asked = (client.map(str::to_owned), project.map(str::to_owned));
        send(Command::CountEntries {
            client: self.asked.0.clone(),
            project: self.asked.1.clone(),
        })
    }

    pub fn update(&mut self, msg: Msg, catalog: &Catalog) -> Outcome {
        let chosen = self.chosen(catalog);
        match msg {
            Msg::Choose(ClientChoice::AddNew) => {
                self.dialog = Some(ClientDialog {
                    id: None,
                    name: String::new(),
                    confirm_delete: false,
                });
                Outcome::Focus(NAME_ID)
            }
            Msg::Choose(choice) => {
                self.client = Some(choice);
                self.editing = None;
                Outcome::Stay
            }
            Msg::Manage => {
                let Some(ClientChoice::Client { id, name }) = chosen else {
                    return Outcome::Stay;
                };
                self.dialog = Some(ClientDialog {
                    id: Some(id),
                    name,
                    confirm_delete: false,
                });
                Outcome::Focus(NAME_ID)
            }
            Msg::ClientName(name) => {
                if let Some(d) = &mut self.dialog {
                    d.name = name;
                }
                Outcome::Stay
            }
            // Enter in an empty name: Add / Save are off too.
            Msg::SaveClient
                if self
                    .dialog
                    .as_ref()
                    .is_some_and(|d| d.name.trim().is_empty()) =>
            {
                Outcome::Stay
            }
            Msg::SaveClient => match self.dialog.take() {
                Some(ClientDialog { id: None, name, .. }) => {
                    self.added = Some(name.trim().to_owned());
                    edit(LocalEdit::AddClient { name })
                }
                Some(ClientDialog {
                    id: Some(id), name, ..
                }) if chosen.as_ref().and_then(ClientChoice::name) != Some(name.trim()) => {
                    edit(LocalEdit::Rename {
                        item: LocalItem::Client,
                        id,
                        name,
                    })
                }
                _ => Outcome::Stay,
            },
            Msg::DeleteClient => {
                if let Some(d) = &mut self.dialog {
                    d.confirm_delete = true;
                }
                self.count(chosen.as_ref().and_then(ClientChoice::name), None)
            }
            Msg::ConfirmDeleteClient(yes) => {
                let Some(d) = &mut self.dialog else {
                    return Outcome::Stay;
                };
                if !yes {
                    d.confirm_delete = false;
                    return Outcome::Stay;
                }
                let id = d.id.take();
                self.dialog = None;
                self.client = None;
                match id {
                    Some(id) => edit(LocalEdit::Delete {
                        item: LocalItem::Client,
                        id,
                    }),
                    None => Outcome::Stay,
                }
            }
            Msg::CloseDialog => {
                self.dialog = None;
                Outcome::Stay
            }
            project => self.update_project(project, catalog, chosen.as_ref()),
        }
    }

    /// The messages about the chosen client's projects.
    fn update_project(
        &mut self,
        msg: Msg,
        catalog: &Catalog,
        chosen: Option<&ClientChoice>,
    ) -> Outcome {
        let client_id = chosen.and_then(|c| c.id().map(str::to_owned));
        match msg {
            Msg::EditProject(id) => {
                let Some((_, name)) = projects(catalog, client_id.as_deref())
                    .into_iter()
                    .find(|(i, _)| *i == id)
                else {
                    return Outcome::Stay;
                };
                self.serial += 1;
                self.editing = Some(Editing {
                    name: name.to_owned(),
                    id,
                    dismissal: Dismissal::new(self.serial),
                });
                Outcome::Focus(PROJECT_ID)
            }
            Msg::ProjectName(name) => {
                if let Some(e) = &mut self.editing {
                    e.name = name;
                }
                Outcome::Stay
            }
            Msg::AcceptProject => match self.editing.take() {
                // Core refuses an empty or taken name with a notice.
                Some(Editing { id, name, .. })
                    if catalog
                        .projects
                        .iter()
                        .any(|p| p.id == id && p.name != name.trim()) =>
                {
                    edit(LocalEdit::Rename {
                        item: LocalItem::Project,
                        id,
                        name,
                    })
                }
                _ => Outcome::Stay,
            },
            Msg::CancelProject(serial) => {
                if self
                    .editing
                    .as_ref()
                    .is_some_and(|e| e.dismissal.serial == serial)
                {
                    self.editing = None;
                }
                Outcome::Stay
            }
            Msg::DeleteProject(id) => {
                self.editing = None;
                let name = catalog
                    .projects
                    .iter()
                    .find(|p| p.id == id)
                    .map(|p| p.name.clone());
                self.confirm_project = Some(id);
                self.count(chosen.and_then(ClientChoice::name), name.as_deref())
            }
            Msg::ConfirmDeleteProject(yes) => match self.confirm_project.take() {
                Some(id) if yes => edit(LocalEdit::Delete {
                    item: LocalItem::Project,
                    id,
                }),
                _ => Outcome::Stay,
            },
            Msg::NewProject(name) => {
                self.new_project = name;
                Outcome::Stay
            }
            Msg::AddProject => {
                let name = std::mem::take(&mut self.new_project);
                if name.trim().is_empty() || chosen.is_none() {
                    return Outcome::Stay;
                }
                edit(LocalEdit::AddProject { client_id, name })
            }
            _ => Outcome::Stay,
        }
    }

    /// The Settings section: the client line, then the chosen client's
    /// projects in the control column.
    pub fn section<'a, M: Clone + 'a>(
        &'a self,
        catalog: &'a Catalog,
        wrap: impl Fn(Msg) -> M + Copy + 'a,
    ) -> Element<'a, M> {
        let chosen = self.chosen(catalog);
        let manage = matches!(chosen, Some(ClientChoice::Client { .. })).then(|| wrap(Msg::Manage));
        let mut col = column![
            title("Local catalog"),
            labeled(
                "Client",
                row![
                    drop_down(choices(catalog), chosen.clone(), move |c| wrap(
                        Msg::Choose(c)
                    ))
                    .placeholder("Choose…"),
                    container(body_button("Manage").on_press_maybe(manage)).id(MANAGE_ID),
                ]
                .spacing(STYLE.spacing)
                .align_y(Alignment::Center),
            ),
        ]
        .spacing(STYLE.spacing);
        let Some(chosen) = chosen else {
            return col.boxed();
        };
        let list = projects(catalog, chosen.id());
        let mut rows: Column<iced::Element<'a, M>> =
            column![].spacing(style::LINE_GAP).width(Length::Fill);
        if list.is_empty() {
            rows = rows.push(small("No projects yet.").boxed());
        }
        for (id, name) in list {
            let value: Element<'a, M> = match self.editing.as_ref().filter(|e| e.id == id) {
                Some(e) => inline_edit::area(
                    column![
                        style::input("Project", &e.name, STYLE.text_size)
                            .id(PROJECT_ID)
                            .on_input(move |n| wrap(Msg::ProjectName(n)))
                            .on_submit(wrap(Msg::AcceptProject)),
                        inline_edit::touch_buttons(
                            Some(wrap(Msg::AcceptProject)),
                            wrap(Msg::CancelProject(e.dismissal.serial)),
                        ),
                    ]
                    .spacing(STYLE.spacing / 2.0),
                    Some(&e.dismissal),
                ),
                None => style::field(body(name.to_owned()))
                    .width(Length::Fill)
                    .on_press(wrap(Msg::EditProject(id.to_owned())))
                    .boxed(),
            };
            rows = rows.push(
                row![
                    value,
                    icons::line_button(
                        Icon::Delete,
                        "Delete",
                        delete_id(id),
                        wrap(Msg::DeleteProject(id.to_owned())),
                        None
                    ),
                ]
                .spacing(STYLE.spacing)
                .align_y(Alignment::Center)
                .boxed(),
            );
        }
        rows = rows.push(
            row![
                style::input("New project", &self.new_project, STYLE.text_size)
                    .id(NEW_PROJECT_ID)
                    .on_input(move |n| wrap(Msg::NewProject(n)))
                    .on_submit(wrap(Msg::AddProject)),
                body_button("Add project").on_press_maybe(
                    (!self.new_project.trim().is_empty()).then(|| wrap(Msg::AddProject))
                ),
            ]
            .spacing(STYLE.spacing)
            .align_y(Alignment::Center)
            .boxed(),
        );
        col = col.push(if style::is_touch() {
            column![body("Projects"), rows]
                .spacing(STYLE.spacing)
                .boxed()
        } else {
            row![body("Projects").width(style::label_width()), rows]
                .spacing(STYLE.spacing)
                .boxed()
        });
        col.boxed()
    }

    /// The open editor's click-away state, for the window's root.
    pub fn open_editor(&self) -> Option<&Dismissal> {
        self.editing.as_ref().map(|e| &e.dismissal)
    }

    /// The message that closes the topmost question, dialog (in
    /// [`Self::dialog`]'s order) or editor.
    pub fn close_topmost(&self) -> Option<Msg> {
        if self.confirm_project.is_some() {
            return Some(Msg::ConfirmDeleteProject(false));
        }
        if let Some(dialog) = &self.dialog {
            return Some(if dialog.confirm_delete {
                Msg::ConfirmDeleteClient(false)
            } else {
                Msg::CloseDialog
            });
        }
        self.open_editor().map(|d| Msg::CancelProject(d.serial))
    }

    /// The client dialog or the project's delete question, when open.
    pub fn dialog<'a, M: Clone + 'a>(
        &'a self,
        catalog: &'a Catalog,
        wrap: impl Fn(Msg) -> M + Copy + 'a,
    ) -> Option<Element<'a, M>> {
        if let Some(id) = &self.confirm_project {
            let name = catalog.projects.iter().find(|p| &p.id == id)?;
            return Some(question(
                format!("Delete project \"{}\"?", name.name),
                vec![self.entries_line()],
                wrap(Msg::ConfirmDeleteProject(true)),
                wrap(Msg::ConfirmDeleteProject(false)),
            ));
        }
        let d = self.dialog.as_ref()?;
        if d.confirm_delete {
            let count = projects(catalog, d.id.as_deref()).len();
            // The saved name, not an unsaved edit in the dialog.
            let client = catalog
                .clients
                .iter()
                .find(|c| Some(&c.id) == d.id.as_ref())?;
            return Some(question(
                format!("Delete client \"{}\"?", client.name),
                vec![
                    format!("Projects: {count} (deleted with it)"),
                    self.entries_line(),
                ],
                wrap(Msg::ConfirmDeleteClient(true)),
                wrap(Msg::ConfirmDeleteClient(false)),
            ));
        }
        let new = d.id.is_none();
        let save = (!d.name.trim().is_empty()).then(|| wrap(Msg::SaveClient));
        let mut buttons = vec![dialog_button("Cancel", Some(wrap(Msg::CloseDialog)))];
        if !new {
            buttons
                .push(dialog_button("Delete", Some(wrap(Msg::DeleteClient))).style(button::danger));
        }
        buttons.push(dialog_button(if new { "Add" } else { "Save" }, save));
        Some(
            style::dialog(
                column![
                    title(if new { "New client" } else { "Client" }),
                    labeled(
                        "Name",
                        style::input("Name", &d.name, STYLE.text_size)
                            .id(NAME_ID)
                            .on_input(move |n| wrap(Msg::ClientName(n)))
                            .on_submit(wrap(Msg::SaveClient)),
                    ),
                    dialog_buttons(buttons),
                ]
                .spacing(STYLE.spacing),
            )
            .boxed(),
        )
    }

    fn entries_line(&self) -> String {
        match self.entries {
            None => "Time entries: counting…".to_owned(),
            Some(n) => format!("Time entries: {n} (kept, with their names)"),
        }
    }
}

/// A delete question: Delete and Cancel.
fn question<'a, M: Clone + 'a>(
    text: String,
    details: Vec<String>,
    yes: M,
    no: M,
) -> Element<'a, M> {
    let mut col = column![body(text)].spacing(STYLE.spacing);
    for line in details {
        col = col.push(small(line).boxed());
    }
    style::dialog(col.push(dialog_buttons([
        dialog_button("Cancel", Some(no)),
        dialog_button("Delete", Some(yes)).style(button::danger),
    ])))
    .boxed()
}

/// Widget id of a project's delete icon, for tests.
pub fn delete_id(id: &str) -> iced::widget::Id {
    iced::widget::Id::from(format!("local-delete-{id}"))
}
