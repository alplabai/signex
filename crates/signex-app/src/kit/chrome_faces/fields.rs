//! Field faces: the read-only frame and row. A bare text input inside a
//! field frame is `form::frameless_input` (or `frameless_input_with_selection`).

use iced::widget::container;
use iced::{Background, Border, Color, Theme};
use signex_types::theme::ThemeTokens;

use super::paint::theme_color as ti;
use crate::styles::radii::Radii;
use crate::styles::tokens::resolve;

/// Alpha of the sunken fill behind a read-only property row. A wash, not a
/// disabled fade, so not `DISABLED_OPACITY`: the Graphite panels mockup
/// mixes the row as `color-mix(in srgb, var(--sunken) 55%, transparent)`
/// (`.prm.ro`, panels.html).
const READ_ONLY_ROW_ALPHA: f32 = 0.55;

/// Read-only field frame: sunken fill, `ink3` text, the field's hairline
/// border and control radius.
pub fn read_only_field(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let r = resolve(tokens);
    let (bg, ink, line) = (r.sunken, r.ink3, ti(tokens.border));
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(ink),
        border: Border {
            width: 1.0,
            color: line,
            radius: Radii::GRAPHITE.control.into(),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// Read-only property row: a light sunken wash under `ink3` text.
pub fn read_only_row(tokens: &ThemeTokens) -> impl Fn(&Theme) -> container::Style + 'static {
    let r = resolve(tokens);
    let bg = Color {
        a: r.sunken.a * READ_ONLY_ROW_ALPHA,
        ..r.sunken
    };
    let ink = r.ink3;
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        text_color: Some(ink),
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::text_input;
    use signex_types::theme::{ThemeId, theme_tokens};

    /// A read-only field sits on `sunken` with `ink3` text.
    #[test]
    fn a_read_only_field_is_sunken_with_muted_ink() {
        let t = theme_tokens(ThemeId::GraphiteDark);
        let r = resolve(&t);
        let s = read_only_field(&t)(&Theme::Dark);
        assert_eq!(s.background, Some(Background::Color(r.sunken)));
        assert_eq!(s.text_color, Some(r.ink3));
    }

    /// The search input paints nothing of its own.
    #[test]
    fn the_search_input_is_transparent_and_edgeless() {
        let s = crate::kit::form::frameless_input_with_selection(
            Color::BLACK,
            Color::WHITE,
            Color::BLACK,
        )(&Theme::Dark, text_input::Status::Active);
        assert_eq!(s.background, Background::Color(Color::TRANSPARENT));
        assert_eq!(s.border, Border::default());
    }
}
