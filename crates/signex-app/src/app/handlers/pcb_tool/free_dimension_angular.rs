//! The Angular Dimension tool (#2906): a click on the first straight edge
//! (a track or a drawn line, a board-edge line among them), a click on the
//! second, then a click for the arc, whose distance from the vertex is
//! the arc's radius and whose side picks which of the four angles the
//! edges make is measured. A click on nothing straight, or a second edge
//! parallel to the first, adds nothing and says why. The placed dimension
//! is one undo step and follows its edges as they move
//! (`signex_engine::pcb::dimension_edges`).

use signex_engine::pcb::draw::{self, AngularRefusal};
use signex_i18n::{MessageId, ids, t};
use signex_types::object_id::IdSource;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::DimensionKind;
use signex_types::pcb_dimension_style::DimensionDefaults;
use signex_types::pcb_layer::PcbLayer;

use super::BoardToolDefaults;
use super::free::PreviewId;
use crate::app::Signex;
use crate::app::engine_ids::app_ids;

/// What the Messages panel and the status bar say for `why`.
fn refusal_note(why: AngularRefusal) -> MessageId {
    match why {
        AngularRefusal::NotStraight => ids::PCB_TOOL_ANGULAR_NOT_STRAIGHT,
        AngularRefusal::Parallel => ids::PCB_TOOL_ANGULAR_PARALLEL,
        AngularRefusal::NoArc => ids::PCB_TOOL_NO_DIMENSION,
    }
}

impl BoardToolDefaults {
    /// The angular dimension the Angular Dimension tool places from its
    /// three clicks, styled as [`Self::dimension`] styles one.
    pub fn angular_dimension(
        &self,
        board: &PcbBoard,
        base: &DimensionDefaults,
        ids: &mut dyn IdSource,
        clicks: (Point, Point, Point),
        layer: PcbLayer,
    ) -> Result<BoardDimension, AngularRefusal> {
        let dimension = draw::new_angular_dimension(board, ids.next_id(), clicks, layer)?;
        Ok(self.styled_dimension(base, dimension))
    }

    /// What the next Angular Dimension click places, `clicks` the two edge
    /// clicks and the pointer; nothing before both edges are picked.
    pub fn angular_preview(
        &self,
        board: &PcbBoard,
        base: &DimensionDefaults,
        clicks: &[Point],
        layer: PcbLayer,
    ) -> Option<BoardDimension> {
        let &[first, second, toward] = clicks else {
            return None;
        };
        self.angular_dimension(board, base, &mut PreviewId, (first, second, toward), layer)
            .ok()
    }
}

impl Signex {
    /// An Angular Dimension click at `at`: the first or the second edge,
    /// kept when it is straight (and the second not parallel to the
    /// first), else said why; or the arc, which places the dimension.
    pub(super) fn angular_dimension_clicked(&mut self, at: Point) {
        let (Some(board), Some(session)) = (self.active_pcb(), self.own_board_tool()) else {
            return;
        };
        let checked = match session.points[..] {
            [] => draw::angular_edge(board, at).map(|_| None),
            [first] => draw::angular_edges(board, first, at).map(|_| None),
            [first, second, ..] => {
                let Some(layer) = self.active_board_layer() else {
                    return;
                };
                let base = self.tool_dimension_defaults();
                let defaults = &self.interaction_state.pcb_tool_defaults;
                let clicks = (first, second, at);
                defaults
                    .angular_dimension(board, &base, &mut app_ids(), clicks, layer)
                    .map(Some)
            }
        };
        match checked {
            Ok(None) => {
                if let Some(session) = self.own_board_tool_mut() {
                    session.points.push(at);
                }
            }
            Ok(Some(dimension)) => {
                if let Some(session) = self.own_board_tool_mut() {
                    session.points.clear();
                }
                self.place_dimension(DimensionKind::Angular, dimension);
            }
            Err(why) => {
                let note = t!(self.ui_state.i18n, refusal_note(why)).into_string();
                self.note_board_tool(note);
            }
        }
    }
}
