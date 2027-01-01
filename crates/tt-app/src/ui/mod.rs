//! Views.

pub mod about;
pub mod adaptive;
pub mod calendar;
pub mod catch_up;
pub mod connect;
pub mod history;
pub mod icons;
pub mod idle_prompt;
pub mod inline_edit;
pub mod local_catalog;
pub mod month;
pub mod names;
pub mod pomodoro;
pub mod running_entry;
pub mod settings;
pub mod start_form;
pub mod status;
pub mod style;
#[cfg(test)]
pub mod testing;
pub mod time_input;
pub mod update;
pub mod welcome;

use std::ops::DerefMut;

use iced::advanced::widget::operation::{Focusable, Outcome, Scrollable, TextInput, focusable};
use iced::advanced::widget::{Id, Operation};
use iced::widget::Widget as _;
use iced::widget::{column, container, opaque, responsive, row, rule, scrollable, space};
use iced::{Alignment, Element, Length, Rectangle, Size, Vector};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tt_core::model::TimeEntry;
use tt_core::worker::AppState;

use crate::app::Message;
use style::STYLE;

/// How times are shown: 24-hour or with AM/PM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeFormat {
    pub h24: bool,
}

impl Default for TimeFormat {
    fn default() -> Self {
        Self { h24: true }
    }
}

impl TimeFormat {
    /// The user's clock setting (read at startup; on mobile also on return).
    pub fn system() -> Self {
        Self {
            h24: tt_platform::clock_format::uses_24_hour_clock(),
        }
    }

    /// Hours and minutes of `t` in `tz`.
    pub fn clock_in(self, t: Timestamp, tz: &TimeZone) -> String {
        let format = if self.h24 { "%H:%M" } else { "%-I:%M %p" };
        t.to_zoned_datetime(tz.clone()).strftime(format).to_string()
    }

    /// Hours and minutes of `t` in the system time zone.
    pub fn clock(self, t: Timestamp) -> String {
        self.clock_in(t, &TimeZone::system())
    }

    /// Like [`Self::clock`]; "now" for a running entry's end.
    pub fn clock_or_now(self, t: Option<Timestamp>) -> String {
        t.map_or_else(|| "now".to_owned(), |t| self.clock(t))
    }

    /// `YYYY-MM-DD` and the time of `t` in the system time zone.
    pub fn date_time(self, t: Timestamp) -> String {
        let tz = TimeZone::system();
        let date = t.to_zoned_datetime(tz.clone()).date();
        format!("{date} {}", self.clock_in(t, &tz))
    }
}

/// Focuses the field with this id, with the cursor after its text: iced leaves
/// it before, where Backspace does nothing.
pub fn focus_at_end<T>(target: impl Into<Id>) -> impl Operation<T> {
    struct FocusAtEnd(Id);

    impl<T> Operation<T> for FocusAtEnd {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
            operate(self);
        }

        fn focusable(&mut self, id: Option<&Id>, _: Rectangle, state: &mut dyn Focusable) {
            if id == Some(&self.0) {
                state.focus();
            } else {
                state.unfocus();
            }
        }

        fn text_input(&mut self, id: Option<&Id>, _: Rectangle, state: &mut dyn TextInput) {
            if id == Some(&self.0) {
                state.move_cursor_to_end();
            }
        }
    }

    FocusAtEnd(target.into())
}

/// Scrolls the field with this id into view, as iced does with the focused
/// one when the keyboard opens.
pub fn reveal<T: Send + 'static>(target: &'static str) -> impl Operation<T> {
    let everywhere = Rectangle::with_size(Size::INFINITE);
    AsFocused {
        target: Id::new(target),
        operation: Box::new(focusable::ensure_visible(everywhere)),
    }
}

/// Runs the operation as if the field `target` had the focus.
struct AsFocused<O> {
    target: Id,
    operation: O,
}

impl<T, O> Operation<T> for AsFocused<O>
where
    O: DerefMut<Target: Operation<T>> + Send,
{
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        let target = &self.target;
        self.operation.traverse(&mut |operation| {
            operate(&mut AsFocused {
                target: target.clone(),
                operation,
            });
        });
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content: Size,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        self.operation
            .scrollable(id, bounds, content, translation, state);
    }

    fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, _: &mut dyn Focusable) {
        struct Focused;

        impl Focusable for Focused {
            fn is_focused(&self) -> bool {
                true
            }
            fn focus(&mut self) {}
            fn unfocus(&mut self) {}
        }

        if id == Some(&self.target) {
            self.operation.focusable(id, bounds, &mut Focused);
        }
    }

    fn finish(&self) -> Outcome<T> {
        self.operation.finish()
    }
}

/// Full app name: window title, About dialog.
pub const APP_NAME: &str = "Stint - Time Tracker";
/// Short name where space is tight.
pub const SHORT_NAME: &str = "stint";
/// The name in the macOS app menu and under the icon on phones.
pub const MENU_NAME: &str = "Stint";

/// This month, Settings, About and Quit in the main window's footer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppCommands {
    /// Not there: the tray menu has them.
    InTray,
    WithQuit,
    /// Mobile apps have no Quit.
    WithoutQuit,
}

pub struct MainView<'a> {
    pub core: &'a AppState,
    pub app_commands: AppCommands,
    /// A dialog or another screen covers the content (and has the keys).
    pub covered: bool,
    pub catch_up_details: bool,
    pub include_unmatched: bool,
    pub notice: Option<&'a str>,
    /// The Start view's form, while it is open.
    pub start_form: Option<&'a start_form::StartForm>,
    pub running_view: &'a running_entry::RunningView,
    /// Break types to offer (empty unless breaks are in use).
    pub break_types: Vec<tt_core::model::BreakType>,
    /// The Pomodoro row: `Some` while Pomodoro is on, with the current
    /// phase and the long-break interval.
    pub pomodoro: Option<(Option<&'a tt_core::pomodoro::Phase>, u32)>,
    pub history: &'a history::HistoryView,
    /// The open in-place editor.
    pub inline: Option<&'a inline_edit::InlineEdit>,
    /// The running entry's label color (resolved once per snapshot).
    pub running_color: Option<tt_core::model::Rgb>,
    /// The entry the delete question is about.
    pub confirm_delete: Option<&'a TimeEntry>,
    pub now: Timestamp,
    pub time: TimeFormat,
}

impl MainView<'_> {
    /// The open in-place editor is one of the running entry's.
    fn edits_running(&self) -> bool {
        let running = self.core.running.as_ref().map(|e| e.id);
        self.inline
            .is_some_and(|e| Some(e.original().id) == running)
    }
}

/// "Delete this entry?" with its start, end and duration, Delete and Cancel.
fn confirm_delete(entry: &TimeEntry, time: TimeFormat) -> Element<'_, Message> {
    let end = entry.end.unwrap_or(entry.start);
    style::dialog(
        column![
            style::body(format!("Delete {}?", tt_core::edit::entry_label(entry))),
            style::body(format!("Start: {}", time.date_time(entry.start))),
            style::body(format!("End: {}", time.date_time(end))),
            style::body(format!(
                "Duration: {}",
                tt_core::timer::format_hms(end.duration_since(entry.start))
            )),
            style::dialog_buttons([
                style::dialog_button("Cancel", Some(Message::ConfirmDelete(false))),
                style::dialog_button("Delete", Some(Message::ConfirmDelete(true))),
            ]),
        ]
        .spacing(STYLE.spacing),
    )
    .boxed()
}

/// Widget id of a screen's back button.
pub const BACK_ID: &str = "back";

/// A mobile screen: a back button and the title over `content`.
pub fn screen<'a>(
    title: &'a str,
    back: Message,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let header = row![
        icons::button(icons::Icon::Back, "Back", BACK_ID, back, None),
        style::title(title),
    ]
    .spacing(STYLE.spacing)
    .align_y(Alignment::Center);
    let page = column![
        container(header).padding([STYLE.edge, STYLE.side]),
        rule::horizontal(1),
        container(content).height(Length::Fill),
    ];
    opaque(
        container(page)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|theme: &iced::Theme| container::background(theme.seed().background)),
    )
    .boxed()
}

/// A refused command or failure, with a Dismiss button.
pub fn notice_row(notice: &str) -> Element<'_, Message> {
    let dismiss = style::small_button("Dismiss").on_press(Message::DismissNotice);
    if style::is_touch() {
        return row![style::small(notice).width(Length::Fill), dismiss]
            .spacing(STYLE.spacing)
            .align_y(Alignment::Center)
            .boxed();
    }
    row![style::small(notice), space::horizontal(), dismiss,]
        .spacing(STYLE.spacing)
        .boxed()
}

/// Top-row button that opens the Start view.
pub const START_BUTTON: &str = "Start…";
/// Widget id of the reload icon.
pub const REFRESH_ID: &str = "refresh";
/// Widget id of a phone's Settings icon.
pub const SETTINGS_ID: &str = "settings";
/// Widget id of the divider above the footer.
pub const FOOTER_DIVIDER_ID: &str = "footer-divider";

/// Reload icon at the left; the new entry with Start and Cancel while the
/// Start view is open; else the running entry in the middle with Stop and
/// Stop at… at the right, or Start… (off while the store is unreadable);
/// and what goes under it (the Start view's notice, the Stop at… input).
/// `compact`: the buttons, with the icon after them, are a row of their own.
fn top_row<'a>(
    view: &MainView<'a>,
    compact: bool,
) -> (Element<'a, Message>, Option<Element<'a, Message>>) {
    let refresh = icons::top_button(
        icons::Icon::Refresh,
        "Refresh",
        REFRESH_ID,
        Message::Refresh,
    );
    let (middle, actions, under) = match (view.start_form, &view.core.running) {
        (Some(form), _) => start_form::top(
            form,
            view.core,
            view.now,
            view.time,
            // Not while a cycle is active: it would restart.
            matches!(view.pomodoro, Some((None, _))),
            !view.covered,
            Message::ShowStart(false),
            compact,
            Message::StartForm,
        ),
        (None, Some(entry)) => (
            running_entry::summary(
                entry,
                view.now,
                view.time,
                view.running_color,
                view.history.edit_blocked(),
                view.inline,
                view.core,
                compact,
                Message::Running,
            ),
            running_entry::actions(
                view.running_view,
                entry,
                view.now,
                &view.break_types,
                compact,
                Message::Running,
            ),
            running_entry::stop_at(view.running_view, entry, view.now, Message::Running),
        ),
        (None, None) => (
            space::horizontal().boxed(),
            style::actions(
                vec![style::action_button(
                    START_BUTTON,
                    view.core
                        .store_error
                        .is_none()
                        .then_some(Message::ShowStart(true)),
                )],
                compact,
            ),
            None,
        ),
    };
    let top = if compact {
        let actions = row![container(actions).width(Length::Fill), refresh]
            .spacing(STYLE.spacing)
            .align_y(Alignment::Start);
        column![middle, actions].spacing(STYLE.spacing).boxed()
    } else {
        row![refresh, middle, actions]
            .spacing(STYLE.spacing)
            .align_y(Alignment::Center)
            .boxed()
    };
    (top, under)
}

/// "N entries not in <provider>" after a dismissed catch-up question;
/// clicking asks it again.
pub fn catch_up_waiting(core: &AppState) -> Option<String> {
    (core.catch_up.is_none() && core.catch_up_waiting > 0).then(|| {
        format!(
            "{} not in {}",
            style::plural(core.catch_up_waiting, "entry", "entries"),
            core.provider_name
        )
    })
}

/// Entries waiting for catch-up; the [`AppCommands`]; the connection status
/// at the right, or above them when one line is too short (`width` is a touch
/// screen's).
fn footer<'a>(view: &MainView<'a>, width: f32) -> Element<'a, Message> {
    let (core, commands, time) = (view.core, view.app_commands, view.time);
    if commands == AppCommands::InTray {
        return footer_lines(core, commands, time, false);
    }
    let needed = footer_width(core, commands, time);
    if style::is_touch() {
        let split = needed > width - 2.0 * STYLE.side;
        return footer_lines(core, commands, time, split);
    }
    responsive(move |size| footer_lines(core, commands, time, needed > size.width))
        .height(Length::Shrink)
        .boxed()
}

/// The footer's buttons with a label. On a touch screen Settings is an icon
/// and About is in Settings.
fn app_buttons(commands: AppCommands) -> impl Iterator<Item = (&'static str, Message)> {
    let shown = commands != AppCommands::InTray;
    let labeled = shown && !style::is_touch();
    let quit = commands == AppCommands::WithQuit;
    [
        (shown, month::NAME, Message::OpenMonth),
        (labeled, "Settings", Message::OpenSettings),
        (labeled, "About", Message::OpenAbout),
        (quit, "Quit", Message::Quit),
    ]
    .into_iter()
    .filter_map(|(shown, label, message)| shown.then_some((label, message)))
}

/// The width the footer needs on one line.
fn footer_width(core: &AppState, commands: AppCommands, time: TimeFormat) -> f32 {
    let status = style::text_width(
        &status::text(&core.connectivity, time),
        STYLE.small_text_size,
    );
    let waiting =
        catch_up_waiting(core).map(|label| style::text_width(&label, STYLE.small_text_size));
    let buttons = app_buttons(commands).map(|(label, _)| style::small_button_width(label));
    waiting
        .into_iter()
        .chain(buttons)
        // The Settings icon, and the sign drawn in the status.
        .chain(style::is_touch().then_some(STYLE.touch + 24.0))
        .map(|width| width + STYLE.spacing)
        .sum::<f32>()
        + status
}

/// The footer on one line, or `split` with the status on its own.
fn footer_lines(
    core: &AppState,
    commands: AppCommands,
    time: TimeFormat,
    split: bool,
) -> Element<'_, Message> {
    let footer =
        row![catch_up_waiting(core).map(|label| style::link(label, Some(Message::SyncEntries))),]
            .spacing(STYLE.spacing)
            .align_y(Alignment::Center)
            .extend(
                app_buttons(commands)
                    .map(|(label, message)| style::small_button(label).on_press(message).boxed()),
            );
    let status = status::bar(&core.connectivity, time);
    if style::is_touch() {
        let settings = icons::button(
            icons::Icon::Settings,
            "Settings",
            SETTINGS_ID,
            Message::OpenSettings,
            None,
        );
        let line = |start| {
            row![start, settings]
                .spacing(STYLE.spacing)
                .align_y(Alignment::Center)
        };
        if !split {
            return line(footer.push(status).width(Length::Fill).boxed()).boxed();
        }
        let footer = footer.wrap().vertical_spacing(STYLE.spacing);
        let footer = container(footer).width(Length::Fill).boxed();
        return column![status, line(footer)].boxed();
    }
    if split {
        let footer = footer.wrap().vertical_spacing(STYLE.spacing);
        return column![status, footer].boxed();
    }
    footer.push(status).boxed()
}

/// The main screen; on a phone or tablet arranged for its size.
pub fn main_window(view: MainView<'_>) -> Element<'_, Message> {
    if !style::is_touch() {
        return arrange(&view, f32::INFINITY, Show::All);
    }
    let compact = |size: Size| size.width < style::COMPACT_BELOW;
    adaptive::adaptive(compact, move |size| {
        let in_history = view.inline.is_some() && !view.edits_running();
        let in_top = view.start_form.is_some()
            || view.running_view.stop_at.is_some()
            || view.edits_running();
        let show = if in_history && size.height < style::HISTORY_ALONE_BELOW {
            Show::History
        } else if in_top && size.height < style::TOP_ALONE_BELOW {
            Show::Top
        } else {
            Show::All
        };
        arrange(&view, size.width, show)
    })
    .boxed()
}

/// What of the main screen is shown: over the keyboard there may be room
/// only for the part with the open editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Show {
    All,
    Top,
    History,
}

/// `content`, or nothing of it. Always in one container, so its widgets keep
/// their state when the keyboard opens.
fn part<'a>(content: impl iced::Widget<Message> + 'a, shown: bool) -> Element<'a, Message> {
    let part = container(content).clip(true);
    if shown {
        part.boxed()
    } else {
        part.height(0.0).boxed()
    }
}

/// The main screen, `width` wide on a touch screen.
fn arrange<'a>(view: &MainView<'a>, width: f32, show: Show) -> Element<'a, Message> {
    let compact = width < style::COMPACT_BELOW;
    let (top, under_top) = top_row(view, compact);
    let mut head = column![top].push(under_top.boxed()).spacing(STYLE.spacing);
    if let Some(error) = &view.core.store_error {
        head = head.push(style::warning(error, STYLE.text_size));
    }
    // Alone, the history has the notice over it.
    let (over_history, notice) = match show {
        Show::History => (view.notice, None),
        _ => (None, view.notice),
    };
    if let Some(notice) = notice {
        head = head.push(notice_row(notice));
    }
    if let Some((phase, every)) = view.pomodoro {
        head = head.push(pomodoro::view(phase, every, view.now, Message::Pomodoro));
    }
    // The history pads its own sides, so its scrollbar sits at the edge.
    let sides = |c| container(c).padding([0.0, STYLE.side]);
    let head = sides(head.push(rule::horizontal(1).boxed()));
    let history = history::view(
        view.history,
        view.core,
        view.inline,
        view.now,
        compact,
        Message::History,
    );
    let footer = sides(
        column![
            container(rule::horizontal(1)).id(FOOTER_DIVIDER_ID),
            footer(view, width)
        ]
        .spacing(STYLE.edge),
    );
    let content = if style::is_touch() {
        let notice = over_history.map(|n| container(notice_row(n)).padding(STYLE.side));
        let history = column![container(column![].extend(notice)), history];
        // Higher than a phone's screen at worst, so the top scrolls.
        column![
            part(scrollable(head), show != Show::History),
            part(history, show != Show::Top),
            part(footer, show == Show::All),
        ]
    } else {
        column![head.boxed(), history, footer.boxed()]
    }
    .spacing(STYLE.spacing)
    .padding([STYLE.edge, 0.0]);
    // An open history editor has Escape and clicks elsewhere, else the Start
    // view; not under a dialog, which has the keys then.
    let content = match (view.inline, view.start_form.filter(|_| !view.covered)) {
        (None, Some(form)) => start_form::root(form, content, Message::StartForm),
        (inline, _) => inline_edit::root(content, inline.map(|e| &e.dismissal), |serial| {
            Message::Inline(inline_edit::Msg::Cancel(serial))
        }),
    };

    let dialog: Option<Element<'a, Message>> = if let Some(entry) = view.confirm_delete {
        Some(confirm_delete(entry, view.time))
    } else {
        view.core.catch_up.as_ref().map(|offer| {
            catch_up::dialog(
                offer,
                view.catch_up_details,
                view.include_unmatched,
                view.time,
            )
        })
    };
    style::modal(content, dialog)
}
