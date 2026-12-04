//! Faces of the Preferences dialog: text inks, the danger button, the hover
//! wash of a glyph button, the cards and frames its pages draw, and the
//! inline text fields. Colours come in resolved from the theme tokens, or
//! from the iced palette where the face follows the active theme.

use iced::widget::{button, container, slider, text, text_input};
use iced::{Background, Border, Color, Padding, Shadow, Theme};

use crate::styles::tokens::resolve;
use crate::styles::{Radii, Spacing, chrome_px, ti};
use signex_types::theme::ThemeTokens;

const SP: Spacing = Spacing::DEFAULT;

/// How far the hint ink sits from the text toward the page.
const MUTED_TOWARD_PAGE: f32 = 0.45;
/// Corner of the danger button.
const DANGER_RADIUS: f32 = 3.0;
/// Corner of the shortcut chip.
const CHIP_RADIUS: f32 = 3.0;
/// Alpha of a selection in an inline field.
const SELECTION_ALPHA: f32 = 0.3;
/// Alpha of a selection in a bare entry.
const ENTRY_SELECTION_ALPHA: f32 = 0.4;

/// Padding of a banner's content: the medium step above and below, the
/// mock's 10 px at the sides.
pub fn banner_pad() -> Padding {
    Padding::from([SP.m, chrome_px(10.0 * 11.0 / 12.0)])
}

/// Primary body text: the theme's readable text colour on the base surface.
pub fn text_primary(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(theme.palette().background.base.text),
        selection: None,
    }
}

/// Muted text: a neutral grey between the text and the page.
pub fn text_muted(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(muted_color(theme)),
        selection: None,
    }
}

/// Warning text, from the palette's caution hue.
pub fn text_warning(theme: &Theme) -> text::Style {
    text::Style {
        color: Some(theme.palette().warning.base.color),
        selection: None,
    }
}

/// Destructive button: the theme danger fill with its contrast text.
pub fn danger_button_style(theme: &Theme, status: button::Status) -> button::Style {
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

/// `fill` (if any) with a one-pixel line under it and nothing else (a table
/// row, a header, an error line).
pub fn rule_under(
    fill: Option<Color>,
    line: Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: fill.map(Background::Color),
        border: Border {
            color: line,
            bottom: iced::border::Side::default().width(1.0),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// `fill` (if any) inside an `edge` line of `width`, corners of `radius`.
pub fn outlined(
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
/// pressed, corners of `radius`.
pub fn wash_button(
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

/// [`wash_button`] with `ink` for the label.
pub fn wash_button_inked(
    hover: Color,
    ink: Color,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let face = wash_button(hover, radius);
    move |theme: &Theme, status: button::Status| button::Style {
        text_color: ink,
        ..face(theme, status)
    }
}

/// A card that is a button: `fill` with `ink` text inside a one-pixel
/// `edge`, corners of `radius`, whatever the status.
pub fn card_button(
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

/// A text link: `ink` text on no fill.
pub fn text_link(ink: Color) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _| button::Style {
        background: None,
        text_color: ink,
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

/// A dialog button of the keymap page: `fill` with `hover` and `pressed`
/// fills, `ink` text and an `edge`, all faded by `disabled_alpha` while
/// disabled; corners of `radius`.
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

/// A bare entry inside a frame: no fill or edge, `hint` for the
/// placeholder, `ink` for the value.
pub fn bare_entry(
    hint: Color,
    ink: Color,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style + 'static {
    move |_: &Theme, _| text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        placeholder: hint,
        value: ink,
        selection: Color {
            a: ENTRY_SELECTION_ALPHA,
            ..ink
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
        let (text, page) = (
            palette.background.base.text,
            palette.background.base.color,
        );
        let muted = muted_color(&theme);
        assert!(muted.r >= text.r.min(page.r) && muted.r <= text.r.max(page.r));
        assert_eq!(text_muted(&theme).color, Some(muted));
    }

    /// A row's rule is its bottom side only, and the fill is optional.
    #[test]
    fn a_rule_under_draws_only_the_bottom_line() {
        let line = Color::from_rgb(0.5, 0.5, 0.5);
        let bare = rule_under(None, line)(&Theme::Dark);
        assert_eq!(bare.background, None);
        assert_eq!(bare.border.width, 0.0);
        assert_eq!(bare.border.bottom.width, Some(1.0));
        let filled = rule_under(Some(Color::WHITE), line)(&Theme::Dark);
        assert_eq!(filled.background, Some(Background::Color(Color::WHITE)));
    }

    /// The outline keeps its width and radius, and a refused frame takes the
    /// error edge only while refused.
    #[test]
    fn an_outline_keeps_its_line_and_a_refusal_recolours_it() {
        let edge = Color::from_rgb(0.2, 0.2, 0.2);
        let err = Color::from_rgb(0.9, 0.1, 0.1);
        let frame = outlined(None, edge, 2.0, 5.0);
        assert_eq!(frame(&Theme::Dark).border.width, 2.0);
        assert_eq!(
            edge_on_refusal(outlined(None, edge, 1.0, 5.0), true, err)(&Theme::Dark)
                .border
                .color,
            err
        );
        assert_eq!(
            edge_on_refusal(outlined(None, edge, 1.0, 5.0), false, err)(&Theme::Dark)
                .border
                .color,
            edge
        );
    }

    /// The wash shows only under the pointer; the faded button dims every
    /// part while disabled.
    #[test]
    fn the_wash_shows_under_the_pointer_and_a_disabled_button_fades() {
        let wash = wash_button(Color::WHITE, 2.0);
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

    /// The bare entry is transparent and unframed; the inline field keeps its
    /// edge and a third-alpha selection.
    #[test]
    fn the_entries_keep_their_frames() {
        let bare = bare_entry(Color::BLACK, Color::WHITE)(&Theme::Dark, text_input::Status::Active);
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
