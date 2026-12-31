//! A screen arranged for its size, whose focused field keeps the focus when
//! the arrangement changes (a phone is turned).

use iced::advanced::widget::operation::{Focusable, Operation};
use iced::advanced::widget::{Id, Tree};
use iced::advanced::{Layout, Shell, Widget, layout, overlay, renderer};

use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, mouse};

/// Like [`iced::widget::responsive`]. Between sizes with a different `kind`
/// the widgets differ, so iced builds new ones without a focus, which would
/// also close the on-screen keyboard: the field with the same id gets it.
pub struct Adaptive<'a, M, K> {
    kind: fn(Size) -> K,
    view: Box<dyn Fn(Size) -> Element<'a, M> + 'a>,
    /// Built by [`Widget::layout`].
    content: Option<Element<'a, M>>,
}

pub fn adaptive<'a, M, K: PartialEq>(
    kind: fn(Size) -> K,
    view: impl Fn(Size) -> Element<'a, M> + 'a,
) -> Adaptive<'a, M, K> {
    Adaptive {
        kind,
        view: Box::new(view),
        content: None,
    }
}

impl<M, K: PartialEq> Adaptive<'_, M, K> {
    /// The focused field, before the content changes from `size`.
    fn focused(&mut self, tree: &mut Tree, size: Size, renderer: &Renderer) -> Option<Id> {
        struct Focused(Option<Id>);

        impl Operation for Focused {
            fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
                operate(self);
            }

            fn focusable(&mut self, id: Option<&Id>, _: Rectangle, state: &mut dyn Focusable) {
                if state.is_focused() {
                    self.0 = id.cloned();
                }
            }
        }

        if tree.children.is_empty() {
            return None;
        }
        if self.content.is_none() {
            self.content = Some((self.view)(size));
            tree.diff_children(std::slice::from_mut(&mut self.content));
        }
        let mut focused = Focused(None);
        self.operate_all(tree, size, renderer, &mut focused);
        focused.0
    }

    fn operate_all(
        &mut self,
        tree: &mut Tree,
        size: Size,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let viewport = Rectangle::with_size(size);
        self.operate(tree, Layout::new(size), &viewport, renderer, operation);
    }
}

impl<M, K> iced::advanced::widget::Meta for Adaptive<'_, M, K> {}

impl<M, K: PartialEq> Widget<M, Theme, Renderer> for Adaptive<'_, M, K> {
    fn diff(&mut self, _: &mut Tree) {
        // In `layout`, which knows the size.
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) {
        let (before, size) = (tree.size, limits.bounds());
        let focused = if (self.kind)(before) == (self.kind)(size) {
            None
        } else {
            self.focused(tree, before, renderer)
        };
        self.content = Some((self.view)(size));
        tree.diff_children(std::slice::from_mut(&mut self.content));
        self.content
            .layout(&mut tree.children[0], renderer, &limits.loose());
        tree.size = size;
        if let Some(id) = focused {
            self.operate_all(tree, size, renderer, &mut super::focus_at_end(id));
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
        let (layout, tree) = layout.iter_mut(&mut tree.children).next().unwrap();
        self.content
            .update(tree, event, layout, cursor, renderer, shell, viewport);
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
        let (layout, tree) = layout.iter(&tree.children).next().unwrap();
        self.content
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let (layout, tree) = layout.iter(&tree.children).next().unwrap();
        self.content
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        let (layout, tree) = layout.iter_mut(&mut tree.children).next().unwrap();
        self.content
            .operate(tree, layout, viewport, renderer, operation);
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
        let (layout, tree) = layout.iter_mut(&mut tree.children).next().unwrap();
        self.content
            .overlay(tree, layout, renderer, viewport, translation, window)
    }
}
