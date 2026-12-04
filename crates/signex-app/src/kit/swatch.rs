//! The colour field of a Properties form: the swatch, the preset popover and
//! the inline palette. Colours cross as `[u8; 4]` RGBA; each face reads the
//! Graphite form look ([`FormLook`]) from the theme at draw time.

use iced::widget::{button, container, svg, text, text_input};
use iced::{Background, Border, Color, Padding, Theme};

use crate::panels::form_look::{self, FormLook};
use crate::panels::graphite::PROPERTY_FIELD_RADIUS;
use crate::styles::{Radii, Spacing};

const SP: Spacing = Spacing::DEFAULT;

/// Gap between the rows of the inline palette.
pub const PALETTE_GAP: f32 = 6.0;
/// Corner radius of a swatch of the inline palette.
const INLINE_SWATCH_RADIUS: f32 = 2.0;
/// Corner radius of the inline palette's panel.
const PALETTE_PANEL_RADIUS: f32 = 4.0;

/// `rgba` as an iced colour (the alpha in 0..=255).
pub fn from_rgba(rgba: [u8; 4]) -> Color {
    Color::from_rgba8(rgba[0], rgba[1], rgba[2], f32::from(rgba[3]) / 255.0)
}

/// The colour a field previews: `current`, or a muted translucent grey.
pub fn preview(current: Option<[u8; 4]>) -> Color {
    current
        .map(|c| {
            Color::from_rgba(
                c[0] as f32 / 255.0,
                c[1] as f32 / 255.0,
                c[2] as f32 / 255.0,
                c[3] as f32 / 255.0,
            )
        })
        .unwrap_or(Color::from_rgba(0.5, 0.5, 0.5, 0.4))
}

/// An opaque preset as an iced colour.
pub fn opaque(rgb: [u8; 3]) -> Color {
    Color::from_rgb(
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
    )
}

/// Ink of the inline palette's action buttons.
pub fn action_ink() -> Color {
    Color::from_rgb(0.92, 0.92, 0.94)
}

/// Padding of the inline field's swatch button.
pub fn inline_button_pad() -> Padding {
    Padding::from([SP.xs, 6.0])
}

/// Padding of the inline palette column.
pub fn palette_pad() -> Padding {
    Padding::from([6.0, SP.m])
}

/// Padding of an inline palette action button.
pub fn action_pad() -> Padding {
    Padding::from([SP.s, 10.0])
}

/// The 18 px swatch of the inline field: `color` inside an `edge` hairline.
pub fn inline_swatch(color: Color, edge: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            width: 1.0,
            color: edge,
            radius: INLINE_SWATCH_RADIUS.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A cell of the inline palette: `color` inside an `edge` hairline.
pub fn inline_cell(
    color: Color,
    edge: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _| button::Style {
        background: Some(Background::Color(color)),
        border: Border {
            width: 1.0,
            color: edge,
            radius: INLINE_SWATCH_RADIUS.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The inline palette's panel: a dark fill inside an `edge` hairline.
pub fn palette_panel(edge: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(Color::from_rgb(0.16, 0.16, 0.18))),
        border: Border {
            width: 1.0,
            color: edge,
            radius: PALETTE_PANEL_RADIUS.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// Ink of a caption in the form look.
pub fn ink_text(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(FormLook::of(theme).ink),
        ..Default::default()
    }
}

/// Muted ink of a popover caption.
pub fn muted_text(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(FormLook::of(theme).ink3),
        ..Default::default()
    }
}

/// The small swatch in the Color field: the colour, or the field fill with a
/// strong hairline for the theme default.
pub fn field_swatch(current: Option<[u8; 4]>) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| {
        let l = FormLook::of(theme);
        container::Style {
            background: Some(Background::Color(current.map_or(l.field, from_rgba))),
            border: Border {
                width: 1.0,
                color: l.line_strong,
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..container::Style::default()
        }
    }
}

/// The hex text box inside the field: no frame of its own, the field draws it.
pub fn bare_input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        ..form_look::text_input_style(theme, status)
    }
}

/// A swatch or chevron button of the field: no fill or frame.
pub fn bare_button(_: &Theme, _: button::Status) -> button::Style {
    button::Style::default()
}

/// The chevron of the Color field in the faint ink.
pub fn chevron_ink(theme: &Theme, _: svg::Status) -> svg::Style {
    svg::Style {
        color: Some(FormLook::of(theme).ink4),
        ..Default::default()
    }
}

/// The frame of the Color field: the field fill inside a hairline that is
/// the danger colour while the typed code is refused, the accent while the
/// popover is open.
pub fn field_frame(
    is_refused: bool,
    is_open: bool,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |theme: &Theme| {
        let l = FormLook::of(theme);
        let edge = if is_refused {
            theme.palette().danger.base.color
        } else if is_open {
            l.accent
        } else {
            l.line
        };
        container::Style {
            background: Some(Background::Color(l.field)),
            text_color: Some(l.ink),
            border: Border {
                width: 1.0,
                radius: PROPERTY_FIELD_RADIUS.into(),
                color: edge,
                ..Border::default()
            },
            ..container::Style::default()
        }
    }
}

/// A row of the popover menu (Custom…, Reset): lit on hover while `is_live`,
/// in the faint ink otherwise.
pub fn menu_row(is_live: bool) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme: &Theme, status| {
        let l = FormLook::of(theme);
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: (hovered && is_live).then_some(Background::Color(l.sunken)),
            text_color: if is_live { l.ink } else { l.ink4 },
            border: Border {
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A preset swatch of the popover: its colour, an accent edge when current,
/// a thicker edge when current or hovered.
pub fn preset_swatch(
    rgba: [u8; 4],
    is_current: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme: &Theme, status| {
        let l = FormLook::of(theme);
        let hovered = matches!(status, button::Status::Hovered);
        button::Style {
            background: Some(Background::Color(from_rgba(rgba))),
            border: Border {
                width: if is_current || hovered { 2.0 } else { 1.0 },
                color: if is_current { l.accent } else { l.line_strong },
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// The hairline rule of the popover.
pub fn popover_rule(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(FormLook::of(theme).line)),
        ..container::Style::default()
    }
}

/// The popover's card: raised fill inside a hairline at the card radius.
pub fn popover_card(theme: &Theme) -> container::Style {
    let l = FormLook::of(theme);
    container::Style {
        background: Some(Background::Color(l.raised)),
        border: Border {
            width: 1.0,
            color: l.line,
            radius: Radii::GRAPHITE.card.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Colours convert as the field always did; no colour previews as the
    /// translucent grey.
    #[test]
    fn colours_convert_and_a_missing_one_previews_grey() {
        assert_eq!(from_rgba([255, 0, 0, 255]), Color::from_rgba(1.0, 0.0, 0.0, 1.0));
        assert_eq!(preview(None), Color::from_rgba(0.5, 0.5, 0.5, 0.4));
        assert_eq!(
            preview(Some([255, 255, 255, 255])),
            Color::from_rgba(1.0, 1.0, 1.0, 1.0)
        );
        assert_eq!(opaque([0, 0, 0]), Color::BLACK);
    }

    /// The field frame's edge is danger, accent or hairline, in that order.
    #[test]
    fn the_field_frame_edge_follows_its_state() {
        let theme = Theme::Dark;
        let l = FormLook::of(&theme);
        assert_eq!(field_frame(false, false)(&theme).border.color, l.line);
        assert_eq!(field_frame(false, true)(&theme).border.color, l.accent);
        assert_eq!(
            field_frame(true, true)(&theme).border.color,
            theme.palette().danger.base.color
        );
    }

    /// A menu row lights only when live and hovered; a current preset has
    /// the 2 px accent edge.
    #[test]
    fn menu_rows_and_presets_follow_their_state() {
        let theme = Theme::Dark;
        let l = FormLook::of(&theme);
        assert!(
            menu_row(true)(&theme, button::Status::Hovered)
                .background
                .is_some()
        );
        assert!(
            menu_row(false)(&theme, button::Status::Hovered)
                .background
                .is_none()
        );
        let on = preset_swatch([1, 2, 3, 255], true)(&theme, button::Status::Active);
        assert_eq!(on.border.width, 2.0);
        assert_eq!(on.border.color, l.accent);
    }
}
