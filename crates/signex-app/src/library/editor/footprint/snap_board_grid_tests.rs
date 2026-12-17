//! #2727 (Caner, 2026-12-16): a board sketch snaps to the board's extra
//! grid that a placement tool on the board view takes, the first one for
//! non-components, when one of its nodes is in reach; else the sketch's own
//! grid. A footprint sketch has no board grid.

use std::sync::Arc;

use signex_types::pcb::Point;
use signex_types::pcb_options::{BoardGrid, MARK_COLORS};
use uuid::Uuid;

use super::snap::{SnapKind, SnapResult, snap_cursor};
use super::state::{BoardBackdrop, DEFAULT_PX_PER_MM, FootprintContent, FootprintEditorState};

fn close(a: (f64, f64), b: (f64, f64)) -> bool {
    (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
}

/// A 0.635 mm grid from (1.1, 2.2).
fn board_grid(components: bool, non_components: bool) -> BoardGrid {
    BoardGrid {
        uuid: Uuid::nil(),
        name: "Fine".into(),
        step_mm: 0.635,
        origin: Point::new(1.1, 2.2),
        color: MARK_COLORS[1],
        components,
        non_components,
    }
}

/// A board sketch over a board with `grids`, at the default zoom, so a
/// node is in reach within 8 / 30 mm.
fn board_state(grids: Vec<BoardGrid>) -> FootprintEditorState {
    let mut state = FootprintEditorState::empty();
    state.view_px_per_mm = DEFAULT_PX_PER_MM;
    state.board_backdrop = Some(Arc::new(BoardBackdrop {
        grids,
        ..BoardBackdrop::default()
    }));
    state
}

fn snap(state: &FootprintEditorState, raw: (f64, f64)) -> SnapResult {
    snap_cursor(raw, None, state, &FootprintContent::empty(), None)
}

#[test]
fn near_a_board_grid_node_the_cursor_lands_on_it() {
    let state = board_state(vec![board_grid(false, true)]);
    let hit = snap(&state, (3.055, 3.43));
    assert_eq!(hit.kind, SnapKind::Grid);
    // 1.1 + 3 steps, 2.2 + 2 steps: the board grid's node, not the
    // sketch's 1 mm grid point (3, 3).
    assert!(close(hit.pos, (3.005, 3.47)), "{:?}", hit.pos);
}

#[test]
fn away_from_every_board_grid_node_the_sketch_grid_takes_it() {
    let state = board_state(vec![board_grid(false, true)]);
    // Half a step from the board grid's nodes on both axes.
    let hit = snap(&state, (1.4175, 2.5175));
    assert_eq!(hit.kind, SnapKind::Grid);
    assert!(close(hit.pos, (1.0, 3.0)), "{:?}", hit.pos);
}

#[test]
fn the_first_grid_for_non_components_is_the_one_snapped_to() {
    let mut other = board_grid(true, false);
    other.step_mm = 0.1;
    other.origin = Point::new(0.0, 0.0);
    // The components-only grid is passed over, as on the board view.
    let state = board_state(vec![other.clone(), board_grid(false, true)]);
    let hit = snap(&state, (3.055, 3.43));
    assert!(close(hit.pos, (3.005, 3.47)), "{:?}", hit.pos);

    let only_components = board_state(vec![other]);
    let hit = snap(&only_components, (3.055, 3.43));
    assert!(close(hit.pos, (3.0, 3.0)), "the sketch grid: {:?}", hit.pos);
}

#[test]
fn the_grids_snap_switch_turns_the_board_grid_off_too() {
    let mut state = board_state(vec![board_grid(false, true)]);
    state.snap_options.snap_to_grids = false;
    let hit = snap(&state, (3.055, 3.43));
    assert_eq!(hit.kind, SnapKind::Raw);
    assert!(close(hit.pos, (3.055, 3.43)), "{:?}", hit.pos);
}

#[test]
fn a_footprint_sketch_has_no_board_grid() {
    let mut state = board_state(vec![board_grid(false, true)]);
    state.board_backdrop = None;
    let hit = snap(&state, (3.055, 3.43));
    assert!(close(hit.pos, (3.0, 3.0)), "{:?}", hit.pos);
}

#[test]
fn from_board_carries_the_boards_grids_in_priority_order() {
    let mut board: signex_types::pcb::PcbBoard =
        serde_json::from_value(serde_json::json!({ "uuid": Uuid::nil() })).unwrap();
    let grids = vec![board_grid(true, false), board_grid(false, true)];
    board.options.grids = grids.clone();
    let backdrop = BoardBackdrop::from_board(&board);
    assert_eq!(backdrop.grids, grids);
    let point_grid = backdrop.point_grid().expect("a grid for non-components");
    assert_eq!(point_grid.step_mm, 0.635);
}
