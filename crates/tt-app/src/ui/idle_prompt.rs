//! "You were away" prompt after idle detection ended an entry (On return:
//! Ask to continue).

use iced::widget::Widget as _;
use iced::widget::{checkbox, column, container, text, text_input};
use iced::{Element, Length, Size};
use tt_core::idle::{Answer, Period};
use tt_core::model::TimeEntry;
use tt_core::worker::AppState;

use super::TimeFormat;
use super::names::{self, Names};
use super::style::{
    LINE_GAP, STYLE, dialog_button, dialog_button_height, dialog_buttons, line_height, small, title,
};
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

/// Window width: the four answer buttons in one row, plus margins.
const WIDTH: f32 = 450.0;

/// Window size that fits [`window`]'s content: the title, the stopped
/// line and the buttons; with `assigning` also the selectors, the
/// description, "Then resume" and Assign. Spacing between rows, plus
/// margins.
pub fn size(assigning: bool) -> Size {
    // A text input or combo box: its line plus its padding.
    let pad = text_input::DEFAULT_PADDING;
    let field = line_height(STYLE.text_size) + pad.top + pad.bottom;
    let mut rows = vec![
        line_height(STYLE.title_size),
        line_height(STYLE.small_text_size),
        dialog_button_height(),
    ];
    if assigning {
        rows.extend([
            // Selectors: a small label over each combo box.
            line_height(STYLE.small_text_size) + LINE_GAP + field,
            field,
            // "Then resume": its text is taller than the box.
            line_height(STYLE.text_size),
            dialog_button_height(),
        ]);
    }
    let first = rows[0];
    // Each row after the first adds the spacing above it.
    let height = first + rows[1..].iter().map(|r| STYLE.spacing + r).sum::<f32>();
    Size::new(WIDTH, (height + 2.0 * STYLE.padding).ceil())
}

pub struct Prompt {
    pub period: Period,
    assigning: bool,
    names: Names,
    description: String,
    then_resume: bool,
}

impl Prompt {
    /// "Assign to…" was chosen: the selectors are shown.
    pub fn assigning(&self) -> bool {
        self.assigning
    }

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
        self.names.refresh(core);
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
    // The time first: a long name is cut at the window edge, not the time.
    let stopped = format!(
        "Stopped at {}: {}",
        time.clock(prompt.period.since),
        stopped_name(entry)
    );
    let mut col = column![
        title(away_text(&prompt.period, time)).wrapping(text::Wrapping::None),
        // One line, so the window's height fits it.
        small(stopped).wrapping(text::Wrapping::None),
        dialog_buttons([
            dialog_button(RESUME, Some(wrap(Msg::Resume))),
            dialog_button(KEEP, Some(wrap(Msg::KeepIdleTime))),
            dialog_button(ASSIGN, (!prompt.assigning).then_some(wrap(Msg::Assign))),
            dialog_button(STAY_STOPPED, Some(wrap(Msg::StayStopped))),
        ]),
    ]
    .spacing(STYLE.spacing);
    if prompt.assigning {
        col = col
            .push(
                prompt
                    .names
                    .view(core.capabilities.activities, move |m| wrap(Msg::Names(m))),
            )
            .push(
                text_input("Description", &prompt.description)
                    .size(STYLE.text_size)
                    .on_input(move |d| wrap(Msg::Description(d)))
                    .boxed(),
            )
            .push(
                checkbox(prompt.then_resume)
                    .label(THEN_RESUME)
                    .on_toggle(move |on| wrap(Msg::ThenResume(on)))
                    .text_size(STYLE.text_size)
                    .boxed(),
            )
            .push(dialog_buttons([dialog_button(
                CONFIRM,
                Some(wrap(Msg::ConfirmAssign)),
            )]));
    }
    container(col)
        .padding(STYLE.padding)
        .width(Length::Fill)
        .boxed()
}
