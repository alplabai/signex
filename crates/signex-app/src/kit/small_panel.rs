//! Faces and measures the small panels share (the library row, the net
//! class list, the selection filter, a part list, the document options):
//! an outlined button that fades while off, a text link, a list row washed
//! on hover, a ghost button that mutes its label while disabled and the
//! row a hovered callout lights.

use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Padding, Theme};
use signex_types::theme::ThemeTokens;

use super::inset;
use crate::panels::form_look::FormLook;
use crate::styles::radii::Radii;
use crate::styles::tokens::{Overlay, composite_over, overlay, resolve};
use crate::styles::{HAIRLINE, dimmed_button, ti};

/// Gap between the lines of an empty-state card (title, body, caption).
pub const EMPTY_CARD_LINE_GAP: f32 = 6.0;

/// Padding above and below the Document Options header.
pub const DOCUMENT_HEAD_PAD_Y: f32 = 10.0;

/// Alpha of the white wash under a hovered part row.
const PART_ROW_HOVER_ALPHA: f32 = 0.04;

/// Padding of a ghost icon button (Undo, Redo): 4 above and below, 6 at the
/// sides.
pub fn icon_ghost_pad() -> Padding {
    inset::xy(6.0, 4.0)
}

/// A small outlined button (Pick…): the field fill, a hairline in the
/// border token, the small radius, a hover wash; faded as a whole while
/// disabled.
pub fn outlined_fading(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let fill = resolve(tokens).field;
    let (ink, edge) = (ti(tokens.text), ti(tokens.border));
    let hover = composite_over(overlay(tokens, Overlay::Hover), fill);
    move |_: &Theme, status: button::Status| {
        let style = button::Style {
            background: Some(Background::Color(match status {
                button::Status::Hovered | button::Status::Pressed => hover,
                _ => fill,
            })),
            text_color: ink,
            border: Border {
                width: HAIRLINE,
                color: edge,
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..button::Style::default()
        };
        if status == button::Status::Disabled {
            dimmed_button(style)
        } else {
            style
        }
    }
}

/// A kind toggle's face: the field fill (sunken on hover while `live`), a
/// `line` hairline at the control radius, faded as a whole while not `on`.
pub fn toggle_face(
    tokens: &ThemeTokens,
    on: bool,
    live: bool,
    line: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let (fill, hover, ink) = (r.field, r.sunken, ti(tokens.text));
    move |_: &Theme, status: button::Status| {
        let hovered = live && matches!(status, button::Status::Hovered);
        let style = button::Style {
            background: Some(Background::Color(if hovered { hover } else { fill })),
            text_color: ink,
            border: Border {
                width: HAIRLINE,
                radius: Radii::GRAPHITE.control.into(),
                color: line,
                ..Border::default()
            },
            ..button::Style::default()
        };
        if on { style } else { dimmed_button(style) }
    }
}

/// A bare text link: `ink` at rest, `hot` while hovered or pressed.
pub fn text_link(
    ink: Color,
    hot: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        text_color: if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            hot
        } else {
            ink
        },
        ..button::Style::default()
    }
}

/// A part row of a tree: `active` fill while it is the open part, a faint
/// white wash while hovered, bare otherwise; the text is `ink`.
pub fn part_row(
    active: Option<Color>,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: if let Some(fill) = active {
            Some(Background::Color(fill))
        } else if matches!(status, button::Status::Hovered) {
            Some(Background::Color(Color::from_rgba(
                1.0,
                1.0,
                1.0,
                PART_ROW_HOVER_ALPHA,
            )))
        } else {
            None
        },
        border: Border::default(),
        text_color: ink,
        ..button::Style::default()
    }
}

/// The form ghost button; a disabled one loses its hover and mutes its
/// label to the faint ink.
pub fn muting_ghost(theme: &Theme, status: button::Status) -> button::Style {
    let mut style = super::form_face::ghost_face(theme, status);
    if status == button::Status::Disabled {
        style.text_color = FormLook::of(theme).ink4;
    }
    style
}

/// The form text input on a clear fill, laid over a field that is the real
/// box (a pick list): the edge shows only while focused or refusing
/// (`error` is the refusal's ink).
pub fn clear_over_field(
    error: Option<Color>,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |theme: &Theme, status: text_input::Status| {
        let mut face = crate::panels::form_look::refusable_input_style(error)(theme, status);
        face.background = Background::Color(Color::TRANSPARENT);
        let is_focused = matches!(status, text_input::Status::Focused { .. });
        if error.is_none() && !is_focused {
            face.border.color = Color::TRANSPARENT;
        }
        face
    }
}

/// A field row's ground: the form's hover-link glow while `lit`, nothing
/// otherwise.
pub fn lit_row(lit: bool) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| container::Style {
        background: lit.then(|| Background::Color(FormLook::of(theme).selected_hover)),
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::theme::{ThemeId, theme_tokens};

    fn dark() -> ThemeTokens {
        theme_tokens(ThemeId::GraphiteDark)
    }

    /// The outlined button fades only while disabled.
    #[test]
    fn the_outlined_button_fades_while_disabled() {
        let face = outlined_fading(&dark());
        let live = face(&Theme::Dark, button::Status::Active);
        let off = face(&Theme::Dark, button::Status::Disabled);
        assert_eq!(live.border.width, HAIRLINE);
        assert!(off.text_color.a < live.text_color.a);
    }

    /// A toggle that is off fades; one that is on and not live ignores hover.
    #[test]
    fn a_toggle_fades_off_and_ignores_hover_when_not_live() {
        let t = dark();
        let on = toggle_face(&t, true, false, Color::BLACK);
        let off = toggle_face(&t, false, false, Color::BLACK);
        let rest = on(&Theme::Dark, button::Status::Active);
        assert_eq!(on(&Theme::Dark, button::Status::Hovered), rest);
        assert!(off(&Theme::Dark, button::Status::Active).text_color.a < rest.text_color.a);
    }

    /// A link takes its hot ink under the pointer only.
    #[test]
    fn a_link_is_hot_under_the_pointer() {
        let link = text_link(Color::BLACK, Color::WHITE);
        assert_eq!(
            link(&Theme::Dark, button::Status::Active).text_color,
            Color::BLACK
        );
        assert_eq!(
            link(&Theme::Dark, button::Status::Pressed).text_color,
            Color::WHITE
        );
    }

    /// The open part row is filled, a hovered one washed, a resting one bare.
    #[test]
    fn a_part_row_is_filled_washed_or_bare() {
        let open = part_row(Some(Color::BLACK), Color::WHITE);
        assert_eq!(
            open(&Theme::Dark, button::Status::Active).background,
            Some(Background::Color(Color::BLACK))
        );
        let shut = part_row(None, Color::WHITE);
        assert!(
            shut(&Theme::Dark, button::Status::Hovered)
                .background
                .is_some()
        );
        assert!(
            shut(&Theme::Dark, button::Status::Active)
                .background
                .is_none()
        );
    }

    /// An idle box over a field draws no edge; a refusing one draws the error's.
    #[test]
    fn a_box_over_a_field_edges_only_when_refusing_or_focused() {
        let idle = clear_over_field(None)(&Theme::Dark, text_input::Status::Active);
        assert_eq!(idle.border.color, Color::TRANSPARENT);
        let refused = clear_over_field(Some(Color::BLACK))(&Theme::Dark, text_input::Status::Active);
        assert_eq!(refused.border.color, Color::BLACK);
    }

    /// A disabled ghost mutes its label; a lit row has a ground, an unlit one none.
    #[test]
    fn a_disabled_ghost_mutes_and_only_a_lit_row_glows() {
        let live = muting_ghost(&Theme::Dark, button::Status::Active);
        let off = muting_ghost(&Theme::Dark, button::Status::Disabled);
        assert_ne!(live.text_color, off.text_color);
        assert!(lit_row(true)(&Theme::Dark).background.is_some());
        assert!(lit_row(false)(&Theme::Dark).background.is_none());
    }
}
