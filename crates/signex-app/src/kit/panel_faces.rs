//! Faces the PCB Properties panels (primitive, board, component, room) share:
//! the bound segment flags, a swatch, the lock toggle, the pour menu's button
//! and rows, the opacity slider and the blank via-type picker. Each is a
//! style built from theme tokens, so a panel names what a control is instead
//! of styling it by hand.

use iced::widget::{button, container, pick_list, slider};
use iced::{Background, Border, Color, Theme};
use signex_types::theme::ThemeTokens;
use signex_widgets::dropdown_style::DropdownLook;

use crate::panels::form_look::FormLook;
use crate::styles::tokens::{Overlay, overlay, resolve};
use crate::styles::{HAIRLINE, Radii, Spacing};

const SP: Spacing = Spacing::DEFAULT;

/// The board's own grid swatch (#5C6370, mockup row 93).
pub const GLOBAL_SWATCH: Color = Color::from_rgb(
    0x5C as f32 / 255.0,
    0x63 as f32 / 255.0,
    0x70 as f32 / 255.0,
);
/// Gap between the parts of a fold header's row (chevron and caption).
pub const FOLD_HEADER_GAP: f32 = 6.0;
/// Side padding of a fold header's row.
pub const FOLD_HEADER_PAD_X: f32 = 8.0;

/// A segment cell's style with its three flags (chosen, live, disabled)
/// bound, so `style` draws `(theme, status)`.
pub fn segment_flags(
    is_on: bool,
    is_live: bool,
    is_disabled: bool,
    style: fn(&Theme, bool, bool, bool, button::Status) -> button::Style,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme: &Theme, status| style(theme, is_on, is_live, is_disabled, status)
}

/// A swatch: `fill` inside an `edge` of `width` at `radius`.
pub fn swatch(
    fill: Color,
    edge: Color,
    width: f32,
    radius: f32,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_: &Theme| container::Style {
        background: Some(Background::Color(fill)),
        border: Border {
            width,
            color: edge,
            radius: radius.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A square lock toggle: the `on_fill` while `locked`, else the `hover`
/// wash under the pointer, at the control radius.
pub fn lock_toggle(
    locked: bool,
    on_fill: Color,
    hover: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status| button::Style {
        background: if locked {
            Some(Background::Color(on_fill))
        } else {
            matches!(status, button::Status::Hovered).then_some(Background::Color(hover))
        },
        border: Border {
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The ⋯ icon button: no frame at rest, the hover fill, and the `selected`
/// fill while its menu is open.
pub fn menu_toggle(
    tokens: &ThemeTokens,
    is_open: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let (soft, soft_ink, ink3) = (r.selected, r.selected_ink, r.ink3);
    let hover = overlay(tokens, Overlay::Hover);
    move |_: &Theme, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = if is_open {
            Some(soft)
        } else if hovered {
            Some(hover)
        } else {
            None
        };
        button::Style {
            background: background.map(Background::Color),
            text_color: if is_open { soft_ink } else { ink3 },
            border: Border {
                radius: Radii::GRAPHITE.control.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A menu row: ink text, the hover overlay while hovered or pressed; greyed
/// when its button is disabled. (A row that lights the sunken fill and greys
/// by a flag is [`super::swatch::sunken_menu_row`].)
pub fn overlay_menu_row(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let (ink, ink4) = (crate::styles::ti(tokens.text), resolve(tokens).ink4);
    let hover = overlay(tokens, Overlay::Hover);
    move |_: &Theme, status| button::Style {
        background: matches!(status, button::Status::Hovered | button::Status::Pressed)
            .then_some(Background::Color(hover)),
        text_color: if status == button::Status::Disabled {
            ink4
        } else {
            ink
        },
        border: Border {
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The Graphite slider: an accent fill on the strong rule, a raised handle
/// ringed in the accent; the faint ink while it cannot move.
pub fn form_slider(editable: bool) -> impl Fn(&Theme, slider::Status) -> slider::Style + 'static {
    move |theme: &Theme, _| {
        let l = FormLook::of(theme);
        let lit = if editable { l.accent } else { l.ink4 };
        slider::Style {
            rail: slider::Rail {
                backgrounds: (Background::Color(lit), Background::Color(l.line_strong)),
                width: SP.s,
                border: Border {
                    radius: SP.xs.into(),
                    ..Border::default()
                },
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle {
                    radius: SP.s + SP.xs,
                },
                background: Background::Color(l.raised),
                border_width: HAIRLINE,
                border_color: lit,
            },
        }
    }
}

/// A dropdown field whose own text is hidden: the caller draws the label
/// over it.
pub fn blank_pick(theme: &Theme, status: pick_list::Status) -> pick_list::Style {
    pick_list::Style {
        text_color: Color::TRANSPARENT,
        ..DropdownLook::of_theme(theme).field_style(status)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::form_face::bare_input;
    use iced::widget::text_input;

    /// A bare input paints nothing of its own; a swatch is its fill in its
    /// edge.
    #[test]
    fn a_bare_input_is_clear_and_a_swatch_is_a_fill_in_an_edge() {
        let theme = Theme::Dark;
        let s = bare_input(&theme, text_input::Status::Active);
        assert_eq!(s.background, Background::Color(Color::TRANSPARENT));
        assert_eq!(s.border, Border::default());
        let sw = swatch(Color::WHITE, Color::BLACK, 1.5, 3.0)(&theme);
        assert_eq!(sw.background, Some(Background::Color(Color::WHITE)));
        assert_eq!((sw.border.width, sw.border.color), (1.5, Color::BLACK));
        assert_eq!(sw.border.radius, 3.0.into());
    }

    /// The flags reach the style in the order they were given.
    #[test]
    fn segment_flags_pass_the_flags_through() {
        fn probe(_: &Theme, on: bool, live: bool, off: bool, _: button::Status) -> button::Style {
            button::Style {
                text_color: Color::from_rgb(f32::from(on), f32::from(live), f32::from(off)),
                ..button::Style::default()
            }
        }
        let style = segment_flags(true, false, true, probe)(&Theme::Dark, button::Status::Active);
        assert_eq!(style.text_color, Color::from_rgb(1.0, 0.0, 1.0));
    }

    /// The lock toggle fills while locked and washes on hover when not.
    #[test]
    fn the_lock_toggle_fills_when_locked_and_washes_on_hover() {
        let theme = Theme::Dark;
        let on = lock_toggle(true, Color::WHITE, Color::BLACK);
        assert_eq!(
            on(&theme, button::Status::Active).background,
            Some(Background::Color(Color::WHITE))
        );
        let off = lock_toggle(false, Color::WHITE, Color::BLACK);
        assert_eq!(off(&theme, button::Status::Active).background, None);
        assert_eq!(
            off(&theme, button::Status::Hovered).background,
            Some(Background::Color(Color::BLACK))
        );
    }

    /// The slider lights with the accent when it can move and fades when
    /// not.
    #[test]
    fn the_slider_fades_when_it_cannot_move() {
        let theme = Theme::Dark;
        let l = FormLook::of(&theme);
        let status = slider::Status::Active;
        assert_eq!(
            form_slider(true)(&theme, status).handle.border_color,
            l.accent
        );
        assert_eq!(
            form_slider(false)(&theme, status).handle.border_color,
            l.ink4
        );
    }
}
