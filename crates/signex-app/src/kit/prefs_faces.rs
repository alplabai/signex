//! Faces of the Preferences dialog: text inks, the danger button, the hover
//! wash of a glyph button, the cards and frames its pages draw, and the
//! inline text fields. Colours come in resolved from the theme tokens, or
//! from the iced palette where the face follows the active theme.

use iced::widget::{button, container, slider, text, text_input};
use iced::{Background, Border, Color, Shadow, Theme};

use crate::styles::tokens::resolve;
use crate::styles::{Radii, ti};
use signex_types::theme::ThemeTokens;

/// How far the hint ink sits from the text toward the page.
const MUTED_TOWARD_PAGE: f32 = 0.45;
/// Corner of the danger button.
const DANGER_RADIUS: f32 = 3.0;
/// Corner of the shortcut chip.
const CHIP_RADIUS: f32 = 3.0;
/// Alpha of a selection in an inline field.
const SELECTION_ALPHA: f32 = 0.3;
/// The `disabled_alpha` of a [`faded_button`] that never fades (a floating
/// link).
pub const NEVER_FADED: f32 = 1.0;

/// Muted text from the palette: a neutral grey between the text and the
/// page (the palette's [`super::form::palette_text`] gives the plain ink).
pub fn palette_muted_text(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(muted_color(theme)),
        selection: None,
    }
}

/// Warning text, from the palette's caution hue.
pub fn palette_warning_text(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(theme.palette().warning.base.color),
        selection: None,
    }
}

/// Destructive button from the palette (unlike [`super::button::danger`],
/// which reads the tokens): the theme danger fill with its contrast text.
pub fn palette_danger_button(theme: &Theme, status: button::Status) -> button::Style {
    let palette = theme.palette();
    let bg = match status {
        button::Status::Hovered | button::Status::Pressed => palette.danger.strong.color,
        _ => palette.danger.base.color,
    };
    button::Style {
        background: Some(Background::Color(bg)),
        text_color: palette.danger.base.text,
        border: Border {
            radius: DANGER_RADIUS.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// `a` moved `t` of the way to `b`, channel by channel.
fn toward(a: Color, b: Color, t: f32) -> Color {
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

/// The neutral hint ink: the text colour toward the page, so it stays grey
/// rather than the palette's warm secondary hue.
pub fn muted_color(theme: &Theme) -> Color {
    let palette = theme.palette();
    toward(
        palette.background.base.text,
        palette.background.base.color,
        MUTED_TOWARD_PAGE,
    )
}

/// The page behind the dialog's content: the palette's base fill.
pub fn page_fill(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(theme.palette().background.base.color)),
        ..container::Style::default()
    }
}

/// `fill` (if any) inside an `edge` line of `width`, corners of `radius`
/// (a hairline edge is [`super::surface::framed`]).
pub fn framed_with_width(
    fill: Option<Color>,
    edge: Color,
    width: f32,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        border: Border {
            width,
            color: edge,
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A floating card: `fill` with `ink` for its text, a one-pixel `edge`, the
/// card corner and `shadow`.
pub fn raised_card(
    fill: Color,
    ink: Color,
    edge: Color,
    shadow: Shadow,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(ink),
        border: Border {
            width: 1.0,
            color: edge,
            radius: Radii::GRAPHITE.card.into(),
            ..Border::default()
        },
        shadow,
        ..container::Style::default()
    }
}

/// A key cap: `fill` with `ink` text inside a one-pixel `line`.
pub fn key_cap_face(
    fill: Color,
    ink: Color,
    line: Color,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        text_color: Some(ink),
        border: Border {
            width: 1.0,
            color: line,
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The frame of a shortcut chip: the weak fill inside the strong line of
/// the active palette.
pub fn shortcut_chip_frame(theme: &Theme) -> container::Style {
    let palette = theme.palette();
    container::Style {
        background: Some(Background::Color(palette.background.weak.color)),
        border: Border {
            width: 1.0,
            color: palette.background.strong.color,
            radius: CHIP_RADIUS.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The ink of a shortcut chip: the weak surface's text, or the warning hue.
pub fn shortcut_chip_ink(warning: bool) -> impl Fn(&Theme) -> text::Style + 'static {
    move |theme: &Theme| {
        let palette = theme.palette();
        text::Style {
            color: Some(if warning {
                palette.warning.base.color
            } else {
                palette.background.weak.text
            }),
            selection: None,
        }
    }
}

/// `frame` with its edge in `err` while `refused`.
pub fn edge_on_refusal(
    frame: impl Fn(&Theme) -> container::Style + 'static,
    refused: bool,
    err: Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| {
        let mut style = frame(theme);
        if refused {
            style.border.color = err;
        }
        style
    }
}

/// A bare glyph button: no fill at rest, the `hover` wash while hovered or
/// pressed, corners of `radius` (square corners: [`super::button::hover_press_fill`];
/// with an ink: [`super::note_face::hover_row`]).
pub fn hover_press_round(
    hover: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(hover)),
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A card that is a button: `fill` with `ink` text inside a one-pixel
/// `edge`, corners of `radius`, whatever the status (with no fill:
/// [`super::library_faces::outlined_card_button`]).
pub fn filled_card_button(
    fill: Color,
    ink: Color,
    edge: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _| button::Style {
        background: Some(Background::Color(fill)),
        text_color: ink,
        border: Border {
            width: 1.0,
            color: edge,
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A small outlined button: `fill` at rest, `hover` while hovered or
/// pressed, `ink` text inside a one-pixel `line`, the small corner.
pub fn small_outline(
    fill: Color,
    hover: Color,
    line: Color,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: Some(Background::Color(
            if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                hover
            } else {
                fill
            },
        )),
        text_color: ink,
        border: Border {
            width: 1.0,
            color: line,
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// `c` with its alpha scaled by `alpha`.
fn faded(c: Color, alpha: f32) -> Color {
    Color {
        a: c.a * alpha,
        ..c
    }
}

/// A rimmed button (a dialog button of the keymap page, a floating link):
/// `fill` with `hover` and `pressed` fills, `ink` text and a one-pixel
/// `edge`, all faded by `disabled_alpha` while disabled ([`NEVER_FADED`]
/// keeps them); corners of `radius`.
pub fn faded_button(
    fill: Color,
    hover: Color,
    pressed: Color,
    ink: Color,
    edge: Color,
    radius: f32,
    disabled_alpha: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let (bg, alpha) = match status {
            button::Status::Hovered => (hover, 1.0),
            button::Status::Pressed => (pressed, 1.0),
            button::Status::Disabled => (fill, disabled_alpha),
            button::Status::Active => (fill, 1.0),
        };
        button::Style {
            background: Some(Background::Color(faded(bg, alpha))),
            text_color: faded(ink, alpha),
            border: Border {
                width: 1.0,
                color: faded(edge, alpha),
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// The Graphite slider: `accent` fill on a `rail`, a `knob` ringed in the
/// accent.
pub fn rail_slider(
    accent: Color,
    rail: Color,
    knob: Color,
    rail_width: f32,
    knob_radius: f32,
    knob_ring: f32,
) -> impl Fn(&Theme, slider::Status) -> slider::Style + 'static {
    move |_, _| slider::Style {
        rail: slider::Rail {
            backgrounds: (Background::Color(accent), Background::Color(rail)),
            width: rail_width,
            border: Border {
                radius: (rail_width / 2.0).into(),
                ..Border::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle {
                radius: knob_radius,
            },
            background: Background::Color(knob),
            border_width: knob_ring,
            border_color: accent,
        },
    }
}

/// An inline editor: `fill` inside an `edge` of `width`, corners of
/// `radius`, `ink` for the value and the hint, the selection in `selection`
/// at a third of its alpha.
pub fn inline_field(
    fill: Color,
    edge: Color,
    width: f32,
    radius: f32,
    ink: Color,
    selection: Color,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |_: &Theme, _| text_input::Style {
        background: Background::Color(fill),
        border: Border {
            color: edge,
            width,
            radius: radius.into(),
            ..Border::default()
        },
        placeholder: ink,
        value: ink,
        selection: Color {
            a: SELECTION_ALPHA,
            ..selection
        },
    }
}

/// An inline cell editor of a table: plain text at rest, a field when
/// focused, an error edge while `invalid`. At rest on the drop target's
/// `selected` fill (`on_selected`) its text takes the `selected` inks.
pub fn cell_field(
    tokens: &ThemeTokens,
    invalid: bool,
    on_selected: bool,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    let r = resolve(tokens);
    let (field, accent, error, ink, hint) = (
        r.field,
        ti(tokens.accent),
        ti(tokens.error),
        ti(tokens.text),
        r.ink4,
    );
    let (on_ink, on_hint) = (r.selected_ink, r.selected_ink_muted);
    move |_: &Theme, status: text_input::Status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        let (background, line, inks) = match (invalid, focused) {
            (true, _) => (Background::Color(field), error, (ink, hint)),
            (false, true) => (Background::Color(field), accent, (ink, hint)),
            (false, false) => (
                Background::Color(Color::TRANSPARENT),
                Color::TRANSPARENT,
                if on_selected {
                    (on_ink, on_hint)
                } else {
                    (ink, hint)
                },
            ),
        };
        text_input::Style {
            background,
            border: Border {
                width: 1.0,
                color: line,
                radius: Radii::GRAPHITE.control.into(),
                ..Border::default()
            },
            placeholder: inks.1,
            value: inks.0,
            selection: Color { a: 0.3, ..accent },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grey hint stays neutral: the muted ink is between the text and the
    /// page on every channel.
    #[test]
    fn the_muted_ink_sits_between_text_and_page() {
        let theme = Theme::Dark;
        let palette = theme.palette();
        let (text, page) = (palette.background.base.text, palette.background.base.color);
        let muted = muted_color(&theme);
        assert!(muted.r >= text.r.min(page.r) && muted.r <= text.r.max(page.r));
        assert_eq!(palette_muted_text(&theme).color, Some(muted));
    }

    /// A row's rule is its bottom side only, and the fill is optional.
    #[test]
    fn a_rule_under_draws_only_the_bottom_line() {
        use crate::kit::library_faces::ruled_band;
        let line = Color::from_rgb(0.5, 0.5, 0.5);
        let bare = ruled_band(None, None, line, true)(&Theme::Dark);
        assert_eq!(bare.background, None);
        assert_eq!(bare.border.width, 0.0);
        assert_eq!(bare.border.bottom.width, Some(1.0));
        let filled = ruled_band(Some(Color::WHITE), None, line, true)(&Theme::Dark);
        assert_eq!(filled.background, Some(Background::Color(Color::WHITE)));
    }

    /// The outline keeps its width and radius, and a refused frame takes the
    /// error edge only while refused.
    #[test]
    fn an_outline_keeps_its_line_and_a_refusal_recolours_it() {
        let edge = Color::from_rgb(0.2, 0.2, 0.2);
        let err = Color::from_rgb(0.9, 0.1, 0.1);
        let frame = framed_with_width(None, edge, 2.0, 5.0);
        assert_eq!(frame(&Theme::Dark).border.width, 2.0);
        assert_eq!(
            edge_on_refusal(framed_with_width(None, edge, 1.0, 5.0), true, err)(&Theme::Dark)
                .border
                .color,
            err
        );
        assert_eq!(
            edge_on_refusal(framed_with_width(None, edge, 1.0, 5.0), false, err)(&Theme::Dark)
                .border
                .color,
            edge
        );
    }

    /// The wash shows only under the pointer; the faded button dims every
    /// part while disabled.
    #[test]
    fn the_wash_shows_under_the_pointer_and_a_disabled_button_fades() {
        let wash = hover_press_round(Color::WHITE, 2.0);
        assert_eq!(wash(&Theme::Dark, button::Status::Active).background, None);
        assert_eq!(
            wash(&Theme::Dark, button::Status::Pressed).background,
            Some(Background::Color(Color::WHITE))
        );
        let face = faded_button(
            Color::WHITE,
            Color::WHITE,
            Color::WHITE,
            Color::BLACK,
            Color::BLACK,
            2.0,
            0.5,
        );
        let off = face(&Theme::Dark, button::Status::Disabled);
        assert_eq!(off.text_color.a, 0.5);
        assert_eq!(off.border.color.a, 0.5);
    }

    /// A never-faded rimmed button (a floating link) takes the hover and
    /// pressed fills, keeps its rim, and rests on its fill while disabled.
    #[test]
    fn a_never_faded_button_keeps_its_rest_fill() {
        let rest = Color::from_rgb(0.2, 0.4, 0.6);
        let rim = Color::from_rgb(0.9, 0.8, 0.7);
        let f = faded_button(rest, Color::WHITE, Color::BLACK, rim, rim, 2.0, NEVER_FADED);
        let fill = |status| f(&Theme::Dark, status).background;
        assert_eq!(fill(button::Status::Active), Some(Background::Color(rest)));
        assert_eq!(
            fill(button::Status::Disabled),
            Some(Background::Color(rest))
        );
        assert_eq!(
            fill(button::Status::Hovered),
            Some(Background::Color(Color::WHITE))
        );
        assert_eq!(
            fill(button::Status::Pressed),
            Some(Background::Color(Color::BLACK))
        );
        assert_eq!(f(&Theme::Dark, button::Status::Active).border.color, rim);
    }

    /// The bare entry is transparent and unframed; the inline field keeps its
    /// edge and a third-alpha selection.
    #[test]
    fn the_entries_keep_their_frames() {
        let entry = crate::kit::form::frameless_input(Color::BLACK, Color::WHITE, Color::WHITE);
        let bare = entry(&Theme::Dark, text_input::Status::Active);
        assert_eq!(bare.border.width, 0.0);
        assert_eq!(bare.selection.a, 0.4);
        let edge = Color::from_rgb(0.1, 0.2, 0.3);
        let inline = inline_field(Color::WHITE, edge, 1.0, 4.0, Color::BLACK, Color::WHITE)(
            &Theme::Dark,
            text_input::Status::Active,
        );
        assert_eq!(inline.border.color, edge);
        assert_eq!(inline.selection.a, 0.3);
    }

    /// The palette faces read the active theme: the warning hue, the danger
    /// fill (stronger under the pointer), the page and the chip frame.
    #[test]
    fn the_palette_faces_read_the_theme() {
        let theme = Theme::Dark;
        let palette = theme.palette();
        assert_eq!(
            palette_warning_text(&theme).color,
            Some(palette.warning.base.color)
        );
        let rest = palette_danger_button(&theme, button::Status::Active);
        let hot = palette_danger_button(&theme, button::Status::Hovered);
        assert_eq!(
            rest.background,
            Some(Background::Color(palette.danger.base.color))
        );
        assert_eq!(
            hot.background,
            Some(Background::Color(palette.danger.strong.color))
        );
        assert_eq!(
            page_fill(&theme).background,
            Some(Background::Color(palette.background.base.color))
        );
        let chip = shortcut_chip_frame(&theme);
        assert_eq!(chip.border.color, palette.background.strong.color);
        assert_eq!(
            shortcut_chip_ink(true)(&theme).color,
            Some(palette.warning.base.color)
        );
        assert_eq!(
            shortcut_chip_ink(false)(&theme).color,
            Some(palette.background.weak.text)
        );
    }

    /// The cards keep their fill, ink and one-pixel edge; the small outline
    /// takes its hover fill under the pointer.
    #[test]
    fn the_cards_keep_their_fill_ink_and_edge() {
        let (fill, ink, edge) = (Color::WHITE, Color::BLACK, Color::from_rgb(0.3, 0.3, 0.3));
        let card = raised_card(fill, ink, edge, Shadow::default())(&Theme::Dark);
        assert_eq!(card.text_color, Some(ink));
        assert_eq!(card.border.radius, Radii::GRAPHITE.card.into());
        let cap = key_cap_face(fill, ink, edge, 3.0)(&Theme::Dark);
        assert_eq!((cap.border.color, cap.border.width), (edge, 1.0));
        let card_button = filled_card_button(fill, ink, edge, 6.0);
        let face = card_button(&Theme::Dark, button::Status::Hovered);
        assert_eq!(face.background, Some(Background::Color(fill)));
        assert_eq!(face.text_color, ink);
        let outline = small_outline(fill, ink, edge, ink);
        assert_eq!(
            outline(&Theme::Dark, button::Status::Hovered).background,
            Some(Background::Color(ink))
        );
        assert_eq!(
            outline(&Theme::Dark, button::Status::Active).background,
            Some(Background::Color(fill))
        );
    }

    /// A cell editor is bare at rest, a field while focused, and takes the
    /// error edge while invalid.
    #[test]
    fn a_cell_field_is_bare_until_focused() {
        use signex_types::theme::{ThemeId, theme_tokens};
        let t = theme_tokens(ThemeId::GraphiteDark);
        let rest = cell_field(&t, false, false)(&Theme::Dark, text_input::Status::Active);
        assert_eq!(rest.background, Background::Color(Color::TRANSPARENT));
        let focused = text_input::Status::Focused { is_hovered: false };
        let open = cell_field(&t, false, false)(&Theme::Dark, focused);
        assert_eq!(open.border.color, ti(t.accent));
        let bad = cell_field(&t, true, false)(&Theme::Dark, text_input::Status::Active);
        assert_eq!(bad.border.color, ti(t.error));
    }

    /// The slider's rail is round and its knob rings in the accent.
    #[test]
    fn the_slider_rings_its_knob_in_the_accent() {
        let accent = Color::from_rgb(0.8, 0.4, 0.1);
        let face = rail_slider(accent, Color::BLACK, Color::WHITE, 4.0, 7.0, 2.0);
        let style = face(&Theme::Dark, slider::Status::Active);
        assert_eq!(style.handle.border_color, accent);
        assert_eq!(style.rail.width, 4.0);
    }
}
