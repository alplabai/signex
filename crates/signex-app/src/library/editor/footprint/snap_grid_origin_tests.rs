//! #3284: the cursor snaps to the active grid counted from that grid's own
//! origin, not the footprint's zero; the base grid at (0, 0) snaps as it
//! always did.

use super::snap::{SnapKind, snap_cursor};
use super::state::FootprintEditorState;

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
}

#[test]
fn a_point_snaps_relative_to_the_grids_origin_not_the_footprint_zero() {
    let mut state = FootprintEditorState::empty();
    let content = crate::library::editor::footprint::state::FootprintContent::empty();
    state.add_grid();
    state.set_active_grid_step(1.0);
    assert!(state.set_grid_origin(0, 0, 0.25));
    assert!(state.set_grid_origin(0, 1, -0.4));
    assert_eq!(state.active_grid_idx, 0, "the new grid is active");

    let snapped = snap_cursor((3.3, 2.9), None, &state, &content, None);
    assert_eq!(snapped.kind, SnapKind::Grid);
    // x lands on 0.25 + n, y on -0.4 + n.
    assert!(close(snapped.pos, (3.25, 2.6)), "{:?}", snapped.pos);
}

#[test]
fn the_base_grid_snaps_from_the_footprint_zero() {
    let mut state = FootprintEditorState::empty();
    let content = crate::library::editor::footprint::state::FootprintContent::empty();
    state.add_grid();
    state.set_grid_origin(0, 0, 0.25);
    let base = state.base_grid_idx();
    assert!(state.activate_grid(base));

    let snapped = snap_cursor((3.3, 2.9), None, &state, &content, None);
    assert!(close(snapped.pos, (3.0, 3.0)), "{:?}", snapped.pos);
}

#[test]
fn the_lattice_origin_is_the_active_grids_own() {
    let mut state = FootprintEditorState::empty();

    assert_eq!(state.grid_lattice_origin_mm(), (0.0, 0.0));
    state.add_grid();
    state.set_grid_origin(0, 0, 1.5);
    assert_eq!(state.grid_lattice_origin_mm(), (1.5, 0.0));
    state.activate_grid(1);
    assert_eq!(state.grid_lattice_origin_mm(), (0.0, 0.0));
}
