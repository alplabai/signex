//! The Dimension tools that take a list of clicks (#2906), each finished by
//! Esc, a right-click or a double-click, which places it as one undo step:
//! - Baseline: the base, then each measured point (one at least);
//! - Datum: the origin, then each feature (one at least), measured along
//!   X; the axis is changed in Properties afterwards;
//! - Leader: the tip, which points at the object under it and follows it,
//!   then each elbow, then where the text goes; the text starts empty and
//!   is written in Properties afterwards.
//!
//! Esc with too few clicks drops them, as for any shape. Baseline and
//! datum points are free points: they follow nothing.

use signex_engine::pcb::draw;
use signex_types::object_id::IdSource;
use signex_types::pcb::Point;
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_types::pcb_dimension_style::DimensionDefaults;
use signex_types::pcb_layer::PcbLayer;

use super::BoardToolDefaults;
use crate::app::Signex;
use crate::app::engine_ids::app_ids;
use crate::app::pcb_tools::BoardPlaceTool;

/// Whether `kind` is placed from a list of clicks finished by Esc.
fn is_listed(kind: DimensionKind) -> bool {
    matches!(
        kind,
        DimensionKind::Baseline | DimensionKind::Datum | DimensionKind::Leader
    )
}

impl BoardToolDefaults {
    /// The baseline, datum or leader dimension its tool places from
    /// `clicks`, styled as [`Self::dimension`] styles one; `None` with too
    /// few clicks.
    pub fn listed_dimension(
        &self,
        kind: DimensionKind,
        base: &DimensionDefaults,
        ids: &mut dyn IdSource,
        clicks: &[Point],
        layer: PcbLayer,
    ) -> Option<BoardDimension> {
        let dimension = draw::new_listed_dimension(kind, ids.next_id(), clicks, layer)?;
        Some(self.styled_dimension(base, dimension))
    }
}

impl Signex {
    /// A Baseline, Datum or Leader click at `at`: one more point (a click
    /// on the last point adds nothing; a double-click there finishes).
    pub(super) fn listed_dimension_clicked(&mut self, at: Point) {
        listed_dimension_clicked(self, at)
    }

    /// Esc, a right-click or a double-click while a Baseline, Datum or
    /// Leader tool has clicks: place the dimension they make and start the
    /// next. Whether it placed one; with too few clicks nothing is placed
    /// and the clicks stay for the caller to drop.
    pub(crate) fn finish_listed_dimension(&mut self) -> bool {
        finish_listed_dimension(self)
    }
}

fn listed_dimension_clicked(app: &mut Signex, at: Point) {
    if let Some(session) = app.own_board_tool_mut()
        && session.points.last() != Some(&at)
    {
        session.points.push(at);
    }
}

fn finish_listed_dimension(app: &mut Signex) -> bool {
    let Some(session) = app.own_board_tool() else {
        return false;
    };
    let BoardPlaceTool::Dimension(kind) = session.tool else {
        return false;
    };
    if !is_listed(kind) {
        return false;
    }
    let (Some(board), Some(layer)) = (app.active_pcb(), app.active_board_layer()) else {
        return false;
    };
    let base = app.tool_dimension_defaults();
    let defaults = &app.interaction_state.pcb_tool_defaults;
    let made = defaults.listed_dimension(kind, &base, &mut app_ids(), &session.points, layer);
    let Some(dimension) = made else {
        return false;
    };
    let dimension = draw::with_leader_object(board, dimension);
    if let Some(session) = app.own_board_tool_mut() {
        session.points.clear();
    }
    app.place_dimension(kind, dimension);
    app.refresh_pcb_highlight();
    true
}
