//! The live palette a sheet timing diagram draws in on the canvas (#3522,
//! mockup #m231): the canvas paper and wire colour and the chrome inks,
//! each laid over the paper so the drawing has no see-through ink.

use signex_output::timing::{Rgba, TimingPalette};
use signex_types::theme::{CanvasColors, ThemeTokens};

use crate::render_config::to_iced;
use crate::styles::tokens::resolve;

/// The palette of `colors` and `tokens`, the theme the canvas shows.
#[must_use]
pub fn live_palette(colors: &CanvasColors, tokens: &ThemeTokens) -> TimingPalette {
    let paper = to_iced(&colors.paper);
    let on_paper = |c: iced::Color| -> Rgba {
        let mix = |fg: f32, bg: f32| {
            let v = fg * c.a + bg * (1.0 - c.a);
            (v.clamp(0.0, 1.0) * 255.0).round() as u8
        };
        [mix(c.r, paper.r), mix(c.g, paper.g), mix(c.b, paper.b), 255]
    };
    let r = resolve(tokens);
    TimingPalette {
        paper: on_paper(iced::Color { a: 1.0, ..paper }),
        wave: on_paper(to_iced(&colors.wire)),
        ink: on_paper(to_iced(&tokens.text)),
        frame: on_paper(to_iced(&tokens.text_secondary)),
        ink3: on_paper(r.ink3),
        ink4: on_paper(r.ink4),
        grid: on_paper(r.line_strong),
        accent: on_paper(r.accent_text),
        error: on_paper(to_iced(&tokens.error)),
    }
}
