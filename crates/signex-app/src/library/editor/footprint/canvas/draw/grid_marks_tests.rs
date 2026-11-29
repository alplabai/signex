//! #3284: the canvas draws every grid of the Grid Manager, lowest priority
//! first, an extra grid in its saved colour and from its own origin, the
//! base grid in the theme's colour.

use signex_types::pcb_options::MARK_COLORS;

use super::grid_marks::grid_paints;
use crate::library::editor::footprint::state::{GridDef, GridDisplay, SnapOptions};

fn grid(name: &str, step_mm: f64, color_at: usize, origin: [f64; 2]) -> GridDef {
    GridDef {
        name: name.into(),
        step_mm,
        color: MARK_COLORS[color_at],
        origin,
        ..GridDef::default()
    }
}

/// Two extra grids over the base grid, first the highest priority.
fn list() -> Vec<GridDef> {
    vec![
        grid("Top", 0.25, 2, [0.5, -0.25]),
        grid("Middle", 0.5, 3, [0.0, 0.0]),
        grid("Base", 1.0, 0, [0.0, 0.0]),
    ]
}

#[test]
fn an_extra_grid_is_painted_in_its_saved_colour_and_the_base_grid_in_the_theme_colour() {
    let paints = grid_paints(&list(), &SnapOptions::default(), None);
    let colors: Vec<_> = paints.iter().map(|p| p.color).collect();
    let saved = |at: usize| Some(crate::render_config::to_iced(&MARK_COLORS[at]));
    assert_eq!(colors, [None, saved(3), saved(2)]);
}

#[test]
fn the_grids_are_painted_lowest_priority_first_so_the_top_one_draws_on_top() {
    let paints = grid_paints(&list(), &SnapOptions::default(), None);
    let steps: Vec<_> = paints.iter().map(|p| p.step_mm).collect();
    assert_eq!(steps, [1.0, 0.5, 0.25], "base, middle, then the top grid");
}

#[test]
fn each_grid_counts_from_its_own_origin_and_a_board_sketch_adds_the_board_origin() {
    let paints = grid_paints(&list(), &SnapOptions::default(), None);
    assert_eq!(paints[2].origin, (0.5, -0.25));
    assert_eq!(paints[0].origin, (0.0, 0.0));

    let on_board = grid_paints(&list(), &SnapOptions::default(), Some((10.0, 20.0)));
    assert_eq!(on_board[2].origin, (10.5, 19.75));
    assert_eq!(on_board[0].origin, (10.0, 20.0));
}

#[test]
fn a_grid_paints_its_own_displays_and_multiplier() {
    let mut grids = list();
    grids[0].fine_display = GridDisplay::Dots;
    grids[0].coarse_display = GridDisplay::Hidden;
    grids[0].coarse_multiplier = 10;
    let paints = grid_paints(&grids, &SnapOptions::default(), None);
    let top = paints[2];
    assert_eq!(top.fine, GridDisplay::Dots);
    assert_eq!(top.coarse, GridDisplay::Hidden);
    assert_eq!(top.multiplier, 10);
}

#[test]
fn without_a_list_the_snap_options_one_grid_is_painted() {
    let snap = SnapOptions {
        grid_step_mm: 0.127,
        ..SnapOptions::default()
    };
    let paints = grid_paints(&[], &snap, None);
    assert_eq!(paints.len(), 1);
    assert_eq!(paints[0].step_mm, 0.127);
    assert_eq!(paints[0].color, None);
}
