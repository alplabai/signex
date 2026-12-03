//! Mockup row 93 `.tiles`: the tiles of one row are one height, whatever
//! their label, in Light and Dark. A tile's frame is a 1 px `line-soft`
//! border, read back from the drawn pixels.

use iced::Size;
use signex_types::theme::{ThemeId, theme_tokens};

use super::{MOCKUP_DOCK, WINDOW, context, laid_out};
use crate::layout_probe::{draw_pixels, find};
use crate::panels::pcb_board_properties::info::tile_height;
use crate::panels::section_header_tests::{is_rule, pixel};
use crate::styles::tokens::resolve;

/// Rows of the grid at the mockup dock, by the label of each tile.
const ROWS: [[&str; 3]; 2] = [
    ["Width", "Height", "Thickness"],
    ["Nets", "Unrouted connections", "DRC Violations"],
];

#[test]
fn the_tiles_of_a_row_share_one_height_in_light_and_dark() {
    for id in [ThemeId::GraphiteLight, ThemeId::GraphiteDark] {
        let mut ctx = context(0);
        ctx.tokens = theme_tokens(id);
        let rule = resolve(&ctx.tokens).line_soft;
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
                let ruled = |y: usize| is_rule(pixel(&pixels, width, x, y), rule);
                let from = (label_box.y - 9.0).max(0.0) as usize;
                let top = (from..from + 10)
                    .find(|&y| ruled(y))
                    .unwrap_or_else(|| panic!("{id:?} {label}: no top border near {from}"));
                let bottom = (top + 4..top + want as usize + 6)
                    .find(|&y| ruled(y))
                    .unwrap_or_else(|| panic!("{id:?} {label}: no bottom border under {top}"));
                let drawn = (bottom - top) as f32 + 1.0;
                assert!(
                    (drawn - want).abs() < 1.5,
                    "{id:?} {label}: tile is {drawn} px high, not {want}"
                );
            }
        }
    }
}
