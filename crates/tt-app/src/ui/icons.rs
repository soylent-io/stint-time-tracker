//! Line icons drawn with `canvas` on a 16-unit grid (no SVG renderer or
//! icon font), colored from the theme.

use std::cell::Cell;
use std::f32::consts::PI;

use iced::widget::Widget as _;
use iced::widget::canvas::{self, LineCap, LineJoin, Path, Stroke, path::Arc};
use iced::widget::tooltip::Position;
use iced::widget::{self, Id, container};
use iced::{Color, Element, Padding, Point, Rectangle, Renderer, Theme, Vector, mouse};

use super::style::{STYLE, is_touch, tooltip_at};

/// Icon edge in logical pixels; also the drawing grid.
const SIZE: f32 = 16.0;
const THIN: f32 = 1.25;
const THICK: f32 = 2.0;
/// Synced checkmark, readable on light and dark backgrounds.
const BLUE: Color = Color::from_rgb(0.15, 0.53, 0.95);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// Two clockwise arrows (reload).
    Refresh,
    /// Blue thin checkmark.
    Synced,
    /// Gray thin cross in a circle.
    NotSynced,
    /// Thick round clockwise arrow.
    StartAgain,
    /// Thin trash bin.
    Delete,
    /// Thick chevron to the left.
    Back,
    /// Thick chevron to the right.
    Forward,
    /// Thin triangle with an exclamation mark.
    Warning,
    /// Thin gear.
    Settings,
}

impl Icon {
    #[cfg(test)]
    const ALL: [Self; 9] = [
        Self::Refresh,
        Self::Synced,
        Self::NotSynced,
        Self::StartAgain,
        Self::Delete,
        Self::Back,
        Self::Forward,
        Self::Warning,
        Self::Settings,
    ];
}

/// An icon; `dim` for a disabled control.
#[derive(Debug, Clone, Copy)]
struct Glyph {
    icon: Icon,
    dim: bool,
}

/// Geometry kept between redraws (so unchanged icons are not repainted),
/// with the color it was drawn in.
#[derive(Default)]
struct Drawn {
    cache: canvas::Cache,
    color: Cell<Option<Color>>,
}

/// Grid point scaled to the canvas.
fn p(k: f32, x: f32, y: f32) -> Point {
    Point::new(x * k, y * k)
}

/// A clockwise arc around the center from `start` over `sweep` radians,
/// with an arrowhead at its end.
fn arrow_arc(b: &mut canvas::path::Builder, k: f32, r: f32, start: f32, sweep: f32) {
    let c = p(k, 8.0, 8.0);
    let end = start + sweep;
    b.arc(Arc {
        center: c,
        radius: r * k,
        start_angle: start.into(),
        end_angle: end.into(),
    });
    // Tip slightly ahead along the tangent; barbs back and to both sides.
    let (sin, cos) = end.sin_cos();
    let tip = c + Vector::new(cos * r * k, sin * r * k);
    let along = Vector::new(-sin, cos) * k;
    let out = Vector::new(cos, sin) * k;
    let tip = tip + along * 0.8;
    b.move_to(tip - along * 2.6 + out * 2.2);
    b.line_to(tip);
    b.line_to(tip - along * 2.6 - out * 2.2);
}

fn path(icon: Icon, k: f32) -> Path {
    Path::new(|b| match icon {
        Icon::Refresh => {
            arrow_arc(b, k, 5.5, -0.4 * PI, 0.75 * PI);
            arrow_arc(b, k, 5.5, 0.6 * PI, 0.75 * PI);
        }
        Icon::StartAgain => arrow_arc(b, k, 5.25, -0.3 * PI, 1.55 * PI),
        Icon::Synced => {
            b.move_to(p(k, 3.0, 8.5));
            b.line_to(p(k, 6.5, 12.0));
            b.line_to(p(k, 13.0, 4.5));
        }
        Icon::NotSynced => {
            b.circle(p(k, 8.0, 8.0), 6.25 * k);
            b.move_to(p(k, 5.5, 5.5));
            b.line_to(p(k, 10.5, 10.5));
            b.move_to(p(k, 10.5, 5.5));
            b.line_to(p(k, 5.5, 10.5));
        }
        Icon::Warning => {
            b.move_to(p(k, 8.0, 2.0));
            b.line_to(p(k, 14.5, 13.5));
            b.line_to(p(k, 1.5, 13.5));
            b.close();
            b.move_to(p(k, 8.0, 6.25));
            b.line_to(p(k, 8.0, 9.5));
            b.move_to(p(k, 8.0, 11.5));
            b.line_to(p(k, 8.0, 11.6));
        }
        Icon::Settings => {
            b.circle(p(k, 8.0, 8.0), 2.25 * k);
            // Eight teeth: each out, along its top, in and along the gap.
            let corner = |tooth: f32, r: f32| {
                let (sin, cos) = (tooth * PI / 4.0).sin_cos();
                p(k, 8.0 + r * cos, 8.0 + r * sin)
            };
            b.move_to(corner(-0.28, 5.25));
            for tooth in 0_u8..8 {
                let tooth = f32::from(tooth);
                b.line_to(corner(tooth - 0.2, 6.9));
                b.line_to(corner(tooth + 0.2, 6.9));
                b.line_to(corner(tooth + 0.28, 5.25));
                b.line_to(corner(tooth + 0.72, 5.25));
            }
            b.close();
        }
        Icon::Back => {
            b.move_to(p(k, 10.0, 3.0));
            b.line_to(p(k, 5.0, 8.0));
            b.line_to(p(k, 10.0, 13.0));
        }
        Icon::Forward => {
            b.move_to(p(k, 6.0, 3.0));
            b.line_to(p(k, 11.0, 8.0));
            b.line_to(p(k, 6.0, 13.0));
        }
        Icon::Delete => {
            b.move_to(p(k, 2.5, 4.0));
            b.line_to(p(k, 13.5, 4.0));
            b.move_to(p(k, 6.0, 4.0));
            b.line_to(p(k, 6.0, 2.25));
            b.line_to(p(k, 10.0, 2.25));
            b.line_to(p(k, 10.0, 4.0));
            b.move_to(p(k, 3.75, 4.0));
            b.line_to(p(k, 4.75, 14.0));
            b.line_to(p(k, 11.25, 14.0));
            b.line_to(p(k, 12.25, 4.0));
            b.move_to(p(k, 6.75, 6.75));
            b.line_to(p(k, 6.75, 11.5));
            b.move_to(p(k, 9.25, 6.75));
            b.line_to(p(k, 9.25, 11.5));
        }
    })
}

impl<M> canvas::Program<M> for Glyph {
    type State = Drawn;

    fn draw(
        &self,
        drawn: &Drawn,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let text = theme.seed().text;
        let (color, width) = match self.icon {
            Icon::Synced => (BLUE, THIN),
            Icon::NotSynced => (text.scale_alpha(0.55), THIN),
            Icon::Delete | Icon::Warning | Icon::Settings => (text, THIN),
            Icon::Refresh | Icon::StartAgain | Icon::Back | Icon::Forward => (text, THICK),
        };
        let color = if self.dim {
            color.scale_alpha(0.35)
        } else {
            color
        };
        if drawn.color.replace(Some(color)) != Some(color) {
            drawn.cache.clear();
        }
        let k = bounds.width.min(bounds.height) / SIZE;
        vec![drawn.cache.draw(renderer, bounds.size(), |frame| {
            frame.stroke(
                &path(self.icon, k),
                Stroke::default()
                    .with_color(color)
                    .with_width(width * k)
                    .with_line_cap(LineCap::Round)
                    .with_line_join(LineJoin::Round),
            );
        })]
    }
}

/// The icon, drawn in a render layer of its own, clipped to the icon (a
/// [`stack`](widget::stack) draws every child after the first in one).
///
/// Written for iced 0.14's software renderer (tiny-skia), and probably not
/// needed with vello-cpu. That renderer repaints
/// only what changed when the window keeps its last frame (Windows, X11):
/// it pairs a layer's texts with the previous frame's by position in the
/// list and places a new text with the transformation of the old item it
/// is paired with. A canvas adds an (empty) text item with its own offset,
/// so in a scrolled list a moved text was repainted at the wrong place and
/// left cut off. In its own layer the canvas's item is paired only with
/// other canvases' items.
fn glyph<'a, M: 'a>(icon: Icon, dim: bool) -> Element<'a, M> {
    widget::stack![
        widget::space().width(SIZE).height(SIZE),
        canvas::Canvas::new(Glyph { icon, dim })
            .width(SIZE)
            .height(SIZE),
    ]
    .clip(true)
    .boxed()
}

/// The icon alone (a sync mark).
pub fn icon<'a, M: 'a>(icon: Icon) -> Element<'a, M> {
    glyph(icon, false)
}

/// An icon button named `label` (its tooltip) with widget `id` (for tests).
/// `blocked` disables it with the reason as the tooltip instead; on a touch
/// screen a tap sends its message, which should show the reason.
pub fn button<'a, M: Clone + 'a>(
    icon: Icon,
    label: &str,
    id: impl Into<Id>,
    msg: M,
    blocked: Option<(&str, M)>,
) -> Element<'a, M> {
    button_in(
        STYLE.control,
        0.0,
        icon,
        label,
        id,
        msg,
        blocked,
        Position::Top,
    )
}

/// A [`button`] at the window's top edge: its tooltip is below it, as above
/// there is no room and it would cover the icon.
pub fn top_button<'a, M: Clone + 'a>(
    icon: Icon,
    label: &str,
    id: impl Into<Id>,
    msg: M,
) -> Element<'a, M> {
    button_in(
        STYLE.control,
        0.0,
        icon,
        label,
        id,
        msg,
        None,
        Position::Bottom,
    )
}

/// A [`button`] in a list's line, which is lower on a touch screen.
pub fn line_button<'a, M: Clone + 'a>(
    icon: Icon,
    label: &str,
    id: impl Into<Id>,
    msg: M,
    blocked: Option<(&str, M)>,
) -> Element<'a, M> {
    button_in(
        STYLE.line,
        0.0,
        icon,
        label,
        id,
        msg,
        blocked,
        Position::Top,
    )
}

/// A [`line_button`] with its icon `up` from the middle.
pub fn raised_line_button<'a, M: Clone + 'a>(
    icon: Icon,
    label: &str,
    id: impl Into<Id>,
    msg: M,
    up: f32,
) -> Element<'a, M> {
    button_in(STYLE.line, up, icon, label, id, msg, None, Position::Top)
}

#[allow(clippy::too_many_arguments)]
fn button_in<'a, M: Clone + 'a>(
    height: f32,
    up: f32,
    icon: Icon,
    label: &str,
    id: impl Into<Id>,
    msg: M,
    blocked: Option<(&str, M)>,
    position: Position,
) -> Element<'a, M> {
    let dim = blocked.is_some();
    let (tooltip, msg) = match blocked {
        None => (label, Some(msg)),
        Some((reason, explain)) => (reason, is_touch().then_some(explain)),
    };
    let [y, x] = [height, STYLE.touch].map(|least| ((least - SIZE) / 2.0).max(4.0));
    let b = widget::button(glyph(icon, dim))
        .padding(Padding::from([y, x]).top(y - up).bottom(y + up))
        .style(widget::button::text)
        .on_press_maybe(msg);
    container(tooltip_at(b, tooltip, position)).id(id).boxed()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Go,
    }

    #[test]
    fn clickable_by_id_unless_blocked() {
        let mut ui = iced_test::simulator(button(
            Icon::StartAgain,
            "Start again",
            "again",
            Msg::Go,
            None,
        ));
        ui.click(Id::new("again")).unwrap();
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Msg::Go]);

        let mut ui = iced_test::simulator(button(
            Icon::Delete,
            "Delete",
            "delete",
            Msg::Go,
            Some(("Not allowed", Msg::Go)),
        ));
        ui.click(Id::new("delete")).unwrap();
        assert_eq!(ui.into_messages().count(), 0, "blocked: no message");
    }

    #[test]
    fn every_icon_draws() {
        for i in Icon::ALL {
            let mut ui = iced_test::simulator(icon::<()>(i));
            ui.snapshot(&Theme::Light).unwrap();
        }
    }
}
