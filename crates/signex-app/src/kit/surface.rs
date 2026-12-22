//! Plain token surfaces the kit and the dialog bodies lay content on: a
//! band of one fill (the sunken heading of a list or a table, the selected
//! row), the modal scrim behind a card, and the frames a dialog body draws
//! around a list, a drawing or a callout.
//!
//! Each is a container style built from the theme tokens, so a surface
//! names what it is (`sunken`, `selected`, `scrim`) instead of building a
//! style by hand.

use iced::widget::{Space, container};
use iced::{Background, Border, Color, Element, Length, Shadow, Theme, Widget as _};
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

/// A small sunken tile: the `sunken` fill at the small radius (a kind
/// letter's box).
pub fn sunken_tile(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let sunken = resolve(tokens).sunken;
    move |_: &Theme| container::Style {
        background: Some(Background::Color(sunken)),
        border: Border {
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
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
    signex_widgets::callout::ground(fill)
}

/// [`soft`] that also sets the text colour: a banner's ground and its ink.
pub fn tinted(fill: Color, ink: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(ink),
        border: Border {
            radius: Radii::GRAPHITE.button.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The outline of a read-only tag (a net name): a 1 px `edge` at the tag
/// radius, no fill.
pub fn tag_frame(edge: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        border: Border {
            color: edge,
            width: 1.0,
            radius: super::metrics::TAG_RADIUS.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A read-only value box of a Properties form: `fill` inside a hairline
/// `edge` at the form field radius.
pub fn field_box(fill: Color, edge: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            width: HAIRLINE,
            color: edge,
            radius: crate::panels::graphite::PROPERTY_FIELD_RADIUS.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A bar of `fill` (`None`: nothing) with rounded ends of `radius`, as the
/// marker under a chosen tab.
pub fn rounded_fill(
    fill: Option<Color>,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A notice's ground: a soft tone `fill` inside a `edge` hairline at the
/// control radius.
pub fn notice(fill: Color, edge: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            width: HAIRLINE,
            color: edge,
            radius: Radii::GRAPHITE.control.into(),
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

/// The shell of the chrome that floats on a canvas: the raised fill inside
/// a hairline at the button radius. The zoom pill and the orientation tile
/// wear it (mockup row 194).
pub fn canvas_shell(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    canvas_shell_at(tokens, Radii::GRAPHITE.button)
}

/// [`canvas_shell`] at the small (chip) radius: the canvas legend's card.
pub fn canvas_chip_shell(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    canvas_shell_at(tokens, Radii::GRAPHITE.small)
}

fn canvas_shell_at(
    tokens: &ThemeTokens,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    framed(Some(resolve(tokens).raised), ti(tokens.border), radius)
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

/// A container style that only sets the text ink of what it holds.
pub fn ink(color: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        text_color: Some(color),
        ..container::Style::default()
    }
}

/// A floating card (a menu a field opens): `fill` inside a hairline `edge`
/// at the card radius, with a shadow of `shadow` blurred over `blur`.
pub fn floating(
    fill: Color,
    edge: Color,
    shadow: Color,
    blur: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            color: edge,
            width: HAIRLINE,
            radius: Radii::GRAPHITE.card.into(),
            ..Border::default()
        },
        shadow: Shadow {
            color: shadow,
            blur_radius: blur,
            ..Shadow::default()
        },
        ..container::Style::default()
    }
}

/// A veil of white at `alpha` inside an `edge` of `width` at `radius` (a
/// pad table's head row and its read-only cells).
pub fn white_wash(
    alpha: f32,
    edge: Color,
    width: f32,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(Color {
            a: alpha,
            ..Color::WHITE
        })),
        border: Border {
            width,
            radius: radius.into(),
            color: edge,
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A colour from 8-bit channels, `a` the 0..=1 alpha (a picked swatch, a
/// stored stroke colour).
pub fn rgba8(r: u8, g: u8, b: u8, a: f32) -> Color {
    Color::from_rgba8(r, g, b, a)
}

/// A band whose fill is `pick(theme)`, read at draw time.
pub fn fill_by(pick: fn(&Theme) -> Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| container::Style {
        background: Some(Background::Color(pick(theme))),
        ..container::Style::default()
    }
}

/// [`tinted`] from one theme colour: `ink(theme)` is the text and, at
/// `alpha`, the ground (a warning card).
pub fn tinted_by(
    alpha: f32,
    ink: fn(&Theme) -> Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| {
        let ink = ink(theme);
        tinted(Color { a: alpha, ..ink }, ink)(theme)
    }
}

/// A read-only value box drawn from `look(theme)` = (fill, edge, radius):
/// a 1 px edge round the fill.
pub fn form_box(
    look: fn(&Theme) -> (Color, Color, f32),
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| {
        let (fill, edge, radius) = look(theme);
        framed(Some(fill), edge, radius)(theme)
    }
}

/// `fill` at `radius`, with a hairline `edge` only while `outlined` (a
/// group chip a drag would land on).
pub fn outlined_when(
    fill: Color,
    edge: Color,
    outlined: bool,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| {
        if outlined {
            framed(Some(fill), edge, radius)(theme)
        } else {
            rounded_fill(Some(fill), radius)(theme)
        }
    }
}

/// The light grey a readout is drawn in over the editors' fixed dark canvas
/// backdrop.
pub const CANVAS_READOUT_INK: Color = Color::from_rgb(0.80, 0.82, 0.85);

#[cfg(test)]
mod outlined_when_tests {
    use super::*;

    #[test]
    fn the_outline_shows_only_while_on() {
        let at = |on| outlined_when(Color::WHITE, Color::BLACK, on, 9.0)(&Theme::Dark);
        assert_eq!(at(true).border.width, HAIRLINE);
        assert_eq!(at(true).border.color, Color::BLACK);
        assert_eq!(at(false).border.width, 0.0);
        assert_eq!(at(false).border.radius, 9.0.into());
        assert_eq!(at(false).background, Some(Background::Color(Color::WHITE)));
    }
}

#[cfg(test)]
mod footprint_properties_tests {
    use super::*;

    /// The wash is white at its alpha with the edge it was given.
    #[test]
    fn the_wash_is_white_at_its_alpha() {
        let s = white_wash(0.03, Color::BLACK, 1.0, 2.0)(&Theme::Dark);
        assert_eq!(
            s.background,
            Some(Background::Color(Color::from_rgba(1.0, 1.0, 1.0, 0.03)))
        );
        assert_eq!(s.border.width, 1.0);
        assert_eq!(s.border.color, Color::BLACK);
    }

    /// `tinted_by` grounds at the alpha and inks in the colour itself;
    /// `form_box` is a 1 px edge round its fill.
    #[test]
    fn the_theme_read_surfaces_follow_their_colours() {
        let s = tinted_by(0.15, |_| Color::WHITE)(&Theme::Dark);
        assert_eq!(s.text_color, Some(Color::WHITE));
        assert_eq!(
            s.background,
            Some(Background::Color(Color::WHITE.scale_alpha(0.15)))
        );
        let b = form_box(|_| (Color::BLACK, Color::WHITE, 3.0))(&Theme::Dark);
        assert_eq!(b.border.width, HAIRLINE);
        assert_eq!(b.border.color, Color::WHITE);
        assert_eq!(
            fill_by(|_| Color::BLACK)(&Theme::Dark).background,
            Some(Background::Color(Color::BLACK))
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// `ink` sets the text colour only; `floating` carries the shadow and
    /// the hairline edge; `rgba8` keeps the alpha it is given.
    #[test]
    fn ink_floating_and_rgba8_keep_their_values() {
        let s = ink(Color::WHITE)(&Theme::Dark);
        assert_eq!(s.text_color, Some(Color::WHITE));
        assert_eq!(s.background, None);
        let f = floating(Color::WHITE, Color::BLACK, Color::BLACK, 9.0)(&Theme::Dark);
        assert_eq!(f.border.width, HAIRLINE);
        assert_eq!(f.shadow.blur_radius, 9.0);
        assert_eq!(f.background, Some(Background::Color(Color::WHITE)));
        assert_eq!(rgba8(255, 0, 0, 0.5), Color::from_rgba8(255, 0, 0, 0.5));
    }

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
            let tile = at(sunken_tile(&t));
            assert_eq!(tile.background, Some(Background::Color(r.sunken)), "{id:?}");
            let small: iced::border::Radius = Radii::GRAPHITE.small.into();
            assert_eq!(tile.border.radius, small, "{id:?}");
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
        let note = at(notice(Color::WHITE, Color::BLACK));
        assert_eq!(note.background, Some(Background::Color(Color::WHITE)));
        assert_eq!(note.border.color, Color::BLACK);
        assert_eq!(note.border.width, HAIRLINE);
        assert_eq!(note.border.radius, Radii::GRAPHITE.control.into());
        let page = at(tile(Color::WHITE, Color::BLACK));
        assert_eq!(page.border.color, Color::BLACK);
        assert_eq!(page.border.radius, Radii::GRAPHITE.small.into());
    }

    /// A tinted banner is a soft ground plus its ink; a tag is a 1 px edge
    /// at the tag radius with no fill.
    #[test]
    fn a_banner_has_ink_and_a_tag_has_an_edge() {
        let banner = at(tinted(Color::WHITE, Color::BLACK));
        assert_eq!(banner.background, Some(Background::Color(Color::WHITE)));
        assert_eq!(banner.text_color, Some(Color::BLACK));
        assert_eq!(banner.border.radius, Radii::GRAPHITE.button.into());
        let tag = at(tag_frame(Color::BLACK));
        assert_eq!(tag.background, None);
        assert_eq!(tag.border.color, Color::BLACK);
        assert_eq!(tag.border.width, 1.0);
        assert_eq!(tag.border.radius, 8.0.into());
    }

    /// A field box is a fill inside a hairline edge at the field radius; a
    /// rounded fill has no edge and `None` paints nothing.
    #[test]
    fn a_field_box_and_a_rounded_fill_follow_their_arguments() {
        let boxed = at(field_box(Color::WHITE, Color::BLACK));
        assert_eq!(boxed.background, Some(Background::Color(Color::WHITE)));
        assert_eq!(boxed.border.width, HAIRLINE);
        assert_eq!(boxed.border.color, Color::BLACK);
        assert_eq!(
            boxed.border.radius,
            crate::panels::graphite::PROPERTY_FIELD_RADIUS.into()
        );
        let bar = at(rounded_fill(Some(Color::BLACK), 3.0));
        assert_eq!(bar.background, Some(Background::Color(Color::BLACK)));
        assert_eq!(bar.border.width, 0.0);
        assert_eq!(bar.border.radius, 3.0.into());
        assert_eq!(at(rounded_fill(None, 3.0)).background, None);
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
