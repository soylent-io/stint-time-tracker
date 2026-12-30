//! A month calendar to pick a date from, opened from the date field of an
//! in-place editor. Weeks start on Monday, as in ISO 8601, whose date format
//! the field uses.

use iced::keyboard::key::Named;
use iced::keyboard::{Key, Modifiers};
use iced::widget::{Column, Id, Row, button, container, space, text};
use iced::widget::{Widget as _, column, row};
use iced::{Alignment, Border, Color, Element, Length, Theme};
use jiff::ToSpan as _;
use jiff::civil::Date;

use super::icons::{self, Icon};
use super::inline_edit::on_keys;
use super::style::{STYLE, is_touch, small};

const WEEKDAYS: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];
/// Enough for every month, so the calendar keeps its height (not by touch).
const WEEKS: usize = 6;

pub const PREVIOUS_ID: &str = "calendar-previous";
pub const NEXT_ID: &str = "calendar-next";

/// Widget id of a day (the calendar shows some of its neighbours' too).
pub fn day_id(day: Date) -> Id {
    Id::from(format!("calendar-{day}"))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Msg {
    /// Show the month of this date.
    Open(Date),
    /// The same, with the day marked for the arrow keys.
    Mark(Date),
    /// Type the date instead (touch).
    Type,
    Close,
    /// The field is out of sight, not scrolled away by the user (touch).
    Hidden,
    /// It is in sight again.
    Shown,
    /// Move the marked day.
    Days(i32),
    /// Show another month, taking the marked day along.
    Months(i32),
    Pick(Date),
    /// As marked when the message arrives, after the arrow keys before it.
    PickMarked,
}

/// A shown month.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Calendar {
    /// A day of it.
    day: Date,
    /// The arrow keys move the day.
    marked: bool,
    /// Its field went out of sight and is being scrolled back.
    hidden: bool,
}

/// What a date field has besides its text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Picker {
    #[default]
    Closed,
    Open(Calendar),
    /// On a touch screen: the field takes taps, for its keyboard.
    Typing,
}

impl Picker {
    pub fn is_open(&self) -> bool {
        matches!(self, Self::Open(_))
    }

    /// What to send when the open calendar's field is in sight (true) or out
    /// of it. On a touch screen the keyboard may have hidden and moved the
    /// rows: ask to scroll back once each time, as there may be no room.
    pub fn sight(&self) -> Option<(bool, Msg)> {
        match self {
            Self::Open(_) if !is_touch() => Some((false, Msg::Close)),
            Self::Open(c) if c.hidden => Some((true, Msg::Shown)),
            Self::Open(_) => Some((false, Msg::Hidden)),
            _ => None,
        }
    }

    /// Closes the calendar; a field that is typed in stays so.
    pub fn close(&mut self) {
        if self.is_open() {
            *self = Self::Closed;
        }
    }

    /// Returns the picked date.
    pub fn update(&mut self, msg: Msg) -> Option<Date> {
        match (msg, &mut *self) {
            (Msg::Open(day), _) => *self = Self::Open(Calendar::new(day, false)),
            (Msg::Mark(day), _) => *self = Self::Open(Calendar::new(day, true)),
            (Msg::Type, _) => *self = Self::Typing,
            (Msg::Close, _) => self.close(),
            (Msg::Hidden, Self::Open(c)) => c.hidden = true,
            (Msg::Shown, Self::Open(c)) => c.hidden = false,
            (Msg::Days(n), Self::Open(c)) => c.step(n, 0),
            (Msg::Months(n), Self::Open(c)) => c.step(0, n),
            (Msg::Pick(day), Self::Open(_)) => {
                *self = Self::Closed;
                return Some(day);
            }
            (
                Msg::PickMarked,
                Self::Open(Calendar {
                    day, marked: true, ..
                }),
            ) => {
                let day = *day;
                *self = Self::Closed;
                return Some(day);
            }
            _ => {}
        }
        None
    }

    /// The field's text changed, to this date if it reads.
    pub fn typed(&mut self, date: Option<Date>) {
        if let Self::Open(c) = self {
            c.day = date.unwrap_or(c.day);
            c.marked = false;
        }
    }
}

impl Calendar {
    fn new(day: Date, marked: bool) -> Self {
        Self {
            day,
            marked,
            hidden: false,
        }
    }

    /// Its first day.
    fn month(&self) -> Date {
        self.day.first_of_month()
    }

    /// Stays where it is at the end of jiff's years.
    fn step(&mut self, days: i32, months: i32) {
        if let Ok(day) = self.day.checked_add(months.months().days(days)) {
            self.day = day;
        }
    }

    /// The weeks of the month, from the Monday on or before its first day;
    /// `None` outside jiff's years.
    fn weeks(&self) -> [[Option<Date>; 7]; WEEKS] {
        let month = self.month();
        let before = i32::from(month.weekday().to_monday_zero_offset());
        let mut offsets = -before..;
        std::array::from_fn(|_| {
            std::array::from_fn(|_| {
                let days = offsets.next()?;
                month.checked_add(days.days()).ok()
            })
        })
    }

    fn shows(&self, day: Date) -> bool {
        day.first_of_month() == self.month()
    }

    /// What a key does; `None` leaves it to the date field, which has the
    /// focus.
    fn key(
        &self,
        key: &Key,
        modifiers: Modifiers,
        selected: Option<Date>,
        today: Date,
    ) -> Option<Msg> {
        let Key::Named(key) = key else {
            return None;
        };
        // Android's Back is an Escape.
        if matches!(key, Named::Escape | Named::BrowserBack) {
            return Some(Msg::Close);
        }
        // The text field submits whatever the modifiers are.
        if *key == Named::Enter {
            return self.marked.then_some(Msg::PickMarked);
        }
        if !modifiers.is_empty() {
            return None;
        }
        match (key, self.marked) {
            (Named::PageUp, _) => Some(Msg::Months(-1)),
            (Named::PageDown, _) => Some(Msg::Months(1)),
            (Named::ArrowUp | Named::ArrowDown, false) => {
                let mut days = selected.into_iter().chain([today]);
                let day = days.find(|d| self.shows(*d));
                Some(Msg::Mark(day.unwrap_or(self.month())))
            }
            (Named::ArrowUp, true) => Some(Msg::Days(-7)),
            (Named::ArrowDown, true) => Some(Msg::Days(7)),
            (Named::ArrowLeft, true) => Some(Msg::Days(-1)),
            (Named::ArrowRight, true) => Some(Msg::Days(1)),
            _ => None,
        }
    }
}

/// Width and height of a day. By touch, seven and the frame fit 320 px.
fn day_size() -> (f32, f32) {
    if is_touch() {
        (44.0, 36.0)
    } else {
        let text = STYLE.small_text_size;
        ((text * 2.4).round(), (text * 2.0).round())
    }
}

#[derive(Debug, Clone, Copy)]
enum Outline {
    None,
    Today,
    Marked,
}

/// How a day looks.
#[derive(Debug, Clone, Copy)]
struct Look {
    selected: bool,
    outline: Outline,
    /// Of a neighbouring month.
    outside: bool,
}

impl Look {
    fn style(self, theme: &Theme, status: button::Status) -> button::Style {
        let palette = theme.palette();
        let base = palette.background.base.text;
        let (background, text) = if self.selected {
            let primary = palette.primary.base;
            (Some(primary.color), primary.text)
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            (Some(palette.background.weak.color), base)
        } else {
            (None, base)
        };
        let (width, color) = match self.outline {
            Outline::Marked => (2.0, base),
            Outline::Today if self.selected => (1.0, base),
            Outline::Today => (1.0, palette.primary.base.color),
            Outline::None => (0.0, Color::TRANSPARENT),
        };
        button::Style {
            background: background.map(Into::into),
            text_color: if self.outside && !self.selected {
                text.scale_alpha(0.5)
            } else {
                text
            },
            border: Border {
                width,
                color,
                radius: 4.0.into(),
            },
            ..button::Style::default()
        }
    }
}

/// The calendar with the field's date `selected`.
pub fn view<'a, M: Clone + 'a>(
    calendar: &'a Calendar,
    selected: Option<Date>,
    today: Date,
    wrap: impl Fn(Msg) -> M + Copy + 'a,
) -> Element<'a, M> {
    let (width, height) = day_size();
    let turn =
        |icon, label, id, months| icons::button(icon, label, id, wrap(Msg::Months(months)), None);
    let title = small(calendar.month().strftime("%B %Y").to_string())
        .width(Length::Fill)
        .align_x(Alignment::Center);
    let head = row![
        turn(Icon::Back, "Previous month", PREVIOUS_ID, -1),
        title,
        turn(Icon::Forward, "Next month", NEXT_ID, 1),
    ]
    .align_y(Alignment::Center);
    let weekdays = Row::with_children(WEEKDAYS.map(|name| {
        small(name)
            .width(width)
            .align_x(Alignment::Center)
            .style(text::secondary)
            .boxed()
    }));
    let day = |day: Option<Date>| -> Element<'a, M> {
        let Some(day) = day else {
            return space().width(width).height(height).boxed();
        };
        let look = Look {
            selected: selected == Some(day),
            outline: if calendar.marked && day == calendar.day {
                Outline::Marked
            } else if day == today {
                Outline::Today
            } else {
                Outline::None
            },
            outside: !calendar.shows(day),
        };
        let label = small(day.day().to_string());
        let cell = button(label.width(Length::Fill).height(Length::Fill).center())
            .padding(0)
            .width(width)
            .height(height)
            .style(move |theme, status| look.style(theme, status))
            .on_press(wrap(Msg::Pick(day)));
        container(cell).id(day_id(day)).boxed()
    };
    let weeks = calendar
        .weeks()
        .into_iter()
        // A phone may have no room for a week of the next month.
        .filter(|week| !is_touch() || week.iter().flatten().any(|d| calendar.shows(*d)))
        .map(|week| Row::with_children(week.map(day)).boxed());
    let content = column![head, weekdays, Column::with_children(weeks)]
        .spacing(super::style::LINE_GAP)
        .width(width * 7.0);
    on_keys(
        container(content).padding(4).style(container::bordered_box),
        move |key, modifiers| calendar.key(key, modifiers, selected, today).map(wrap),
    )
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn open(day: Date) -> Calendar {
        Calendar::new(day, false)
    }

    /// The days a month shows, as "first..last", and where its 1st is.
    fn span(day: Date) -> (Date, Date, usize) {
        let weeks = open(day).weeks();
        let first = weeks[0].iter().position(|d| *d == Some(day)).unwrap();
        (weeks[0][0].unwrap(), weeks[5][6].unwrap(), first)
    }

    #[test]
    fn weeks_start_on_monday() {
        for (month, first, last, at) in [
            // Starts on a Tuesday.
            (date(2026, 12, 1), date(2026, 11, 30), date(2027, 1, 10), 1),
            // On a Monday: no days before it.
            (date(2026, 6, 1), date(2026, 6, 1), date(2026, 7, 12), 0),
            // On a Sunday, the most days before it.
            (date(2026, 11, 1), date(2026, 10, 26), date(2026, 12, 6), 6),
            // 28 days from a Monday.
            (date(2027, 2, 1), date(2027, 2, 1), date(2027, 3, 14), 0),
        ] {
            assert_eq!(span(month), (first, last, at), "{month}");
        }
        for week in open(date(2026, 12, 1)).weeks() {
            let week = week.map(Option::unwrap);
            assert_eq!(week[0].weekday(), jiff::civil::Weekday::Monday);
            assert!(week.windows(2).all(|d| d[0].tomorrow().unwrap() == d[1]));
        }
    }

    #[test]
    fn leap_years_have_february_29() {
        for (year, leap) in [(2024, true), (2026, false), (2000, true), (2100, false)] {
            let c = open(date(year, 2, 1));
            let days = c.weeks().into_iter().flatten().flatten();
            let own = days.filter(|d| c.shows(*d)).count();
            assert_eq!(own, if leap { 29 } else { 28 }, "{year}");
        }
    }

    #[test]
    fn months_step_over_the_year_and_keep_the_marked_day() {
        let mut picker = Picker::Open(open(date(2026, 12, 29)));
        assert_eq!(picker.update(Msg::Months(1)), None);
        assert_eq!(picker, Picker::Open(open(date(2027, 1, 29))));
        picker.update(Msg::Months(-1));
        assert_eq!(picker, Picker::Open(open(date(2026, 12, 29))));

        let marked = |day| Picker::Open(Calendar::new(day, true));
        let mut picker = marked(date(2026, 12, 31));
        for (msg, day) in [
            (Msg::Days(1), date(2027, 1, 1)),
            (Msg::Days(-1), date(2026, 12, 31)),
            (Msg::Days(7), date(2027, 1, 7)),
            (Msg::Days(24), date(2027, 1, 31)),
            // The shorter month's last day.
            (Msg::Months(1), date(2027, 2, 28)),
            (Msg::Months(-12), date(2026, 2, 28)),
        ] {
            picker.update(msg.clone());
            assert_eq!(picker, marked(day), "{msg:?}");
        }
        assert_eq!(picker.update(Msg::PickMarked), Some(date(2026, 2, 28)));
        assert_eq!(picker, Picker::Closed);
    }

    #[test]
    fn the_ends_of_time_are_not_passed() {
        for (day, by) in [(Date::MAX, 1), (Date::MIN, -1)] {
            let mut picker = Picker::default();
            picker.update(Msg::Mark(day));
            let before = picker.clone();
            picker.update(Msg::Days(by));
            picker.update(Msg::Months(by));
            assert_eq!(picker, before);
            let weeks = open(day).weeks();
            assert!(weeks.iter().flatten().any(|d| *d == Some(day)));
        }
        assert!(open(Date::MAX).weeks()[5][6].is_none());
        let last = open(Date::MAX);
        let mut ui = iced_test::simulator(view(&last, None, Date::MAX, |m| m));
        assert!(ui.find("31").is_ok());
    }

    #[test]
    fn typing_moves_the_month_and_clears_the_mark() {
        let mut picker = Picker::default();
        picker.typed(Some(date(2024, 2, 29)));
        assert_eq!(picker, Picker::Closed, "typing does not open it");
        picker.update(Msg::Mark(date(2026, 12, 29)));
        picker.typed(None);
        assert_eq!(picker, Picker::Open(open(date(2026, 12, 29))));
        picker.typed(Some(date(2024, 2, 29)));
        assert_eq!(picker, Picker::Open(open(date(2024, 2, 29))));
    }

    #[test]
    fn stale_messages_do_nothing() {
        for state in [Picker::Closed, Picker::Typing] {
            for msg in [Msg::Close, Msg::Months(1), Msg::PickMarked] {
                let mut picker = state.clone();
                assert_eq!(picker.update(msg), None);
                assert_eq!(picker, state);
            }
        }
        let mut picker = Picker::Open(open(date(2026, 12, 1)));
        assert_eq!(picker.update(Msg::PickMarked), None, "no day is marked");
        assert!(picker.is_open());
    }

    #[test]
    fn keys_belong_to_the_field_until_a_day_is_marked() {
        let today = date(2026, 12, 29);
        let selected = Some(date(2026, 12, 10));
        let key = |c: &Calendar, key| c.key(&Key::Named(key), Modifiers::empty(), selected, today);
        let c = open(today);
        for named in [Named::ArrowLeft, Named::ArrowRight, Named::Enter] {
            assert_eq!(key(&c, named), None, "{named:?}");
        }
        assert_eq!(key(&c, Named::Escape), Some(Msg::Close));
        assert_eq!(key(&c, Named::BrowserBack), Some(Msg::Close));
        assert_eq!(key(&c, Named::PageDown), Some(Msg::Months(1)));
        // The field's date, else today, else the first of the shown month.
        assert_eq!(key(&c, Named::ArrowDown), selected.map(Msg::Mark));
        assert_eq!(
            c.key(&Key::Named(Named::ArrowUp), Modifiers::empty(), None, today),
            Some(Msg::Mark(today))
        );
        let other = open(date(2027, 3, 1));
        assert_eq!(
            key(&other, Named::ArrowDown),
            Some(Msg::Mark(date(2027, 3, 1)))
        );
        let marked = Calendar::new(today, true);
        for (named, msg) in [
            (Named::ArrowLeft, Msg::Days(-1)),
            (Named::ArrowRight, Msg::Days(1)),
            (Named::ArrowUp, Msg::Days(-7)),
            (Named::ArrowDown, Msg::Days(7)),
            (Named::PageUp, Msg::Months(-1)),
            (Named::Enter, Msg::PickMarked),
        ] {
            assert_eq!(key(&marked, named), Some(msg), "{named:?}");
        }
        let with = |m| marked.key(&Key::Named(Named::ArrowLeft), m, selected, today);
        assert_eq!(with(Modifiers::SHIFT), None, "selects text");
        let enter = marked.key(&Key::Named(Named::Enter), Modifiers::SHIFT, selected, today);
        assert_eq!(enter, Some(Msg::PickMarked));
        assert_eq!(
            marked.key(
                &Key::Character("1".into()),
                Modifiers::empty(),
                selected,
                today
            ),
            None
        );
    }

    #[test]
    fn it_shows_the_month_and_picks_days() {
        let c = open(date(2026, 12, 1));
        let today = date(2026, 12, 29);
        let ui = || iced_test::simulator(view(&c, Some(date(2026, 12, 24)), today, |m| m));
        assert!(ui().find("December 2026").is_ok());
        for (id, msg) in [
            (Id::new(PREVIOUS_ID), Msg::Months(-1)),
            (Id::new(NEXT_ID), Msg::Months(1)),
            (day_id(date(2026, 12, 6)), Msg::Pick(date(2026, 12, 6))),
            (day_id(date(2027, 1, 2)), Msg::Pick(date(2027, 1, 2))),
        ] {
            let mut ui = ui();
            ui.click(id).unwrap();
            assert_eq!(ui.into_messages().collect::<Vec<_>>(), [msg]);
        }
    }

    #[test]
    fn a_phone_shows_only_weeks_of_the_month() {
        let today = date(2026, 12, 29);
        for (os, all) in [
            (tt_core::os::Os::MacOs, true),
            (tt_core::os::Os::Ios, false),
        ] {
            crate::ui::testing::use_style(os);
            let c = open(today);
            let mut ui = iced_test::simulator(view(&c, None, today, |m| m));
            assert!(ui.find(day_id(date(2027, 1, 3))).is_ok());
            assert_eq!(ui.find(day_id(date(2027, 1, 4))).is_ok(), all, "{os:?}");
        }
    }

    /// Text contrasts with the day, at least as much as on the app's buttons
    /// (4.4; WCAG asks for 4.5).
    #[test]
    fn days_are_readable_in_light_and_dark() {
        for theme in [Theme::Light, Theme::Dark] {
            let page = theme.palette().background.weakest.color;
            for selected in [false, true] {
                for status in [
                    button::Status::Active,
                    button::Status::Hovered,
                    button::Status::Pressed,
                ] {
                    let look = Look {
                        selected,
                        outline: Outline::None,
                        outside: false,
                    };
                    let style = look.style(&theme, status);
                    let back = match style.background {
                        Some(iced::Background::Color(c)) => c,
                        _ => page,
                    };
                    let contrast = style.text_color.relative_contrast(back);
                    assert!(
                        contrast >= 4.4,
                        "{theme:?} {selected} {status:?}: {contrast}"
                    );
                }
            }
        }
    }
}
