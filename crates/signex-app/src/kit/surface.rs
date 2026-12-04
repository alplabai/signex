//! Plain token surfaces the kit and the dialog bodies lay content on: a
//! band of one fill (the sunken heading of a list or a table, the selected
//! row), the modal scrim behind a card, and the frames a dialog body draws
//! around a list, a drawing or a callout.
//!
//! Each is a container style built from the theme tokens, so a surface
//! names what it is (`sunken`, `selected`, `scrim`) instead of building a
//! style by hand.

use iced::widget::{Space, container};
use iced::{Background, Border, Color, Element, Length, Theme, Widget as _};
use signex_types::theme::ThemeTokens;

use crate::styles::radii::Radii;
use crate::styles::tokens::resolve;
use crate::styles::{HAIRLINE, ti};

/// A container style whose only paint is `fill`; `None` paints nothing.
pub fn fill(fill: Option<Color>) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        ..container::Style::default()
    }
}

/// The sunken band of a list's group heading or a table's head row.
pub fn sunken(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    fill(Some(resolve(tokens).sunken))
}

/// A row on the `selected` fill when `on` (the current sheet), bare
/// otherwise.
pub fn selected(tokens: &ThemeTokens, on: bool) -> impl Fn(&Theme) -> container::Style + 'static {
    fill(on.then_some(resolve(tokens).selected))
}

/// The theme's modal scrim, the one dim behind every modal card.
pub fn scrim(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    fill(Some(resolve(tokens).scrim))
}

/// A window-filling backdrop painted `color` (a scrim the caller chose).
pub fn backdrop<'a, M: 'a>(color: Color) -> Element<'a, M> {
    container(Space::new())
        .width(Length::Fill)
        .height(Length::Fill)
        .style(fill(Some(color)))
        .boxed()
}

/// The frame of a dialog's list box: a `border` hairline at the button
/// radius, no fill.
pub fn list_frame(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let edge = ti(tokens.border);
    move |_: &Theme| container::Style {
        border: Border {
            width: HAIRLINE,
            color: edge,
            radius: Radii::GRAPHITE.button.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The frame of a dialog's live preview: the paper fill inside a 1 px
/// `border` edge at the control radius.
pub fn paper_frame(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let (paper, edge) = (ti(tokens.paper), ti(tokens.border));
    move |_: &Theme| container::Style {
        background: Some(Background::Color(paper)),
        border: Border {
            width: 1.0,
            color: edge,
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A soft tone fill at the button radius, no edge (a callout's ground).
pub fn soft(fill: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            radius: Radii::GRAPHITE.button.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// `fill` (none paints nothing) inside a 1 px `edge` at `radius`: a banner,
/// a card, a framed thumbnail.
pub fn framed(
    fill: Option<Color>,
    edge: Color,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        border: Border {
            width: HAIRLINE,
            color: edge,
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A small page: `fill` inside a `line` hairline at the small radius (the
/// file tile a list row leads with).
pub fn tile(fill: Color, line: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            width: HAIRLINE,
            color: line,
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

    fn at(style: impl Fn(&Theme) -> container::Style) -> container::Style {
        style(&Theme::Dark)
    }

    /// Each band paints its token and nothing else; a row that is not
    /// selected paints nothing.
    #[test]
    fn the_bands_paint_their_tokens() {
        for id in THEMES {
            let t = theme_tokens(id);
            let r = resolve(&t);
            assert_eq!(
                at(sunken(&t)).background,
                Some(Background::Color(r.sunken)),
                "{id:?}"
            );
            assert_eq!(
                at(selected(&t, true)).background,
                Some(Background::Color(r.selected)),
                "{id:?}"
            );
            assert_eq!(at(selected(&t, false)).background, None, "{id:?}");
            assert_eq!(
                at(scrim(&t)).background,
                Some(Background::Color(r.scrim)),
                "{id:?}"
            );
            assert_eq!(at(sunken(&t)).border, Border::default(), "{id:?}");
        }
    }

    /// The list frame is an edge only; the preview frame is paper inside a
    /// 1 px edge; a soft ground and a tile take their radii.
    #[test]
    fn the_frames_follow_the_mockup() {
        for id in THEMES {
            let t = theme_tokens(id);
            let list = at(list_frame(&t));
            assert_eq!(list.background, None, "{id:?}");
            assert_eq!(list.border.width, HAIRLINE, "{id:?}");
            assert_eq!(list.border.color, ti(t.border), "{id:?}");
            assert_eq!(list.border.radius, Radii::GRAPHITE.button.into(), "{id:?}");
            let paper = at(paper_frame(&t));
            assert_eq!(
                paper.background,
                Some(Background::Color(ti(t.paper))),
                "{id:?}"
            );
            assert_eq!(paper.border.width, 1.0, "{id:?}");
            assert_eq!(
                paper.border.radius,
                Radii::GRAPHITE.control.into(),
                "{id:?}"
            );
        }
        let ground = at(soft(Color::WHITE));
        assert_eq!(ground.border.width, 0.0);
        assert_eq!(ground.border.radius, Radii::GRAPHITE.button.into());
        let page = at(tile(Color::WHITE, Color::BLACK));
        assert_eq!(page.border.color, Color::BLACK);
        assert_eq!(page.border.radius, Radii::GRAPHITE.small.into());
    }

    /// A framed surface is its fill inside a 1 px edge at the radius given;
    /// with no fill it paints only the edge.
    #[test]
    fn a_framed_surface_is_a_fill_inside_an_edge() {
        let on = at(framed(Some(Color::WHITE), Color::BLACK, 6.0));
        assert_eq!(on.background, Some(Background::Color(Color::WHITE)));
        assert_eq!(on.border.width, HAIRLINE);
        assert_eq!(on.border.color, Color::BLACK);
        assert_eq!(on.border.radius, 6.0.into());
        assert_eq!(at(framed(None, Color::BLACK, 6.0)).background, None);
    }

    /// A backdrop fills the window it is laid out in.
    #[test]
    fn a_backdrop_fills_the_window() {
        let size = crate::layout_probe::root_size(
            backdrop::<()>(Color::BLACK),
            iced::Size::new(320.0, 200.0),
        );
        assert_eq!((size.width, size.height), (320.0, 200.0));
    }
}
