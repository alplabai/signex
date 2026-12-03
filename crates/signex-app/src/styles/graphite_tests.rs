//! Graphite helpers.

use super::graphite::*;
use super::tokens::resolve;
use iced::{Theme, Vector};
use signex_types::theme::{ThemeId, theme_tokens};

/// Floating surfaces get (0, 6) / 20 in the theme's own shadow colour.
#[test]
fn the_floating_shadow_uses_the_graphite_token() {
    for id in ThemeId::BUILTINS {
        let t = theme_tokens(*id);
        let got = floating_shadow(&t);
        assert_eq!(got.offset, Vector::new(0.0, 6.0), "{id:?}");
        assert_eq!(got.blur_radius, 20.0, "{id:?}");
        assert_eq!(got.color, resolve(&t).shadow, "{id:?}");
    }
}

/// The splitter is transparent with a single 1 px edge.
#[test]
fn the_splitter_is_a_one_px_line() {
    for id in ThemeId::BUILTINS {
        let t = theme_tokens(*id);
        for horizontal in [true, false] {
            let style = resize_handle_edge(&t, horizontal)(&Theme::Dark);
            assert!(style.background.is_none(), "{id:?}");
            let b = style.border;
            let widths = [b.top.width, b.right.width, b.bottom.width, b.left.width];
            assert_eq!(widths.iter().flatten().count(), 1, "{id:?}");
        }
    }
}

/// Every tone has a visible ink on every theme.
#[test]
fn every_pill_tone_has_a_visible_ink() {
    for id in ThemeId::BUILTINS {
        let t = theme_tokens(*id);
        for tone in TONES {
            assert!(pill_colors(&t, tone).1.a > 0.0, "{id:?} {tone:?}");
        }
    }
}

/// Every pill tone there is.
const TONES: [PillTone; 5] = [
    PillTone::Neutral,
    PillTone::Ok,
    PillTone::Warn,
    PillTone::Err,
    PillTone::Info,
];

/// #3245: a count, status or kind pill is the neutral chip, and no pill tone
/// paints the copper wash (the Accent tone is gone).
#[test]
fn the_neutral_pill_is_the_neutral_chip_token() {
    for id in ThemeId::BUILTINS {
        let t = theme_tokens(*id);
        let r = resolve(&t);
        let neutral = pill_colors(&t, PillTone::Neutral);
        assert_eq!(neutral, (r.chip_neutral, r.chip_neutral_ink), "{id:?}");
        for tone in TONES {
            let (fill, ink) = pill_colors(&t, tone);
            assert_ne!(fill, r.accent_soft, "{id:?} {tone:?}");
            assert_ne!(ink, r.accent_soft_ink, "{id:?} {tone:?}");
        }
    }
}

/// The one chip look (mockup `.chip`): off is the field fill, the border
/// token and muted text with a pill radius; on is the `selected` fill and
/// ink with a transparent edge; an inert chip is half faded; hover washes
/// the field. Checked in Light and Dark.
#[test]
fn the_chip_style_follows_the_mockup_chip_in_light_and_dark() {
    use signex_widgets::chips::{CHIP_DIM_OPACITY, ChipMetrics, chip_paint};

    let height = ChipMetrics::from_text_size(12.0).height;
    let radius = iced::border::Radius::from(ChipMetrics::pill_radius(height));
    for &id in &[ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let t = theme_tokens(id);
        let r = resolve(&t);
        let s = chip_style(&t);
        assert_eq!((s.fill, s.ink), (r.field, r.ink3), "{id:?}");
        assert_eq!(s.edge, super::ti(t.border), "{id:?}");
        assert_eq!(
            (s.on_fill, s.on_ink),
            (r.selected, r.selected_ink),
            "{id:?}"
        );
        assert_ne!(s.hover, s.fill, "{id:?}");

        let off = chip_paint(s, false, false, 1.0, height / 2.0);
        assert_eq!(
            off.background,
            Some(iced::Background::Color(r.field)),
            "{id:?}"
        );
        assert_eq!(off.border.color, s.edge, "{id:?}");
        assert_eq!(off.border.width, 1.0, "{id:?}");
        assert_eq!(off.border.radius, radius, "{id:?}");
        assert_eq!(off.text_color, r.ink3, "{id:?}");

        let on = chip_paint(s, true, false, 1.0, height / 2.0);
        assert_eq!(
            on.background,
            Some(iced::Background::Color(r.selected)),
            "{id:?}"
        );
        assert_eq!(on.border.color, iced::Color::TRANSPARENT, "{id:?}");
        assert_eq!(on.text_color, r.selected_ink, "{id:?}");

        let dim = chip_paint(s, false, false, CHIP_DIM_OPACITY, height / 2.0);
        assert_eq!(dim.text_color.a, r.ink3.a * CHIP_DIM_OPACITY, "{id:?}");
        assert_eq!(dim.border.color.a, s.edge.a * CHIP_DIM_OPACITY, "{id:?}");
    }
}
