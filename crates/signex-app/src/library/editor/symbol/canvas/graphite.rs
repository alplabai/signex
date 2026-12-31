//! Graphite look of the symbol canvas: the paper (light) or charcoal
//! (dark) ground, dot colour and symbol ink of the Graphite design.

use iced::Color;
use signex_types::theme::{ThemeId, ThemeTokens};

use super::SymbolCanvas;
use crate::kit::canvas_ink::CanvasInk;

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0)
}

/// Ground, grid dot, symbol ink and text ink of one Graphite canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ink {
    ground: Color,
    dot: Color,
    sym: Color,
    text: Color,
}

const LIGHT: Ink = Ink {
    ground: rgb(0xFD, 0xFC, 0xFA),
    dot: rgb(0xE2, 0xDF, 0xD8),
    sym: rgb(0x2B, 0x2D, 0x33),
    text: rgb(0x15, 0x17, 0x1A),
};

const DARK: Ink = Ink {
    ground: rgb(0x14, 0x15, 0x18),
    dot: rgb(0x26, 0x28, 0x2D),
    sym: rgb(0xC9, 0xCB, 0xD1),
    text: rgb(0xEC, 0xEA, 0xE5),
};

/// Alpha of the origin crosshair over the ground.
const AXIS_ALPHA: f32 = 0.45;

fn ink_for(tokens: &ThemeTokens) -> Ink {
    let paper = crate::styles::ti(tokens.paper);
    if crate::styles::tokens::is_light_colour(paper) {
        LIGHT
    } else {
        DARK
    }
}

/// The chrome colours before a theme is applied (the same in both themes).
pub(super) fn default_ink() -> CanvasInk {
    CanvasInk::for_theme(ThemeId::GraphiteLight)
}

impl SymbolCanvas<'_> {
    /// Paint with the Graphite canvas colours of `tokens`.
    pub fn with_graphite(mut self, tokens: &ThemeTokens) -> Self {
        let ink = ink_for(tokens);
        self.ink = CanvasInk::from_tokens(tokens);
        self.bg_color = ink.ground;
        self.grid_color = ink.dot;
        self.body_color = ink.sym;
        self.pin_color = ink.sym;
        self.text_color = ink.text;
        self.axis_color = Color {
            a: AXIS_ALPHA,
            ..ink.sym
        };
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphite_light_and_dark_pick_their_own_ground() {
        use signex_types::theme::{ThemeId, theme_tokens};
        assert_eq!(ink_for(&theme_tokens(ThemeId::GraphiteLight)), LIGHT);
        assert_eq!(ink_for(&theme_tokens(ThemeId::GraphiteDark)), DARK);
    }

    /// #4177: a mid-tone paper (#9A9A9A) takes the dark ink, the answer of
    /// the shared light test.
    #[test]
    fn a_mid_tone_paper_takes_the_dark_ink() {
        use signex_types::theme::{Color as C, ThemeId, theme_tokens};
        let mut tokens = theme_tokens(ThemeId::GraphiteLight);
        tokens.paper = C::new(0x9A, 0x9A, 0x9A, 0xFF);
        assert!(!crate::styles::tokens::is_light_colour(crate::styles::ti(
            tokens.paper
        )));
        assert_eq!(ink_for(&tokens), DARK);
    }
}
