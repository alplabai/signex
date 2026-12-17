//! Token-aware button faces built on [`crate::styles::tokens`]. Each returns
//! a closure for `button(..).style(..)`. `styles::buttons` re-exports them.

use iced::{Background, Border, Color, Theme};
use signex_types::theme::ThemeTokens;
use signex_widgets::button;

use super::paint::theme_color as ti;
use crate::styles::RADIUS;
use crate::styles::radii::Radii;
use crate::styles::tokens::{self, Overlay, composite_over};

fn fill(c: Color) -> Option<Background> {
    Some(Background::Color(c))
}

/// Borderless button: transparent at rest, hover overlay on hover,
/// pressed overlay on press, `text_secondary` text when disabled.
pub fn subtle_button(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    subtle_button_with_rest(tokens, ti(tokens.text))
}

/// [`subtle_button`] with a chosen rest glyph colour; hover and press
/// brighten the glyph to `tokens.text`. For dim icon buttons, such as a
/// tab's close x.
pub fn subtle_button_with_rest(
    tokens: &ThemeTokens,
    rest_text: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let bright = ti(tokens.text);
    let disabled = ti(tokens.text_secondary);
    let hover = tokens::overlay(tokens, Overlay::Hover);
    let pressed = tokens::overlay(tokens, Overlay::Pressed);
    move |_: &Theme, status: button::Status| button::Style {
        background: match status {
            button::Status::Hovered => fill(hover),
            button::Status::Pressed => fill(pressed),
            _ => None,
        },
        text_color: match status {
            button::Status::Disabled => disabled,
            button::Status::Hovered | button::Status::Pressed => bright,
            button::Status::Active => rest_text,
        },
        border: Border {
            radius: RADIUS.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// Bordered secondary button (Cancel, cycle-value, close-x): faint fill
/// at rest, hover / pressed overlays, 1 px `tokens.border`.
pub fn outline_button(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let text = ti(tokens.text);
    let disabled = ti(tokens.text_secondary);
    let border = ti(tokens.border);
    let faint = tokens::overlay(tokens, Overlay::Faint);
    let hover = tokens::overlay(tokens, Overlay::Hover);
    let pressed = tokens::overlay(tokens, Overlay::Pressed);
    move |_: &Theme, status: button::Status| button::Style {
        background: fill(match status {
            button::Status::Hovered => hover,
            button::Status::Pressed => pressed,
            _ => faint,
        }),
        text_color: if status == button::Status::Disabled {
            disabled
        } else {
            text
        },
        border: Border {
            width: 1.0,
            radius: RADIUS.into(),
            color: border,
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// List-row button: transparent, hover overlay; `selected` rows get the
/// `selected` fill and ink (kept on hover, #3245). Full-width, square, no
/// border (unlike [`crate::kit::button::list_row`], which rounds its
/// corners). Children that set their own colour take
/// `panels::graphite::selected_row_inks` on a selected row.
pub fn list_hover_row(
    tokens: &ThemeTokens,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let r = tokens::resolve(tokens);
    let text = if selected {
        r.selected_ink
    } else {
        ti(tokens.text)
    };
    let hover = tokens::overlay(tokens, Overlay::Hover);
    let tint = r.selected;
    move |_: &Theme, status: button::Status| button::Style {
        background: if selected {
            fill(tint)
        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
            fill(hover)
        } else {
            None
        },
        text_color: text,
        border: Border::default(),
        ..button::Style::default()
    }
}

/// Primary action: [`tokens::accent_fill`] with white text
/// ([`tokens::on_accent`]). Hover and press darken the fill, so white
/// keeps its 4.5:1 contrast in every state.
pub fn accent_button(
    tokens: &ThemeTokens,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    let accent = tokens::accent_fill(tokens);
    let on = tokens::on_accent(tokens);
    let hover = tokens::accent_fill_hover(tokens);
    let pressed = tokens::accent_fill_pressed(tokens);
    // A disabled primary button is the faded accent, not a selection wash.
    // ast-grep-ignore: no-copper-wash
    let disabled = composite_over(Color { a: 0.5, ..accent }, ti(tokens.panel_bg));
    move |_: &Theme, status: button::Status| button::Style {
        background: fill(match status {
            button::Status::Hovered => hover,
            button::Status::Pressed => pressed,
            button::Status::Disabled => disabled,
            button::Status::Active => accent,
        }),
        text_color: on,
        border: Border {
            radius: RADIUS.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A button drawn from three fills (rest, hover, pressed; a fill with no
/// alpha paints nothing), one label `text` colour and one `border`.
pub fn stepped_face(
    fills: [Color; 3],
    text: Color,
    border: Border,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let fill = match status {
            button::Status::Hovered => fills[1],
            button::Status::Pressed => fills[2],
            button::Status::Active | button::Status::Disabled => fills[0],
        };
        button::Style {
            background: (fill.a > 0.0).then_some(Background::Color(fill)),
            text_color: text,
            border,
            ..button::Style::default()
        }
    }
}

/// A control on a pill (zoom `-`, `+`, Fit): `ink` text, the `hover` wash
/// while hovered or pressed (or always while `pinned`), small corners.
pub fn pill_control(
    ink: Color,
    hover: Color,
    pinned: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status| button::Style {
        background: (pinned || matches!(status, button::Status::Hovered | button::Status::Pressed))
            .then_some(Background::Color(hover)),
        text_color: ink,
        border: Border {
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A small toggle cell: `fill` (the `selected` fill when on), a `hover`
/// wash only while it is off, `ink` text, small corners.
pub fn toggle_cell(
    fill: Option<Background>,
    hover: Color,
    on: bool,
    ink: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| button::Style {
        background: match status {
            button::Status::Hovered if !on => Some(Background::Color(hover)),
            _ => fill,
        },
        text_color: ink,
        border: Border {
            radius: Radii::GRAPHITE.small.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A result row of a list: a `selected` row takes the `selection` fill and a
/// 2 px `accent` bar on its leading edge; an unselected one the `hover` wash
/// while hovered.
pub fn result_row(
    selected: bool,
    selection: Color,
    hover: Color,
    accent: Color,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, status: button::Status| {
        let background = if selected {
            Some(Background::Color(selection))
        } else if status == button::Status::Hovered {
            Some(Background::Color(hover))
        } else {
            None
        };
        let mut border = Border::default();
        if selected {
            border.color = accent;
            border.left = iced::border::Side::default().width(2.0);
        }
        button::Style {
            background,
            border,
            ..button::Style::default()
        }
    }
}

/// A dialog button without an action: no fill, the muted label `text`, the
/// given `border`, the same at every status.
pub fn inert_face(
    text: Color,
    border: Border,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_: &Theme, _: button::Status| button::Style {
        background: None,
        text_color: text,
        border,
        ..button::Style::default()
    }
}

/// `face` as it looks at `status`, whatever the pointer does (a primary
/// without an action keeps its faded, disabled look).
pub fn pinned_at(
    face: impl Fn(&Theme, button::Status) -> button::Style + 'static,
    status: button::Status,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |theme: &Theme, _: button::Status| face(theme, status)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pinned face ignores the pointer and draws its pinned status.
    #[test]
    fn a_pinned_face_ignores_the_pointer() {
        let t = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteDark);
        let face = pinned_at(crate::kit::button::primary(&t), button::Status::Disabled);
        let disabled = crate::kit::button::primary(&t)(&Theme::Dark, button::Status::Disabled);
        assert_eq!(face(&Theme::Dark, button::Status::Hovered), disabled);
    }

    /// A pill control washes on hover, or always when pinned.
    #[test]
    fn a_pill_control_washes_on_hover_or_when_pinned() {
        let hover = Color::from_rgba(1.0, 1.0, 1.0, 0.1);
        let rest = pill_control(Color::WHITE, hover, false);
        assert_eq!(rest(&Theme::Dark, button::Status::Active).background, None);
        assert!(
            rest(&Theme::Dark, button::Status::Hovered)
                .background
                .is_some()
        );
        let pinned = pill_control(Color::WHITE, hover, true);
        assert!(
            pinned(&Theme::Dark, button::Status::Active)
                .background
                .is_some()
        );
    }

    /// An off toggle washes on hover; an on one keeps its fill.
    #[test]
    fn an_on_toggle_keeps_its_fill_on_hover() {
        let fill = Some(Background::Color(Color::WHITE));
        let hover = Color::BLACK;
        let on = toggle_cell(fill, hover, true, Color::WHITE);
        assert_eq!(on(&Theme::Dark, button::Status::Hovered).background, fill);
        let off = toggle_cell(None, hover, false, Color::WHITE);
        assert_eq!(
            off(&Theme::Dark, button::Status::Hovered).background,
            Some(Background::Color(hover))
        );
    }

    /// The selected result carries the accent bar; the others do not.
    #[test]
    fn only_the_selected_result_has_the_accent_bar() {
        let on = result_row(true, Color::WHITE, Color::BLACK, Color::WHITE);
        let off = result_row(false, Color::WHITE, Color::BLACK, Color::WHITE);
        assert_eq!(
            on(&Theme::Dark, button::Status::Active).border.left.width,
            Some(2.0)
        );
        // An unselected row sets no left side at all (`None`: no edge).
        assert_eq!(
            off(&Theme::Dark, button::Status::Active).border.left.width,
            None
        );
        assert!(
            off(&Theme::Dark, button::Status::Hovered)
                .background
                .is_some()
        );
    }

    /// An inert face looks the same at every status and has no fill.
    #[test]
    fn an_inert_face_ignores_the_status() {
        let face = inert_face(Color::WHITE, Border::default());
        let a = face(&Theme::Dark, button::Status::Active);
        let b = face(&Theme::Dark, button::Status::Hovered);
        assert_eq!(a.background, None);
        assert_eq!(a.text_color, b.text_color);
    }

    /// The three fills step with the status, and a clear fill paints nothing.
    #[test]
    fn a_stepped_face_steps_its_fill() {
        let rest = Color::TRANSPARENT;
        let hover = Color::from_rgba(1.0, 0.0, 0.0, 0.5);
        let pressed = Color::from_rgba(1.0, 0.0, 0.0, 0.8);
        let face = stepped_face([rest, hover, pressed], Color::WHITE, Border::default());
        let at = |s| face(&Theme::Dark, s).background;
        assert_eq!(at(button::Status::Active), None);
        assert_eq!(at(button::Status::Hovered), Some(Background::Color(hover)));
        assert_eq!(
            at(button::Status::Pressed),
            Some(Background::Color(pressed))
        );
    }
}
