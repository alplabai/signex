//! The Dimension tools that sit on an arc or circle: Radial (#2507),
//! Diameter and Center Mark (#2906). One click on the arc or circle (a
//! round pad's rim or its round drill hole too, #3611) places the
//! dimension, its leader from the centre toward the click, as one undo
//! step; it then follows the circle as it moves
//! (`signex_engine::pcb::dimension_refit`).

use crate::app::engine_ids::app_ids;
use signex_i18n::{ids, t};
use signex_types::pcb::Point;
use signex_types::pcb_dimension_kind::DimensionKind;

use crate::app::Signex;
use crate::app::pcb_tools::BoardPlaceTool;

impl Signex {
    /// A click of the Dimension tool of `kind` (a kind on a circle) at
    /// `at`: the dimension on the arc or circle there, or a note that there
    /// is none.
    pub(super) fn circle_dimension_clicked(&mut self, kind: DimensionKind, at: Point) {
        circle_dimension_clicked(self, kind, at)
    }
}

fn circle_dimension_clicked(app: &mut Signex, kind: DimensionKind, at: Point) {
    let (Some(board), Some(layer)) = (app.active_pcb(), app.active_board_layer()) else {
        return;
    };
    let base = app.tool_dimension_defaults();
    let defaults = &app.interaction_state.pcb_tool_defaults;
    match defaults.circle_dimension(kind, board, &base, &mut app_ids(), at, layer) {
        Some(dimension) => app.place_dimension(kind, dimension),
        None if kind == DimensionKind::Radial => {
            let note = t!(app.ui_state.i18n, ids::PCB_TOOL_NO_RADIAL_DIMENSION);
            crate::diagnostics::log_warning(note.into_string());
        }
        None => {
            let i18n = &app.ui_state.i18n;
            let tool = t!(i18n, BoardPlaceTool::Dimension(kind).name()).into_string();
            let note = t!(i18n, ids::PCB_TOOL_NO_CIRCLE_DIMENSION, "tool" => tool);
            app.note_board_tool(note.into_string());
        }
    }
}
