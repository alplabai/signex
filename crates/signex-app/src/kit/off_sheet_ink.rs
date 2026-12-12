//! The inks of the off-sheet cue (#3845): a ghost or a dragged object
//! outside the sheet's inner border is outlined in the theme's warning
//! token, the colour ERC warning markers use, and a placed object outside it
//! keeps a faint outline in the same colour. Unlike
//! [`super::canvas_ink::CanvasInk`], these follow the theme.

use iced::Color;
use signex_types::theme::{ThemeId, ThemeTokens, theme_tokens};

/// Alpha of a placed object's off-sheet outline, so it reads as a hint
/// under the selection, not as one.
pub const OFF_SHEET_PLACED_ALPHA: f32 = 0.4;

/// The off-sheet cue's colours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OffSheetInk {
    /// The outline of a ghost or a dragged object outside the border.
    pub ghost: Color,
    /// The always-on outline of a placed object outside the border.
    pub placed: Color,
}

impl OffSheetInk {
    /// The off-sheet inks of `tokens`.
    #[must_use]
    pub fn from_tokens(tokens: &ThemeTokens) -> Self {
        let warning = crate::styles::ti(tokens.warning);
        Self {
            ghost: warning,
            placed: Color {
                a: warning.a * OFF_SHEET_PLACED_ALPHA,
                ..warning
            },
        }
    }

    /// The off-sheet inks of theme `id`.
    #[must_use]
    pub fn for_theme(id: ThemeId) -> Self {
        Self::from_tokens(&theme_tokens(id))
    }
}

impl Default for OffSheetInk {
    fn default() -> Self {
        Self::for_theme(ThemeId::DEFAULT)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::GraphiteCanvasInk;
    use crate::kit::canvas_ink::CanvasInk;

    /// Graphite Light and Graphite Dark: the cue is the theme's warning
    /// token, the ink ERC warning markers are drawn in, and not the normal
    /// ghost ink; the placed outline is that colour at 40 %.
    #[test]
    fn the_off_sheet_ink_is_the_erc_warning_ink_in_graphite_light_and_dark() {
        for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
            let tokens = theme_tokens(id);
            let warning = crate::styles::ti(tokens.warning);
            let ink = OffSheetInk::for_theme(id);

            assert_eq!(ink.ghost, warning, "{id:?}");
            assert_eq!(
                ink.ghost,
                GraphiteCanvasInk::from_tokens(&tokens).warn,
                "{id:?}"
            );
            assert_ne!(ink.ghost, CanvasInk::for_theme(id).ghost, "{id:?}");
            assert_eq!(
                ink.placed,
                Color {
                    a: warning.a * OFF_SHEET_PLACED_ALPHA,
                    ..warning
                },
                "{id:?}"
            );
        }
        assert_ne!(
            OffSheetInk::for_theme(ThemeId::GraphiteLight),
            OffSheetInk::for_theme(ThemeId::GraphiteDark),
            "each theme has its own warning token"
        );
    }
}
