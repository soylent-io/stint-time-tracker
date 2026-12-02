//! "You were away" prompt after idle detection ended an entry (action `ask`).

use iced::widget::{button, checkbox, column, container, row, text_input};
use iced::{Element, Length};
use tt_core::idle::{Answer, Period};
use tt_core::model::TimeEntry;
use tt_core::worker::AppState;

use super::TimeFormat;
use super::names::{self, Names};
use super::style::{STYLE, body, small, title};
use crate::app::Message;
use crate::{status, tray};

pub const RESUME: &str = "Resume";
pub const KEEP: &str = "Keep idle time";
pub const ASSIGN: &str = "Assign to…";
pub const STAY_STOPPED: &str = "Stay stopped";
pub const CONFIRM: &str = "Assign";
pub const THEN_RESUME: &str = "Then resume";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    Resume,
    KeepIdleTime,
    /// Show the selectors for another task.
    Assign,
    Names(names::Msg),
    Description(String),
    ThenResume(bool),
    ConfirmAssign,
    StayStopped,
}

pub struct Prompt {
    pub period: Period,
    assigning: bool,
    names: Names,
    description: String,
    then_resume: bool,
}

impl Prompt {
    pub fn new(period: Period, core: &AppState) -> Self {
        Self {
            period,
            assigning: false,
            names: Names::with(None, None, None, core),
            description: String::new(),
            then_resume: true,
        }
    }

    pub fn refresh(&mut self, core: &AppState) {
        self.names.refresh(core, false);
    }

    /// The answer, once the user gave one.
    pub fn update(&mut self, msg: Msg, core: &AppState) -> Option<Answer> {
        match msg {
            Msg::Resume => return Some(Answer::Resume),
            Msg::KeepIdleTime => return Some(Answer::KeepIdleTime),
            Msg::StayStopped => return Some(Answer::StayStopped),
            Msg::Assign => self.assigning = true,
            Msg::Names(m) => self.names.update(m, core),
            Msg::Description(d) => self.description = d,
            Msg::ThenResume(on) => self.then_resume = on,
            Msg::ConfirmAssign => {
                return Some(Answer::Assign {
                    names: self.names.request(&self.description, None),
                    then_resume: self.then_resume,
                });
            }
        }
        None
    }
}

/// What the ended entry is called in the prompt and its notification.
pub fn stopped_name(entry: &TimeEntry) -> &str {
    tray::entry_name(entry).unwrap_or("The entry")
}

/// "You were away 00:47 (10:12–10:59)".
pub fn away_text(period: &Period, time: TimeFormat) -> String {
    format!(
        "You were away {} ({}–{})",
        status::elapsed(period.until.duration_since(period.since), false),
        time.clock(period.since),
        time.clock(period.until)
    )
}

pub fn window<'a>(
    prompt: &'a Prompt,
    core: &'a AppState,
    time: TimeFormat,
) -> Element<'a, Message> {
    let wrap = Message::IdlePrompt;
    let entry = &prompt.period.entry;
    let stopped = format!(
        "{} was stopped at {}.",
        stopped_name(entry),
        time.clock(prompt.period.since)
    );
    let mut col = column![
        title(away_text(&prompt.period, time)),
        small(stopped),
        row![
            button(body(RESUME)).on_press(wrap(Msg::Resume)),
            button(body(KEEP)).on_press(wrap(Msg::KeepIdleTime)),
            button(body(ASSIGN)).on_press_maybe((!prompt.assigning).then_some(wrap(Msg::Assign))),
            button(body(STAY_STOPPED)).on_press(wrap(Msg::StayStopped)),
        ]
        .spacing(STYLE.spacing),
    ]
    .spacing(STYLE.spacing);
    if prompt.assigning {
        col = col.push(
            column![
                prompt
                    .names
                    .view(core.capabilities.activities, move |m| wrap(Msg::Names(m))),
                text_input("Description", &prompt.description)
                    .size(STYLE.text_size)
                    .on_input(move |d| wrap(Msg::Description(d))),
                checkbox(prompt.then_resume)
                    .label(THEN_RESUME)
                    .on_toggle(move |on| wrap(Msg::ThenResume(on)))
                    .text_size(STYLE.text_size),
                button(body(CONFIRM)).on_press(wrap(Msg::ConfirmAssign)),
            ]
            .spacing(STYLE.spacing),
        );
    }
    container(col)
        .padding(STYLE.padding)
        .width(Length::Fill)
        .into()
}
