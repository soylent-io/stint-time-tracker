//! Inline client/project change: the names label of a history row or the
//! running entry turns into a searchable drop-down of "Client / Project";
//! picking saves at once, Escape or a click elsewhere rolls back.

use std::fmt;

use iced::advanced::widget::{Id, Operation, Tree, Widget, tree};
use iced::advanced::{Clipboard, Layout, Shell, layout, overlay, renderer};
use iced::widget::{button, combo_box, text_input};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Task, Theme, Vector, mouse};
use tt_core::model::{Catalog, EntryId, Rgb, TimeEntry};

use super::style::one_line;

/// Widget id of the open drop-down's input.
pub const EDITOR_ID: &str = "inline-names";

/// A project to pick, with its client's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectChoice {
    pub client: Option<String>,
    pub project: String,
}

impl fmt::Display for ProjectChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.client {
            Some(client) => write!(f, "{client} / {}", self.project),
            None => f.write_str(&self.project),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// Turn this entry's label into the drop-down.
    Open(EntryId),
    Pick(ProjectChoice),
    /// Escape or a click elsewhere: nothing is saved.
    Close,
}

/// The open drop-down, for one entry.
#[derive(Debug)]
pub struct InlineNames {
    pub id: EntryId,
    state: combo_box::State<ProjectChoice>,
}

/// The active projects as "Client / Project", sorted.
fn choices(catalog: &Catalog) -> Vec<ProjectChoice> {
    let mut all: Vec<ProjectChoice> = catalog
        .projects
        .iter()
        .filter(|p| !p.archived)
        .map(|p| ProjectChoice {
            client: p
                .client_id
                .as_deref()
                .and_then(|id| catalog.client_name(id))
                .map(str::to_owned),
            project: p.name.clone(),
        })
        .collect();
    all.sort_by_cached_key(|c| c.to_string().to_lowercase());
    all
}

impl InlineNames {
    pub fn open(id: EntryId, catalog: &Catalog) -> Self {
        Self {
            id,
            state: combo_box::State::new(choices(catalog)),
        }
    }
}

/// `entry` with the picked project and its client; an activity that is
/// neither global nor of that project is cleared.
pub fn apply(entry: &TimeEntry, pick: &ProjectChoice, catalog: &Catalog) -> TimeEntry {
    // The rule the edit dialog uses when its project changes.
    let keeps_activity = entry.activity.as_deref().is_some_and(|name| {
        super::names::activity_names(catalog, Some(&pick.project))
            .iter()
            .any(|a| tt_core::model::same_name(a, name))
    });
    TimeEntry {
        client: pick.client.clone(),
        project: Some(pick.project.clone()),
        activity: entry.activity.clone().filter(|_| keeps_activity),
        ..entry.clone()
    }
}

/// The names label (on the project's `color`, cut to one line). With `open`
/// set it is a button that opens the drop-down; while `editing` is this
/// entry's, the drop-down itself.
pub fn view<'a, M: Clone + 'static>(
    names: &str,
    color: Option<Rgb>,
    size: f32,
    open: Option<EntryId>,
    editing: Option<&'a InlineNames>,
    wrap: impl Fn(Msg) -> M + 'static,
) -> Element<'a, M> {
    if let Some(editing) = editing.filter(|e| Some(e.id) == open) {
        let close = wrap(Msg::Close);
        return Element::new(WithFocus(
            combo_box(&editing.state, names, None, move |c| wrap(Msg::Pick(c)))
                .on_close(close)
                .size(size)
                .width(Length::Fill)
                .into(),
        ));
    }
    let label = one_line(names, color, size);
    match open {
        None => label,
        Some(id) => button(label)
            .padding(0)
            .style(button::text)
            .on_press(wrap(Msg::Open(id)))
            .into(),
    }
}

/// A combo box whose input can be focused by [`EDITOR_ID`]: iced 0.14's
/// `ComboBox` does not take part in widget operations, so this passes its
/// input's state (its first child) to them. Everything else is the combo
/// box itself, with its own tree.
struct WithFocus<'a, M>(Element<'a, M>);

type InputState = text_input::State<<Renderer as iced::advanced::text::Renderer>::Paragraph>;

impl<M> Widget<M, Theme, Renderer> for WithFocus<'_, M> {
    fn size(&self) -> Size<Length> {
        self.0.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.0.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.0.as_widget_mut().layout(tree, renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.0
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn tag(&self) -> tree::Tag {
        self.0.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.0.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.0.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.0.as_widget().diff(tree);
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(input) = tree
            .children
            .first_mut()
            .filter(|t| t.tag == tree::Tag::of::<InputState>())
        {
            let state = input.state.downcast_mut::<InputState>();
            operation.focusable(Some(&Id::new(EDITOR_ID)), layout.bounds(), state);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        self.0.as_widget_mut().update(
            tree, event, layout, cursor, renderer, clipboard, shell, viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.0
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        self.0
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation)
    }
}

/// Focuses the open drop-down's input, so typing filters at once.
pub fn focus<T: Send + 'static>() -> Task<T> {
    iced::widget::operation::focus(EDITOR_ID)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_test::core::widget::operation::focusable;
    use iced_test::runtime::user_interface::{Cache, UserInterface};

    #[derive(Debug, Clone, PartialEq)]
    enum Msg2 {
        Names(Msg),
    }

    #[test]
    fn focus_reaches_the_combo_box_input() {
        use iced::advanced::renderer::Headless;
        let catalog = Catalog {
            projects: vec![tt_core::model::Project {
                id: "p1".into(),
                name: "Website".into(),
                client_id: None,
                archived: false,
                color: None,
            }],
            ..Catalog::default()
        };
        let id = tt_core::model::EntryId::new();
        let editing = InlineNames::open(id, &catalog);
        let mut renderer =
            iced_test::futures::futures::executor::block_on(<Renderer as Headless>::new(
                iced::Font::with_name("Fira Sans"),
                iced::Pixels(16.0),
                None,
            ))
            .unwrap();
        let element = view(
            "Intranet",
            None,
            16.0,
            Some(id),
            Some(&editing),
            Msg2::Names,
        );
        let mut ui = UserInterface::build(
            element,
            Size::new(400.0, 300.0),
            Cache::default(),
            &mut renderer,
        );
        ui.operate(&renderer, &mut focusable::focus(Id::new(EDITOR_ID)));
        // Focused: typing filters and Enter picks without a click first.
        let events: Vec<Event> = iced_test::simulator::typewrite("web")
            .chain(iced_test::simulator::tap_key(
                iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter),
                None,
            ))
            .collect();
        let mut messages = Vec::new();
        ui.update(
            &events,
            mouse::Cursor::Unavailable,
            &mut renderer,
            &mut iced::advanced::clipboard::Null,
            &mut messages,
        );
        assert!(
            messages.contains(&Msg2::Names(Msg::Pick(ProjectChoice {
                client: None,
                project: "Website".into(),
            }))),
            "{messages:?}"
        );
    }

    #[test]
    fn apply_sets_client_and_clears_a_foreign_activity() {
        use tt_core::model::{Activity, Project};
        let project = |id: &str, name: &str| Project {
            id: id.into(),
            name: name.into(),
            client_id: None,
            archived: false,
            color: None,
        };
        let activity = |name: &str, project: Option<&str>| Activity {
            id: name.into(),
            name: name.into(),
            project_id: project.map(Into::into),
            archived: false,
        };
        let catalog = Catalog {
            projects: vec![project("p1", "Website"), project("p2", "Intranet")],
            activities: vec![activity("Review", Some("p2")), activity("Meeting", None)],
            ..Catalog::default()
        };
        let choices = choices(&catalog);
        let website = choices.iter().find(|c| c.project == "Website").unwrap();
        assert_eq!(
            website.to_string(),
            "Website",
            "no client: the project alone"
        );
        let mut e = TimeEntry::started(jiff::Timestamp::UNIX_EPOCH);
        e.project = Some("Intranet".into());
        e.client = Some("Old".into());
        e.activity = Some("Review".into());
        let moved = apply(&e, website, &catalog);
        assert_eq!((moved.client, moved.activity), (None, None));
        e.activity = Some("meeting".into());
        assert_eq!(
            apply(&e, website, &catalog).activity.as_deref(),
            Some("meeting"),
            "a global activity stays"
        );
    }
}
