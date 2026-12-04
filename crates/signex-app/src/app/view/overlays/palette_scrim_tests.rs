//! #3479 D1: the command palette floats over an undimmed window, on Graphite
//! Light as on Graphite Dark. Only modal dialogs dim.

use iced::Size;
use signex_types::theme::{ThemeId, theme_tokens};

use crate::app::Signex;
use crate::layout_probe::draw_pixels;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];

/// The pixels of the palette's backdrop layer under `id`, drawn over the
/// probe's black background, across the whole 1400 px strip.
fn drawn_backdrop(id: ThemeId) -> Vec<u8> {
    let (mut app, _task) = Signex::new();
    app.document_view.panel_ctx.tokens = theme_tokens(id);
    app.ui_state.command_palette.open = true;
    app.ui_state.window_size = (1400.0, 900.0);
    let backdrop = app
        .command_palette_overlay(iced::window::Id::unique())
        .into_iter()
        .next()
        .expect("an open palette paints its backdrop first");
    draw_pixels(backdrop, Size::new(1400.0, 40.0))
}

/// Over black, an undimmed layer leaves every pixel black: nothing is laid
/// over the window, in the strip beside the title-bar field or on the field.
#[test]
fn the_palette_backdrop_paints_nothing_over_the_window() {
    for id in THEMES {
        let pixels = drawn_backdrop(id);
        assert!(
            pixels.chunks(4).all(|p| p[..3] == [0, 0, 0]),
            "{id:?}: the palette dims the window"
        );
    }
}
