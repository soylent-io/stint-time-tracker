//! First-run welcome dialog: connect a provider or continue without an account.

use iced::widget::Widget as _;
use iced::widget::{column, container, scrollable};
use iced::{Element, Length};
use tt_core::worker::AppState;

use super::connect::{self, Flow, Step};
use super::settings::{AccountChoice, account_selector};
use super::style::{self, STYLE, body, this_device, title};
use crate::app::{Message, Owner};

fn wrap(msg: connect::Msg) -> Message {
    Message::Connect(Owner::Welcome, msg)
}

/// The account selector ("Local" continues without an account, "Add
/// new…" shows the provider drop-down), then the connect steps.
pub fn window<'a>(flow: &'a Flow, adding: bool, core: &'a AppState) -> Element<'a, Message> {
    let providers = &core.providers;
    let content: Element<'a, Message> = if flow.step == Step::Choose {
        column![
            title("Welcome to Stint"),
            body(format!(
                "Connect the service you track time with (Add new…), or keep your entries on {} (Local). You can change this later in Settings.",
                this_device()
            )),
            style::flow(account_selector(
                core,
                adding.then_some(AccountChoice::AddNew),
                |c| Message::ChooseAccount(Owner::Welcome, c)
            )),
        ]
        .push(adding.then(|| connect::picker(providers, wrap)).boxed())
        .spacing(STYLE.spacing)
        .boxed()
    } else {
        connect::view(flow, providers, None, wrap)
    };
    container(scrollable(container(content).padding(STYLE.padding)))
        .width(Length::Fill)
        .boxed()
}
