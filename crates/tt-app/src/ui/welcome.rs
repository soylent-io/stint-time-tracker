//! First-run welcome dialog: connect a provider or continue without an account.

use iced::widget::{Column, button, column, container, scrollable};
use iced::{Element, Length};
use tt_core::registry::ProviderInfo;

use super::connect::{self, Flow, Step};
use super::style::{STYLE, body, title};
use crate::app::{Message, Owner};

pub const CONTINUE_LOCAL: &str = "Continue without an account";

fn wrap(msg: connect::Msg) -> Message {
    Message::Connect(Owner::Welcome, msg)
}

pub fn window<'a>(flow: &'a Flow, providers: &'a [ProviderInfo]) -> Element<'a, Message> {
    let content: Element<'a, Message> = if flow.step == Step::Choose {
        column![
            title("Welcome to Stint"),
            body("Connect the service you track time with, or keep your entries on this computer. You can change this later in Settings."),
            Column::with_children(connect::choices(providers, wrap)).spacing(STYLE.spacing),
            button(body(CONTINUE_LOCAL)).on_press(Message::ContinueLocal),
        ]
        .spacing(STYLE.spacing)
        .into()
    } else {
        connect::view(flow, providers, wrap)
    };
    container(scrollable(container(content).padding(STYLE.padding)))
        .width(Length::Fill)
        .into()
}
