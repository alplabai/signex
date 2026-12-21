//! Button faces a panel's own controls wear: a washed icon button, a field
//! button that swaps its fill, a button with a glyph and a label, and the
//! row button of a log table.

use iced::widget::button;
use iced::{Background, Border, Color, Theme};
use signex_types::theme::ThemeTokens;

use super::frame::bottom_border;
use crate::styles::radii::Radii;
use crate::styles::tokens::{composite_over, hover_overlay, resolve};
use crate::styles::{HAIRLINE, dimmed_button, ti};

fn wash(color: Color) -> Option<Background> {
    Some(Background::Color(color))
}

/// A button with no fill at rest, `hover` under the pointer and `pressed`
/// while pressed, corners of `radius`. `ink` is the label colour (the
/// button default when `None`).
pub fn washed(
    hover: Color,
    pressed: Color,
    ink: Option<Color>,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let mut style = button::Style {
            background: match status {
                button::Status::Hovered => wash(hover),
                button::Status::Pressed => wash(pressed),
                _ => None,
            },
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        };
        if let Some(ink) = ink {
            style.text_color = ink;
        }
        style
    }
}

/// The face of an editor tab's close button (#4125): no fill at rest, the
/// theme's hover fill while hovered or pressed, at the small radius. The
/// tab bar draws its cross with this face, and an extension's own tabs take
/// it from `signex_app::extension::kit::button_faces::tab_close`.
pub fn tab_close(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    tab_close_with_hover(ti(tokens.hover))
}

/// [`tab_close`] with its `hover` fill given directly.
pub fn tab_close_with_hover(
    hover: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    washed(hover, hover, None, Radii::GRAPHITE.small)
}

/// A field-filled button with a hairline edge at the button radius whose
/// fill becomes the hover token while the pointer is on it or it is pressed
/// (the empty card's Open…). Ink is the text token.
pub fn field_swap(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let (field, edge, ink) = (resolve(tokens).field, ti(tokens.border), ti(tokens.text));
    let hover = hover_overlay(tokens);
    move |_: &Theme, status: button::Status| button::Style {
        background: wash(match status {
            button::Status::Hovered | button::Status::Pressed => hover,
            _ => field,
        }),
        text_color: ink,
        border: Border {
            width: HAIRLINE,
            color: edge,
            radius: Radii::GRAPHITE.button.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A `.btn` with a glyph and a label: the theme's primary fill when
/// `primary`, else the field fill washed by the hover overlay (hover and
/// press alike) inside a hairline edge. The label takes `ink`, the corners
/// `radius`; without `enabled` the whole face fades. Not `primary` at the
/// small radius it is also the small outlined button (a library row's
/// Pick…).
pub fn labelled(
    tokens: &ThemeTokens,
    primary: bool,
    ink: Color,
    radius: f32,
    enabled: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let field = resolve(tokens).field;
    let (edge, hovered_fill) = (
        ti(tokens.border),
        composite_over(hover_overlay(tokens), field),
    );
    let primary_look = super::button::primary(tokens);
    move |theme: &Theme, status: button::Status| {
        let mut style = if primary {
            primary_look(theme, status)
        } else {
            let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: wash(if hot { hovered_fill } else { field }),
                border: Border {
                    width: HAIRLINE,
                    color: edge,
                    ..Border::default()
                },
                ..button::Style::default()
            }
        };
        style.text_color = ink;
        style.border.radius = radius.into();
        if enabled { style } else { dimmed_button(style) }
    }
}

/// The face of a log table's row button: a picked row keeps its `fill`, an
/// unpicked one takes the hover overlay over its `fill` (or over nothing),
/// with a hairline `line` along its foot and `ink` for its text.
pub fn banded_row(
    fill: Option<Color>,
    picked: bool,
    hover: Color,
    line: Color,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = match (fill, hovered) {
            (Some(fill), _) if picked => fill,
            (Some(fill), true) => composite_over(hover, fill),
            (Some(fill), false) => fill,
            (None, true) => hover,
            (None, false) => Color::TRANSPARENT,
        };
        button::Style {
            background: wash(background),
            text_color: ink,
            border: bottom_border(line),
            ..button::Style::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A washed button is bare at rest and lights by status.
    #[test]
    fn a_washed_button_lights_by_status() {
        let face = washed(Color::WHITE, Color::BLACK, Some(Color::WHITE), 4.0);
        let bg = |s| face(&Theme::Dark, s).background;
        assert_eq!(bg(button::Status::Active), None);
        assert_eq!(bg(button::Status::Hovered), wash(Color::WHITE));
        assert_eq!(bg(button::Status::Pressed), wash(Color::BLACK));
        assert_eq!(
            face(&Theme::Dark, button::Status::Active).text_color,
            Color::WHITE
        );
    }

    /// One wash for hover and press (a tab bar's cross) lights only under
    /// the pointer.
    #[test]
    fn a_single_wash_lights_only_under_the_pointer() {
        let face = washed(Color::WHITE, Color::WHITE, None, 3.0);
        assert_eq!(face(&Theme::Light, button::Status::Active).background, None);
        assert_eq!(
            face(&Theme::Light, button::Status::Hovered).background,
            wash(Color::WHITE)
        );
        assert_eq!(
            face(&Theme::Light, button::Status::Pressed).background,
            wash(Color::WHITE)
        );
    }

    /// The tab close face is bare at rest and takes the theme's hover fill
    /// at the small radius when hovered or pressed, in every built-in theme.
    #[test]
    fn the_tab_close_face_washes_with_the_hover_token() {
        use signex_types::theme::{ThemeId, theme_tokens};
        for &id in ThemeId::BUILTINS {
            let t = theme_tokens(id);
            let face = tab_close(&t);
            let rest = face(&Theme::Dark, button::Status::Active);
            assert_eq!(rest.background, None, "{id:?}");
            assert_eq!(
                rest.border.radius,
                iced::border::Radius::from(Radii::GRAPHITE.small),
                "{id:?}"
            );
            for status in [button::Status::Hovered, button::Status::Pressed] {
                let lit = face(&Theme::Dark, status);
                assert_eq!(lit.background, wash(ti(t.hover)), "{id:?} {status:?}");
            }
        }
    }

    /// A small outlined button (the library row's Pick…) keeps its hairline
    /// and fades only while disabled.
    #[test]
    fn the_outlined_button_fades_while_disabled() {
        let t = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteDark);
        let face = |enabled| labelled(&t, false, ti(t.text), Radii::GRAPHITE.small, enabled);
        let live = face(true)(&Theme::Dark, button::Status::Active);
        let off = face(false)(&Theme::Dark, button::Status::Disabled);
        assert_eq!(live.border.width, HAIRLINE);
        assert!(off.text_color.a < live.text_color.a);
    }

    /// A picked row keeps its fill under the pointer; a bare row shows the
    /// hover only when hovered.
    #[test]
    fn a_banded_row_keeps_its_pick() {
        let picked = banded_row(
            Some(Color::BLACK),
            true,
            Color::WHITE,
            Color::WHITE,
            Color::WHITE,
        );
        assert_eq!(
            picked(&Theme::Dark, button::Status::Hovered).background,
            wash(Color::BLACK)
        );
        let bare = banded_row(None, false, Color::WHITE, Color::WHITE, Color::WHITE);
        assert_eq!(
            bare(&Theme::Dark, button::Status::Active).background,
            wash(Color::TRANSPARENT)
        );
        assert_eq!(
            bare(&Theme::Dark, button::Status::Hovered).background,
            wash(Color::WHITE)
        );
    }
}
