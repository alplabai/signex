//! #3284: the Grid Manager's list: the order is the priority, the last row
//! is the base grid and never moves or goes, a reorder keeps the active row
//! the same grid, and the list round-trips through the stored form.

use signex_library::{Footprint, FpGrid, FpGridDisplay};
use signex_types::pcb_options::MARK_COLORS;

use super::{FootprintEditorState, GridDisplay};

fn state() -> FootprintEditorState {
    FootprintEditorState::from_footprint(&Footprint::empty("t"))
}

/// A state with the base grid and three extras: "Grid 4", "Grid 3", "Grid 2"
/// from the top, then the base grid.
fn four_grids() -> FootprintEditorState {
    let mut state = state();
    for _ in 0..3 {
        state.add_grid();
    }
    state
}

fn names(state: &FootprintEditorState) -> Vec<&str> {
    state.grids.iter().map(|g| g.name.as_str()).collect()
}

fn active_name(state: &FootprintEditorState) -> &str {
    &state.grids[state.active_grid_idx].name
}

#[test]
fn a_new_editor_has_the_base_grid_alone() {
    let state = state();
    assert_eq!(names(&state), ["Global Snap Grid"]);
    assert_eq!(state.base_grid_idx(), 0);
    assert_eq!(state.grids[0].color, MARK_COLORS[0]);
    assert_eq!(state.grids[0].origin, [0.0, 0.0]);
    assert_eq!(state.stored_grids(), FpGrid::default_list());
}

#[test]
fn add_puts_the_grid_on_top_and_activates_it() {
    let mut state = state();
    state.grids[0].step_mm = 0.5;
    state.add_grid();
    assert_eq!(names(&state), ["Grid 2", "Global Snap Grid"]);
    assert_eq!(state.active_grid_idx, 0);
    assert_eq!(state.grids[0].step_mm, 0.5, "seeded from the active row");
    assert_eq!(state.snap_options.grid_step_mm, 0.5);
    assert_eq!(state.grids[0].color, MARK_COLORS[0]);
    assert_eq!(state.base_grid_idx(), 1, "the base grid stays last");
}

#[test]
fn the_base_grid_neither_moves_nor_goes_nor_takes_a_drop() {
    let mut state = four_grids();
    let before = names(&state).join(",");
    let base = state.base_grid_idx();
    assert!(!state.delete_grid(base));
    assert!(!state.move_grid(base, true));
    assert!(!state.move_grid(base - 1, false), "no step past the extras");
    assert!(!state.drop_grid(0, base));
    assert!(!state.drop_grid(base, 0));
    assert!(!state.move_grid(0, true), "the top cannot go higher");
    assert!(!state.drop_grid(1, 1));
    assert_eq!(names(&state).join(","), before);
}

#[test]
fn a_move_and_a_drop_reorder_and_the_active_row_stays_the_same_grid() {
    let mut state = four_grids();
    assert_eq!(
        names(&state),
        ["Grid 4", "Grid 3", "Grid 2", "Global Snap Grid"]
    );

    state.activate_grid(1);
    assert_eq!(active_name(&state), "Grid 3");
    assert!(state.move_grid(1, true));
    assert_eq!(
        names(&state),
        ["Grid 3", "Grid 4", "Grid 2", "Global Snap Grid"]
    );
    assert_eq!(active_name(&state), "Grid 3", "the moved row stays active");

    assert!(state.drop_grid(2, 0));
    assert_eq!(
        names(&state),
        ["Grid 2", "Grid 3", "Grid 4", "Global Snap Grid"]
    );
    assert_eq!(
        active_name(&state),
        "Grid 3",
        "a row it passed stays active"
    );

    assert!(state.drop_grid(0, 2));
    assert_eq!(
        names(&state),
        ["Grid 3", "Grid 4", "Grid 2", "Global Snap Grid"]
    );
    assert_eq!(active_name(&state), "Grid 3");
}

#[test]
fn delete_removes_an_extra_grid_and_keeps_the_active_one() {
    let mut state = four_grids();
    state.activate_grid(2);
    assert!(state.delete_grid(0));
    assert_eq!(names(&state), ["Grid 3", "Grid 2", "Global Snap Grid"]);
    assert_eq!(active_name(&state), "Grid 2");
    assert!(state.delete_grid(1), "the active grid itself may go");
    assert_eq!(names(&state), ["Grid 3", "Global Snap Grid"]);
    assert!(state.active_grid_idx <= state.base_grid_idx());
}

#[test]
fn color_steps_through_the_palette_and_origin_takes_finite_numbers() {
    let mut state = four_grids();
    assert!(state.step_grid_color(0));
    assert_eq!(state.grids[0].color, MARK_COLORS[1]);
    for _ in 0..5 {
        state.step_grid_color(0);
    }
    assert_eq!(state.grids[0].color, MARK_COLORS[0], "the palette wraps");
    assert!(!state.step_grid_color(9));

    assert!(state.set_grid_origin(0, 0, 1.5));
    assert!(state.set_grid_origin(0, 1, -2.0));
    assert_eq!(state.grids[0].origin, [1.5, -2.0]);
    assert!(!state.set_grid_origin(0, 0, 1.5), "unchanged");
    assert!(!state.set_grid_origin(0, 0, f64::NAN));
    assert!(!state.set_grid_origin(0, 2, 1.0));
    assert!(!state.rename_grid(0, "  "));
    assert!(state.rename_grid(0, "Fine"));
    assert_eq!(state.grids[0].name, "Fine");
}

#[test]
fn the_list_round_trips_through_the_stored_form_in_order() {
    let mut state = four_grids();
    state.step_grid_color(1);
    state.set_grid_origin(2, 0, 0.25);
    state.grids[0].fine_display = GridDisplay::Dots;
    let stored = state.stored_grids();
    assert_eq!(stored.len(), 4);
    assert_eq!(stored[0].fine_display, FpGridDisplay::Dots);

    let mut back = self::state();
    back.use_stored_grids(&stored);
    assert_eq!(back.grids, state.grids);
    assert_eq!(back.stored_grids(), stored);

    back.use_stored_grids(&[]);
    assert_eq!(
        back.stored_grids(),
        FpGrid::default_list(),
        "none is the defaults"
    );
}

#[test]
fn a_stored_step_the_snap_cannot_use_reads_as_one_millimetre() {
    let mut stored = FpGrid::default_list();
    stored[0].step_mm = 0.0;
    stored[0].coarse_multiplier = 0;
    let mut state = state();
    state.use_stored_grids(&stored);
    assert_eq!(state.grids[0].step_mm, 1.0);
    assert_eq!(state.grids[0].coarse_multiplier, 1);
}
