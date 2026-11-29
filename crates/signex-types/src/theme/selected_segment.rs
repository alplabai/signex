//! How a selected option looks: Preferences ▸ Appearance ▸ Selected option,
//! saved in `prefs.json` as `selected_segment`. It sets the `selected` tokens
//! every selected chip, row, tab and cell paints with, in light and dark
//! themes (#3245), and the selected chip of a segmented control in a dark
//! theme; light themes keep their own segmented chip under either value.

use super::{Color, ThemeId, ThemeTokens};

/// Label on the accent chip.
const ACCENT_CHIP_INK: Color = Color::new(0xFF, 0xFF, 0xFF, 0xFF);
/// The accent chip casts no shadow.
const NO_SHADOW: Color = Color::new(0, 0, 0, 0);
/// Alpha of the accent glow on a hover-linked row under the Accent look:
/// 0.25 (Caner, delegated 2026-11-28, #3245).
const ACCENT_HOVER_ALPHA: u8 = 64;

/// The look of a selected option.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectedSegmentLook {
    /// A neutral a step stronger than the theme's selection: the theme's own
    /// `selected` and selected-segment tokens; `selected_hover` stays unset,
    /// so the hover-link glow is the hover colour.
    #[default]
    Neutral,
    /// The solid accent with white text (and no shadow on a segmented chip).
    Accent,
}

impl SelectedSegmentLook {
    /// The value stored in `prefs.json`.
    pub fn as_pref(self) -> &'static str {
        match self {
            Self::Neutral => "neutral",
            Self::Accent => "accent",
        }
    }

    /// Parse a stored value; anything unknown is [`Self::Neutral`].
    pub fn from_pref(value: &str) -> Self {
        match value {
            "accent" => Self::Accent,
            _ => Self::Neutral,
        }
    }

    /// `tokens` of theme `id` with this look on their selected states.
    #[must_use]
    pub fn apply(self, id: ThemeId, mut tokens: ThemeTokens) -> ThemeTokens {
        if self == Self::Neutral {
            return tokens;
        }
        let accent = tokens.accent;
        tokens.extended.selected = Some(accent);
        tokens.extended.selected_ink = Some(ACCENT_CHIP_INK);
        tokens.extended.selected_hover =
            Some(Color::new(accent.r, accent.g, accent.b, ACCENT_HOVER_ALPHA));
        if !id.is_light() {
            tokens.extended.selected_segment = Some(tokens.accent);
            tokens.extended.selected_segment_ink = Some(ACCENT_CHIP_INK);
            tokens.extended.selected_segment_shadow = Some(NO_SHADOW);
        }
        tokens
    }
}

#[cfg(test)]
mod tests {
    use super::super::theme_tokens;
    use super::*;

    const LOOKS: [SelectedSegmentLook; 2] =
        [SelectedSegmentLook::Neutral, SelectedSegmentLook::Accent];

    #[test]
    fn neutral_is_the_default_and_an_unknown_value_reads_as_neutral() {
        assert_eq!(SelectedSegmentLook::default(), SelectedSegmentLook::Neutral);
        for stored in ["", "ACCENT", "sideways"] {
            assert_eq!(
                SelectedSegmentLook::from_pref(stored),
                SelectedSegmentLook::Neutral,
                "{stored:?}"
            );
        }
    }

    #[test]
    fn each_look_round_trips_through_its_stored_name() {
        for look in LOOKS {
            assert_eq!(SelectedSegmentLook::from_pref(look.as_pref()), look);
        }
    }

    #[test]
    fn graphite_dark_neutral_has_the_decided_chip_and_keeps_the_shadow() {
        let id = ThemeId::GraphiteDark;
        let tokens = SelectedSegmentLook::Neutral.apply(id, theme_tokens(id));
        let e = tokens.extended;
        assert_eq!(e.selected_segment, Some(Color::from_hex("#3D4047")));
        assert_eq!(e.selected_segment_ink, Some(Color::from_hex("#FFFFFF")));
        assert_eq!(e.selected_segment_shadow, e.shadow);
    }

    #[test]
    fn graphite_dark_accent_has_the_decided_chip_and_no_shadow() {
        let id = ThemeId::GraphiteDark;
        let e = SelectedSegmentLook::Accent
            .apply(id, theme_tokens(id))
            .extended;
        assert_eq!(e.selected_segment, Some(Color::from_hex("#C2552D")));
        assert_eq!(e.selected_segment_ink, Some(Color::from_hex("#FFFFFF")));
        assert_eq!(e.selected_segment_shadow.map(|c| c.a), Some(0));
    }

    /// #3245: Neutral is a neutral a step stronger than the selection wash in
    /// both themes (Light #E9E6DF, Caner 2026-11-28) and glows a hover-linked
    /// row in the hover colour; Accent is the solid accent with white ink and
    /// glows in the accent at 0.25.
    #[test]
    fn each_look_gives_selected_its_decided_colour_in_light_and_dark() {
        for (id, neutral, neutral_ink) in [
            (ThemeId::GraphiteLight, "#E9E6DF", "#15171A"),
            (ThemeId::GraphiteDark, "#3D4047", "#FFFFFF"),
        ] {
            let base = theme_tokens(id);
            let e = SelectedSegmentLook::Neutral.apply(id, base).extended;
            assert_eq!(e.selected, Some(Color::from_hex(neutral)), "{id:?}");
            assert_eq!(e.selected_ink, Some(Color::from_hex(neutral_ink)), "{id:?}");
            // Unset: theme_ext falls back to the hover colour.
            assert_eq!(e.selected_hover, None, "{id:?}");
            assert_ne!(e.selected, Some(base.selection), "{id:?}");
            assert_ne!(e.selected, e.accent_soft, "{id:?}");
            let e = SelectedSegmentLook::Accent.apply(id, base).extended;
            assert_eq!(e.selected, Some(Color::from_hex("#C2552D")), "{id:?}");
            assert_eq!(e.selected_ink, Some(Color::from_hex("#FFFFFF")), "{id:?}");
            let glow = Color::new(0xC2, 0x55, 0x2D, 64);
            assert_eq!(e.selected_hover, Some(glow), "{id:?}");
        }
    }

    #[test]
    fn graphite_light_keeps_its_segment_chip_under_either_look() {
        let id = ThemeId::GraphiteLight;
        let light = theme_tokens(id);
        for look in LOOKS {
            let e = look.apply(id, light).extended;
            assert_eq!(e.selected_segment, light.extended.raised, "{look:?}");
            assert_eq!(e.selected_segment_ink, Some(light.text), "{look:?}");
            assert_eq!(e.selected_segment_shadow, light.extended.shadow, "{look:?}");
        }
    }

    #[test]
    fn a_look_changes_only_the_selected_tokens() {
        for &id in ThemeId::BUILTINS {
            let neutral = theme_tokens(id);
            let mut accent = SelectedSegmentLook::Accent.apply(id, neutral);
            assert_ne!(accent, neutral, "{id:?}");
            let (n, a) = (&neutral.extended, &mut accent.extended);
            a.selected = n.selected;
            a.selected_ink = n.selected_ink;
            a.selected_hover = n.selected_hover;
            a.selected_segment = n.selected_segment;
            a.selected_segment_ink = n.selected_segment_ink;
            a.selected_segment_shadow = n.selected_segment_shadow;
            assert_eq!(accent, neutral, "{id:?}");
        }
    }
}
