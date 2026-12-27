//! Settings → Local catalog: client drop-down and dialog, projects.

use tt_core::local_only::{LocalEdit, LocalItem, add_local_item};
use tt_core::model::{Catalog, Project};

use super::*;
use crate::ui::local_catalog::{self as local, ClientChoice, Msg};

/// Clients Globex and Acme; Acme has Website and Shop; one project
/// without a client.
pub(super) fn catalog() -> Catalog {
    let mut c = Catalog::default();
    add_local_item(&mut c, LocalItem::Client, "Globex");
    add_local_item(&mut c, LocalItem::Client, "Acme");
    for (name, client) in [
        ("Website", Some("acme")),
        ("Shop", Some("acme")),
        ("Loose", None),
    ] {
        c.projects.push(Project {
            id: name.to_lowercase(),
            name: name.into(),
            client_id: client.map(Into::into),
            archived: false,
            color: None,
        });
    }
    c
}

/// Settings over Local with [`catalog`].
fn settings() -> (
    App,
    tempfile::TempDir,
    tokio::sync::mpsc::UnboundedReceiver<Command>,
    window::Id,
) {
    let (mut app, dir) = app();
    let rx = with_core(&mut app);
    app.settings.onboarding_done = true;
    core_state(
        &mut app,
        AppState {
            catalog: catalog().into(),
            ..state(vec![])
        },
    );
    let id = open_kind(&mut app, WindowKind::Settings);
    (app, dir, rx, id)
}

fn msg(app: &mut App, m: Msg) -> Vec<Effect> {
    app.update(Message::LocalCatalog(m))
}

fn acme() -> ClientChoice {
    ClientChoice::Client {
        id: "acme".into(),
        name: "Acme".into(),
    }
}

#[test]
fn client_line_and_its_projects() {
    let (mut app, _dir, _rx, id) = settings();
    // The first client by name is chosen: Acme, with its projects.
    let mut ui = iced_test::simulator(app.view(id));
    let client = ui.find("Client").unwrap().bounds();
    let manage = ui
        .find(iced::widget::Id::new(local::MANAGE_ID))
        .unwrap()
        .bounds();
    assert!(
        (manage.center_y() - client.center_y()).abs() < 1.0 && manage.x > client.x + 150.0,
        "Manage right of the drop-down: {manage:?}"
    );
    let website = ui.find("Website").unwrap().bounds();
    let projects = ui.find("Projects").unwrap().bounds();
    assert!(website.y > client.y && website.x >= projects.x + ui::style::label_width());
    assert!(ui.find("Loose").is_err(), "not Acme's");
    assert!(ui.find("Activities:").is_err(), "no activities");
    drop(ui);

    msg(&mut app, Msg::Choose(ClientChoice::NoClient));
    assert!(find(&app, id, "Loose") && !find(&app, id, "Website"));
    msg(&mut app, Msg::Choose(acme()));
    assert!(find(&app, id, "Website"));
}

#[test]
fn manage_renames_and_deletes_the_client() {
    let (mut app, _dir, mut rx, id) = settings();
    let effects = click(&mut app, id, "Manage");
    assert!(effects.contains(&Effect::Focus(local::NAME_ID)));
    dialog_row(
        &app,
        id,
        &["Cancel", "Delete", "Save"],
        dialog_right(WindowKind::Settings, 0.0),
    );
    msg(&mut app, Msg::ClientName("Acme Corp".into()));
    key_in(&mut app, id, local::NAME_ID, Named::Enter);
    assert_eq!(
        next_command(&mut rx),
        Command::EditLocalCatalog(LocalEdit::Rename {
            item: LocalItem::Client,
            id: "acme".into(),
            name: "Acme Corp".into(),
        })
    );
    assert!(!find(&app, id, "Save"), "closed");

    // Delete asks with the projects and the counted entries.
    click(&mut app, id, "Manage");
    // An unsaved edit of the name is not what the question names.
    msg(&mut app, Msg::ClientName("Unsaved".into()));
    click(&mut app, id, "Delete");
    assert_eq!(
        next_command(&mut rx),
        Command::CountEntries {
            client: Some("Acme".into()),
            project: None,
        }
    );
    app.update(Message::Core(CoreEvent::EntryCount(worker::EntryCount {
        client: Some("Acme".into()),
        project: None,
        count: 5,
    })));
    assert!(find(&app, id, "Delete client \"Acme\"?"));
    assert!(find(&app, id, "Projects: 2 (deleted with it)"));
    assert!(find(&app, id, "Time entries: 5 (kept, with their names)"));
    dialog_row(
        &app,
        id,
        &["Cancel", "Delete"],
        dialog_right(WindowKind::Settings, 0.0),
    );
    click(&mut app, id, "Delete");
    assert_eq!(
        next_command(&mut rx),
        Command::EditLocalCatalog(LocalEdit::Delete {
            item: LocalItem::Client,
            id: "acme".into(),
        })
    );
}

#[test]
fn add_new_creates_a_client_and_chooses_it() {
    let (mut app, _dir, mut rx, id) = settings();
    let effects = msg(&mut app, Msg::Choose(ClientChoice::AddNew));
    assert!(effects.contains(&Effect::Focus(local::NAME_ID)));
    assert!(find(&app, id, "New client"));
    // Enter without a name keeps the dialog and sends nothing.
    key_in(&mut app, id, local::NAME_ID, Named::Enter);
    assert!(find(&app, id, "New client"));
    assert_eq!(no_commands(&mut rx), 0);
    dialog_row(
        &app,
        id,
        &["Cancel", "Add"],
        dialog_right(WindowKind::Settings, 0.0),
    );
    msg(&mut app, Msg::ClientName("Initech".into()));
    click(&mut app, id, "Add");
    assert_eq!(
        next_command(&mut rx),
        Command::EditLocalCatalog(LocalEdit::AddClient {
            name: "Initech".into(),
        })
    );
    let mut c = catalog();
    add_local_item(&mut c, LocalItem::Client, "Initech");
    core_state(
        &mut app,
        AppState {
            catalog: c.into(),
            ..state(vec![])
        },
    );
    assert!(find(&app, id, "No projects yet."), "Initech is chosen");
}

#[test]
fn projects_are_edited_in_place_deleted_and_added() {
    let (mut app, _dir, mut rx, id) = settings();
    // Click to edit; Enter saves.
    let effects = click(&mut app, id, "Website");
    assert!(effects.contains(&Effect::Focus(local::PROJECT_ID)));
    msg(&mut app, Msg::ProjectName("Web".into()));
    key_in(&mut app, id, local::PROJECT_ID, Named::Enter);
    assert_eq!(
        next_command(&mut rx),
        Command::EditLocalCatalog(LocalEdit::Rename {
            item: LocalItem::Project,
            id: "website".into(),
            name: "Web".into(),
        })
    );

    // Escape restores.
    click(&mut app, id, "Shop");
    msg(&mut app, Msg::ProjectName("Other".into()));
    key_in(&mut app, id, local::PROJECT_ID, Named::Escape);
    assert!(find(&app, id, "Shop") && !find_id(&app, id, local::PROJECT_ID));
    assert_eq!(no_commands(&mut rx), 0);

    // Delete asks with the counted entries; Cancel keeps it.
    click(&mut app, id, local::delete_id("shop"));
    assert_eq!(
        next_command(&mut rx),
        Command::CountEntries {
            client: Some("Acme".into()),
            project: Some("Shop".into()),
        }
    );
    assert!(find(&app, id, "Delete project \"Shop\"?"));
    assert!(find(&app, id, "Time entries: counting…"));
    // A count for another question is not shown.
    app.update(Message::Core(CoreEvent::EntryCount(worker::EntryCount {
        client: Some("Acme".into()),
        project: Some("Website".into()),
        count: 9,
    })));
    assert!(find(&app, id, "Time entries: counting…"));
    app.update(Message::Core(CoreEvent::EntryCount(worker::EntryCount {
        client: Some("Acme".into()),
        project: Some("Shop".into()),
        count: 3,
    })));
    assert!(find(&app, id, "Time entries: 3 (kept, with their names)"));
    dialog_row(
        &app,
        id,
        &["Cancel", "Delete"],
        dialog_right(WindowKind::Settings, 0.0),
    );
    click(&mut app, id, "Cancel");
    assert_eq!(no_commands(&mut rx), 0);
    click(&mut app, id, local::delete_id("shop"));
    next_command(&mut rx);
    click(&mut app, id, "Delete");
    assert_eq!(
        next_command(&mut rx),
        Command::EditLocalCatalog(LocalEdit::Delete {
            item: LocalItem::Project,
            id: "shop".into(),
        })
    );

    // Add to the chosen client.
    msg(&mut app, Msg::NewProject("Docs".into()));
    key_in(&mut app, id, local::NEW_PROJECT_ID, Named::Enter);
    assert_eq!(
        next_command(&mut rx),
        Command::EditLocalCatalog(LocalEdit::AddProject {
            client_id: Some("acme".into()),
            name: "Docs".into(),
        })
    );
}
