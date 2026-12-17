//! #2727 (Caner, 2026-12-16) through `Signex::update`: the board's extra
//! grids are drawn in the board sketch and snapped to, read-only. They are
//! edited in the board options only: the sketch's Grid Manager lists the
//! sketch's own grids, and nothing done in the sketch writes the board.

use signex_sketch::entity::EntityKind;
use signex_types::pcb::Point as BoardPoint;
use signex_types::pcb_options::{BoardGrid, MARK_COLORS};

use super::tests::{board_sketch_data, near, sketch_edit, sketching, sketching_with};
use crate::app::Signex;
use crate::library::editor::footprint::snap::{SnapKind, snap_cursor};
use crate::library::messages::FootprintEditorMsg;

/// A 0.635 mm grid from (1.1, 2.2) for non-components.
fn fine_grid() -> BoardGrid {
    BoardGrid {
        uuid: uuid::Uuid::from_u128(7),
        name: "Fine".into(),
        step_mm: 0.635,
        origin: BoardPoint::new(1.1, 2.2),
        color: MARK_COLORS[1],
        components: false,
        non_components: true,
    }
}

/// The sketch Grid Manager's rows as Properties shows them.
fn grid_rows(app: &Signex) -> Vec<(String, f64, [f64; 2])> {
    let ctx = app.document_view.panel_ctx.footprint_editor.as_ref();
    let ctx = ctx.expect("the sketch Properties");
    ctx.grids
        .iter()
        .map(|g| (g.name.clone(), g.step_mm, g.origin))
        .collect()
}

/// Place a sketch Point at `at` on the board sketch.
fn place_point(app: &mut Signex, at: (f64, f64)) {
    let board = app.board_sketch_in_view().expect("on").board_path.clone();
    let place = FootprintEditorMsg::SketchPlacePoint {
        x_mm: at.0,
        y_mm: at.1,
    };
    sketch_edit(app, &board, place);
}

#[test]
fn a_board_grid_is_snapped_to_but_never_edited_from_the_sketch() {
    let (mut app, _tmp) = sketching_with(|board| board.options.grids = vec![fine_grid()]);
    let options_before = app.active_pcb().expect("the board").options.clone();

    let hit = {
        let session = app.interaction_state.board_sketch.as_ref().expect("on");
        let state = &session.editor.gui.state;
        let sketch = session.working_sketch();
        snap_cursor(
            (3.055, 3.43),
            Some(&sketch),
            state,
            &session.editor.draft.content,
            None,
        )
    };
    assert_eq!(hit.kind, SnapKind::Grid);
    // The board grid's node (1.1 + 3 steps, 2.2 + 2 steps), not the
    // sketch grid's (3, 3).
    assert!(near(hit.pos.0, 3.005) && near(hit.pos.1, 3.47), "{hit:?}");

    place_point(&mut app, hit.pos);
    let placed = board_sketch_data(&app)
        .entities
        .iter()
        .any(|e| match e.kind {
            EntityKind::Point { x, y } => near(x, hit.pos.0) && near(y, hit.pos.1),
            _ => false,
        });
    assert!(placed, "the point sits on the board grid node");

    let board = app.active_pcb().expect("the board");
    assert_eq!(board.options, options_before, "the board options untouched");
    let session = app.interaction_state.board_sketch.as_ref().expect("on");
    let backdrop = session.editor.gui.state.board_backdrop.as_deref();
    let carried = &backdrop.expect("the backdrop").grids;
    assert_eq!(
        carried, &options_before.grids,
        "drawn as the board has them"
    );
    assert_eq!(carried.len(), 1);

    // The sketch Grid Manager lists the sketch's own grids, the same as on
    // a board with no extra grid, and no board grid.
    let (mut plain, _plain_tmp) = sketching();
    place_point(&mut plain, hit.pos);
    let rows = grid_rows(&app);
    assert_eq!(rows, grid_rows(&plain));
    assert!(rows.iter().all(|(name, ..)| name != "Fine"), "{rows:?}");
}
