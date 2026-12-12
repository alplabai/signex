//! #2857: the focused title-bar search field (the palette open in the main
//! window, query `x`) is one rounded shape. Its fill and its accent border
//! share the control radius, so at the four corners, outside the rounded
//! outline, the strip shows exactly as it does beside the field.

use iced::Size;
use iced::Widget as _;
use signex_types::theme::{ThemeId, theme_tokens};

use super::graphite::SearchSlot;
use crate::app::Signex;
use crate::layout_probe::draw_pixels;
use crate::styles::ChromeMetrics;

const THEMES: [ThemeId; 2] = [ThemeId::GraphiteLight, ThemeId::GraphiteDark];
const WINDOW_W: f32 = 1400.0;
const STRIP_H: f32 = crate::menu_bar::MENU_BAR_HEIGHT;

/// The RGB at `(x, y)` of a `WINDOW_W`-wide RGBA frame.
fn rgb(pixels: &[u8], x: usize, y: usize) -> [u8; 3] {
    let at = (y * WINDOW_W as usize + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}

fn close(a: [u8; 3], b: [u8; 3]) -> bool {
    (0..3).all(|c| a[c].abs_diff(b[c]) <= 3)
}

/// The title bar with the palette open on the field, drawn as the main
/// window paints it: the strip, then the palette's layers over it.
fn focused_strip(id: ThemeId) -> (Vec<u8>, f32, f32) {
    let (mut app, _task) = Signex::new();
    app.document_view.panel_ctx.tokens = theme_tokens(id);
    app.ui_state.window_size = (WINDOW_W, 900.0);
    app.ui_state.command_palette.open = true;
    app.ui_state.command_palette.query = "x".to_owned();
    let SearchSlot::Field { x, w } = app.chrome_search_slot() else {
        panic!("{id:?}: a {WINDOW_W} px window shows the search field");
    };
    let tokens = app.document_view.panel_ctx.tokens;
    let mut window =
        iced::widget::Stack::new().push(app.view_graphite_window_chrome(None, &tokens));
    for layer in app.command_palette_overlay(iced::window::Id::unique()) {
        window = window.push(layer);
    }
    (
        draw_pixels(window.boxed(), Size::new(WINDOW_W, STRIP_H)),
        x,
        w,
    )
}

/// Each corner pixel of the focused field is the strip colour of the pixel
/// four px outside the field on the same row, while the top edge between
/// the corners is the accent border: nothing square shows past the outline.
#[test]
fn the_focused_search_field_fill_stays_inside_its_rounded_border() {
    let h = ChromeMetrics::DEFAULT.field;
    for id in THEMES {
        let (pixels, x, w) = focused_strip(id);
        let (left, right) = (x.round() as usize, (x + w).round() as usize - 1);
        let (top, bottom) = (
            ((STRIP_H - h) / 2.0).round() as usize,
            ((STRIP_H + h) / 2.0).round() as usize - 1,
        );
        let accent = crate::styles::ti(theme_tokens(id).accent);
        let accent = [accent.r, accent.g, accent.b].map(|v| (v * 255.0).round() as u8);
        let edge = rgb(&pixels, (left + right) / 2, top);
        assert!(
            close(edge, accent),
            "{id:?}: the focused field's top edge is {edge:?}, not the accent {accent:?}"
        );
        for (cx, outside, cy) in [
            (left, left - 4, top),
            (right, right + 4, top),
            (left, left - 4, bottom),
            (right, right + 4, bottom),
        ] {
            let (corner, strip) = (rgb(&pixels, cx, cy), rgb(&pixels, outside, cy));
            assert!(
                close(corner, strip),
                "{id:?}: the corner ({cx}, {cy}) is {corner:?}, the strip beside it {strip:?}"
            );
        }
    }
}
