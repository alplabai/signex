//! Graphite button looks: `primary` fill and ghost. Both use the button
//! radius; the dialog kit picks them for Graphite themes only.

use iced::widget::button;
use iced::{Background, Border, Color, Theme};
use signex_types::theme::ThemeTokens;

use super::radii::Radii;
use super::ti;
use super::tokens::{self, Overlay, composite_over, resolve};

fn fill(c: Color) -> Option<Background> {
    Some(Background::Color(c))
}

fn rounded() -> Border {
    Border {
        radius: Radii::GRAPHITE.button.into(),
        ..Border::default()
    }
}

/// The theme's `primary` / `primary_ink` button. Hover and press darken the
/// fill toward black.
pub fn primary_button(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let (base, ink) = (r.primary, r.primary_ink);
    let black = |a: f32| composite_over(Color { a, ..Color::BLACK }, base);
    let (hover, pressed) = (black(0.08), black(0.16));
    let disabled = composite_over(Color { a: 0.5, ..base }, ti(tokens.panel_bg));
    move |_: &Theme, status: button::Status| button::Style {
        background: fill(match status {
            button::Status::Hovered => hover,
            button::Status::Pressed => pressed,
            button::Status::Disabled => disabled,
            button::Status::Active => base,
        }),
        text_color: ink,
        border: rounded(),
        ..button::Style::default()
    }
}

/// Quiet action ("Decide later"): no fill or border at rest, a hover overlay.
pub fn ghost_button(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let ink = ti(tokens.text);
    let disabled = resolve(tokens).ink4;
    let hover = tokens::overlay(tokens, Overlay::Hover);
    let pressed = tokens::overlay(tokens, Overlay::Pressed);
    move |_: &Theme, status: button::Status| button::Style {
        background: match status {
            button::Status::Hovered => fill(hover),
            button::Status::Pressed => fill(pressed),
            _ => None,
        },
        text_color: if status == button::Status::Disabled {
            disabled
        } else {
            ink
        },
        border: rounded(),
        ..button::Style::default()
    }
}

/// Small bordered button (mockup `btn sm`): field fill, the border token,
/// ink text, the small radius; hover washes the field. Height and padding
/// (22 px, 0 8) are the caller's.
pub fn small_button(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let (field, edge, ink) = (r.field, ti(tokens.border), ti(tokens.text));
    let hover = composite_over(tokens::hover_overlay(tokens), field);
    let disabled = r.ink4;
    move |_: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: fill(if hovered { hover } else { field }),
            text_color: if status == button::Status::Disabled {
                disabled
            } else {
                ink
            },
            border: Border {
                width: 1.0,
                color: edge,
                radius: Radii::GRAPHITE.small.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// Borderless accent-text link button (mockup `btn ghost`): no fill and no
/// border at rest, a hover wash.
pub fn link_button(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = resolve(tokens);
    let (ink, disabled) = (r.accent_text, r.ink4);
    let hover = tokens::overlay(tokens, Overlay::Hover);
    move |_: &Theme, status: button::Status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hovered.then_some(Background::Color(hover)),
            text_color: if status == button::Status::Disabled {
                disabled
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
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `btn sm` is the field fill with a one px border-token edge and the
    /// small radius; the link has no border and the accent-text ink.
    #[test]
    fn small_button_is_bordered_and_the_link_is_not() {
        for &id in signex_types::theme::ThemeId::BUILTINS {
            let tokens = signex_types::theme::theme_tokens(id);
            let r = resolve(&tokens);
            let theme = Theme::Dark;
            let small = small_button(&tokens)(&theme, button::Status::Active);
            assert_eq!(small.background, fill(r.field), "{id:?}");
            assert_eq!(small.border.width, 1.0, "{id:?}");
            assert_eq!(small.border.color, ti(tokens.border), "{id:?}");
            let radius = iced::border::Radius::from(Radii::GRAPHITE.small);
            assert_eq!(small.border.radius, radius, "{id:?}");
            let link = link_button(&tokens)(&theme, button::Status::Active);
            assert!(link.background.is_none(), "{id:?}");
            assert_eq!(link.border.width, 0.0, "{id:?}");
            assert_eq!(link.text_color, r.accent_text, "{id:?}");
        }
    }

    /// The ghost button (the dialogs' neutral close) fills only on hover and
    /// press, in every built-in theme, and hover differs from press.
    #[test]
    fn ghost_button_fills_only_on_hover_and_press() {
        for &id in signex_types::theme::ThemeId::BUILTINS {
            let tokens = signex_types::theme::theme_tokens(id);
            let style = ghost_button(&tokens);
            let theme = Theme::Dark;
            let rest = style(&theme, button::Status::Active);
            let hover = style(&theme, button::Status::Hovered);
            let pressed = style(&theme, button::Status::Pressed);
            assert!(rest.background.is_none(), "{id:?}");
            assert!(hover.background.is_some(), "{id:?}");
            assert!(pressed.background.is_some(), "{id:?}");
            assert_ne!(hover.background, pressed.background, "{id:?}");
        }
    }
}
