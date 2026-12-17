//! The grids the backdrop draws (#3284): every grid of the Grid Manager,
//! lowest priority first so the first (highest) draws on top, as the board's
//! grid marks do (`pcb_canvas::marks`). The base grid (the last row) draws in
//! the theme's grid colour, an extra grid in its saved colour, and each
//! counts from its own origin. The lattice laid from an origin is
//! `grid::draw_grid` / `draw_grid_dots`, which take it as the offset.

use iced::Color;
use signex_types::pcb_options::BoardGrid;

use crate::library::editor::footprint::state::{GridDef, GridDisplay, SnapOptions};

/// One grid as the backdrop paints it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GridPaint {
    pub step_mm: f64,
    pub multiplier: u32,
    pub fine: GridDisplay,
    pub coarse: GridDisplay,
    /// The model point the lattice counts from.
    pub origin: (f64, f64),
    /// The grid's own colour; `None` takes the theme's grid colour.
    pub color: Option<Color>,
}

/// The grids to paint, lowest priority first. `board_origin` is the point a
/// board sketch's grids count from (the board origin) and is added to each
/// grid's own origin; `grids` empty paints the snap options' one grid.
pub(crate) fn grid_paints(
    grids: &[GridDef],
    snap: &SnapOptions,
    board_origin: Option<(f64, f64)>,
) -> Vec<GridPaint> {
    let (bx, by) = board_origin.unwrap_or((0.0, 0.0));
    if grids.is_empty() {
        return vec![GridPaint {
            step_mm: snap.grid_step_mm,
            multiplier: snap.coarse_multiplier,
            fine: snap.fine_grid_display,
            coarse: snap.coarse_grid_display,
            origin: (bx, by),
            color: None,
        }];
    }
    let base = grids.len() - 1;
    grids
        .iter()
        .enumerate()
        .rev()
        .map(|(idx, grid)| GridPaint {
            step_mm: grid.step_mm,
            multiplier: grid.coarse_multiplier,
            fine: grid.fine_display,
            coarse: grid.coarse_display,
            origin: (bx + grid.origin[0], by + grid.origin[1]),
            color: (idx != base).then(|| crate::render_config::to_iced(&grid.color)),
        })
        .collect()
}

/// A board sketch's board grids (#2727), lowest priority first, each from
/// its own origin in its saved colour, through the sketch's grid painting
/// (not the board view's clipped, faded lines). They paint over the
/// sketch's own grids.
pub(crate) fn board_grid_paints(grids: &[BoardGrid]) -> impl Iterator<Item = GridPaint> + '_ {
    grids.iter().rev().map(|grid| GridPaint {
        step_mm: grid.step_mm,
        multiplier: 1,
        fine: GridDisplay::Lines,
        coarse: GridDisplay::Hidden,
        origin: (grid.origin.x, grid.origin.y),
        color: Some(crate::render_config::to_iced(&grid.color)),
    })
}
