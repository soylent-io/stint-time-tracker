//! Mobile: one window. Settings, About and Welcome are screens over the main
//! screen, and Back closes the topmost thing that is open.

use iced::Element;
use iced::widget::{Widget as _, stack};

use super::{App, Effect, Message, Owner, WindowKind};
use crate::ui;
use crate::ui::connect::{self, Step};

impl App {
    /// Puts `kind` on top.
    pub(super) fn open_screen(&mut self, kind: WindowKind) {
        self.screens.retain(|k| *k != kind);
        self.screens.push(kind);
    }

    /// Leaves the screen, if it is open.
    pub(super) fn close_screen(&mut self, kind: WindowKind) -> Vec<Effect> {
        let Some(at) = self.screens.iter().position(|k| *k == kind) else {
            return vec![];
        };
        self.screens.remove(at);
        self.leave(kind)
    }

    /// Back to the main screen.
    pub(super) fn close_screens(&mut self) -> Vec<Effect> {
        let mut effects = vec![];
        while let Some(kind) = self.screens.pop() {
            effects.extend(self.leave(kind));
        }
        effects
    }

    /// Android's Back: closes one layer, or leaves the app.
    pub(super) fn back(&mut self) -> Vec<Effect> {
        match self.close_topmost() {
            Some(message) => self.handle(message),
            None => vec![Effect::MoveToBack],
        }
    }

    /// The message that closes the topmost dialog, editor, Start view or
    /// screen; `None` on the main screen with nothing open.
    fn close_topmost(&self) -> Option<Message> {
        match self.screens.last() {
            None => self.close_in_main(),
            Some(WindowKind::Settings) => Some(self.close_in_settings()),
            Some(WindowKind::Welcome) if self.welcome_flow.step != Step::Choose => {
                Some(Message::Connect(Owner::Welcome, connect::Msg::Back))
            }
            Some(kind) => Some(Message::CloseKind(*kind)),
        }
    }

    fn close_in_main(&self) -> Option<Message> {
        use ui::{running_entry, start_form};
        if self.confirm_delete.is_some() {
            Some(Message::ConfirmDelete(false))
        } else if self.core_state.catch_up.is_some() {
            Some(Message::DismissCatchUp)
        } else if let Some(edit) = &self.inline {
            Some(edit.cancel(Message::Inline))
        } else if self.start_open {
            // Its open value first.
            Some(Message::StartForm(start_form::Msg::Escape(
                self.start_form.serial(),
            )))
        } else if self.running_view.stop_at.is_some() {
            Some(Message::Running(running_entry::Msg::StopAt(false)))
        } else {
            None
        }
    }

    fn close_in_settings(&self) -> Message {
        if self.settings_flow.is_some() {
            Message::CancelConnect
        } else if let Some(msg) = self.local_catalog.close_topmost() {
            Message::LocalCatalog(msg)
        } else if self.confirm_remove.is_some() {
            Message::AskRemove(None)
        } else {
            Message::CloseKind(WindowKind::Settings)
        }
    }

    /// The main screen with the open screens over it. All stay in the widget
    /// tree, so each keeps its scroll position; only the top one is drawn.
    pub(super) fn view_screens(&self) -> Element<'_, Message> {
        use ui::inline_edit::{layer, on_back};
        let above = self.screens.len();
        let main = layer(self.view_kind(WindowKind::Main), above > 0);
        let mut layers = stack![main]
            .width(iced::Length::Fill)
            .height(iced::Length::Fill);
        for (i, &kind) in self.screens.iter().enumerate() {
            let content = self.view_kind(kind);
            let screen = ui::screen(kind.name(), Message::CloseKind(kind), content);
            layers = layers.push(layer(screen, i + 1 < above));
        }
        on_back(layers.boxed(), Message::Back)
    }
}
