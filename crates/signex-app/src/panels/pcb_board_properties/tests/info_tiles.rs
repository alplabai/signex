//! Mockup row 93 `.tiles`: the tiles of one row are one height, whatever
//! their label, in Light and Dark. A tile's frame is a 1 px border; its top
//! and bottom edges are read back from the drawn pixels as the centre of the
//! rows that differ from the panel behind them (a tile sits at a fractional
//! y, so its border is spread over two pixel rows).

use iced::Size;
use signex_types::theme::{ThemeId, theme_tokens};

use super::{MOCKUP_DOCK, WINDOW, context, laid_out};
use crate::layout_probe::{draw_pixels, find};
use crate::panels::pcb_board_properties::info::tile_height;
use crate::panels::section_header_tests::pixel;

/// Rows of the grid at the mockup dock, by the label of each tile.
const ROWS: [[&str; 3]; 2] = [
    ["Width", "Height", "Thickness"],
    ["Nets", "Unrouted connections", "DRC Violations"],
];

/// How far the drawn pixel at (`x`, `y`) is from `reference`, summed over
/// the channels.
fn away(pixels: &[u8], width: usize, x: usize, y: usize, reference: [u8; 3]) -> f32 {
    pixel(pixels, width, x, y)
        .iter()
        .zip(reference)
        .map(|(a, b)| f32::from(a.abs_diff(b)))
        .sum()
}

/// The y centre of the border drawn in `rows`, or `None` when those rows
/// hold nothing but the panel.
fn border_centre(
    pixels: &[u8],
    width: usize,
    x: usize,
    rows: std::ops::Range<usize>,
    reference: [u8; 3],
) -> Option<f32> {
    let weights: Vec<(usize, f32)> = rows
        .map(|y| (y, away(pixels, width, x, y, reference)))
        .collect();
    let total: f32 = weights.iter().map(|(_, w)| w).sum();
    // A 1 px border on the panel is a few tens of channel steps; the panel
    // itself is flat.
    (total > 8.0).then(|| weights.iter().map(|(y, w)| (*y as f32 + 0.5) * w).sum::<f32>() / total)
}

#[test]
fn the_tiles_of_a_row_share_one_height_in_light_and_dark() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut ctx = context(0);
        ctx.tokens = theme_tokens(id);
        let laid = laid_out(&ctx, MOCKUP_DOCK);
        let size = Size::new(MOCKUP_DOCK, WINDOW.height);
        let pixels = draw_pixels(super::super::super::properties::view_properties(&ctx), size);
        let width = MOCKUP_DOCK as usize;
        let want = tile_height();
        for row in ROWS {
            for label in row {
                let label_box = find(&laid, label).bounds;
                // Well inside the tile, clear of its rounded corners.
                let x = (label_box.x + 20.0) as usize;
                // The label starts 5 px under the tile's top border. The
                // panel's own colour is read at the left edge, outside the
                // tile column.
                let from = (label_box.y - 9.0).max(0.0) as usize;
                let reference = pixel(&pixels, width, 1, from + 3);
                let top = border_centre(&pixels, width, x, from + 1..from + 7, reference)
                    .unwrap_or_else(|| panic!("{id:?} {label}: no top border near {from}"));
                let below = (top + want - 3.0) as usize;
                let bottom = border_centre(&pixels, width, x, below..below + 5, reference)
                    .unwrap_or_else(|| panic!("{id:?} {label}: no bottom border near {below}"));
                // Centre to centre of two 1 px borders is one less than the
                // tile's height.
                let drawn = bottom - top + 1.0;
                assert!(
                    (drawn - want).abs() < 1.5,
                    "{id:?} {label}: tile is {drawn} px high, not {want}"
                );
            }
        }
    }
}
