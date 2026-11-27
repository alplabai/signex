//! The Location of the pre-placement form (#2532): typed coordinates and
//! the justification anchor, the cursor the untyped fields follow, and OK
//! placing the next object at the typed point. A field keeps its text and
//! is read at use in the unit and page origin of that moment (#2640).

use iced::Task;
use signex_i18n::{MessageId, ids, t};
use signex_types::schematic::Point;

use crate::panels::{CoordinateReader as _, PrePlacementKind, PrePlacementPositionMsg};

use super::super::super::*;

impl Signex {
    /// A typed coordinate, kept as its text (it is read in the panel's unit,
    /// Y from the sheet's page origin, when used), or a picked
    /// justification anchor, which the ghost of a label or text follows.
    pub(super) fn handle_pre_placement_position(&mut self, msg: &PrePlacementPositionMsg) {
        match msg {
            PrePlacementPositionMsg::FieldTyped(field, text) => {
                let ctx = &self.document_view.panel_ctx;
                let reads = ctx.read_coordinate(*field, text).is_some();
                if let Some(pp) = self.document_view.panel_ctx.pre_placement.as_mut() {
                    pp.position.typed(*field, text.clone(), reads);
                }
            }
            PrePlacementPositionMsg::AnchorPicked(h, v) => {
                if let Some(pp) = self.document_view.panel_ctx.pre_placement.as_mut() {
                    pp.justify_h = *h;
                    pp.justify_v = *v;
                }
                let canvas = self.interaction_state.active_canvas_mut();
                if let Some(g) = &mut canvas.ghost_label {
                    g.justify = *h;
                }
                if let Some(g) = &mut canvas.ghost_text {
                    g.justify_h = *h;
                }
            }
        }
    }

    /// The anchor of the wire being drawn, if one is.
    pub(crate) fn wire_anchor(&self) -> Option<Point> {
        if self.interaction_state.wire_drawing {
            self.interaction_state.wire_points.last().copied()
        } else {
            None
        }
    }

    /// The cursor moved over the sheet: the untyped Location fields follow
    /// it, snapped as a click there would place.
    pub(crate) fn pre_placement_cursor_moved(&mut self, x: f64, y: f64) {
        if self.document_view.panel_ctx.pre_placement.is_none() {
            return;
        }
        let (x, y) = if self.interaction_state.current_tool == Tool::Wire {
            self.snap_wire_point(self.active_render_snapshot(), x, y)
        } else {
            self.snap_to_grid(x, y)
        };
        let anchor = self.wire_anchor();
        if let Some(pp) = self.document_view.panel_ctx.pre_placement.as_mut() {
            pp.cursor_x_mm = x;
            pp.cursor_y_mm = y;
            pp.position.wire_anchor = anchor;
        }
    }

    /// Forget the typed position, so the next object starts from the cursor.
    pub(crate) fn clear_typed_position(&mut self) {
        if let Some(pp) = self.document_view.panel_ctx.pre_placement.as_mut() {
            pp.position.clear_typed();
        }
    }

    /// Whether OK runs the wire tool's typed Start and End.
    fn places_typed_wire(&self) -> bool {
        let pp = self.document_view.panel_ctx.pre_placement.as_ref();
        pp.is_some_and(|pp| pp.kind == PrePlacementKind::Wire)
            && self.interaction_state.current_tool == Tool::Wire
            && self.interaction_state.placement.is_none()
    }

    /// The Start and End a typed wire is placed from: the typed coordinates
    /// over the wire's anchor (Start) and the cursor.
    fn typed_wire_ends(&self) -> Option<(Point, Point)> {
        let ctx = &self.document_view.panel_ctx;
        let pp = ctx.pre_placement.as_ref()?;
        let cursor = Point::new(pp.cursor_x_mm, pp.cursor_y_mm);
        let start = pp.position.start(self.wire_anchor().unwrap_or(cursor), ctx);
        Some((start, pp.position.end(cursor, ctx)))
    }

    /// Why OK cannot place at the typed position, if it cannot: a field
    /// that does not read, a coordinate the file cannot store, or a typed
    /// wire whose ends meet. OK then keeps the pause and the typed fields.
    fn typed_position_refusal(&self) -> Option<MessageId> {
        let ctx = &self.document_view.panel_ctx;
        let pp = ctx.pre_placement.as_ref()?;
        if !pp.position.is_typed() {
            return None;
        }
        if pp.position.has_invalid() {
            return Some(ids::PROPERTIES_PRE_PLACEMENT_FIELD_NOT_LENGTH);
        }
        if pp.position.has_unstorable(ctx) {
            return Some(ids::PROPERTIES_PRE_PLACEMENT_FIELD_TOO_FAR);
        }
        // The rule `place_wire_segment` refuses by (`signex_net::pt_key`).
        let meets = |(a, b): (Point, Point)| signex_net::pt_key(&a) == signex_net::pt_key(&b);
        if self.places_typed_wire() && self.typed_wire_ends().is_some_and(meets) {
            return Some(ids::PROPERTIES_PRE_PLACEMENT_ENDS_MEET);
        }
        None
    }

    /// OK / Enter: resume placement and keep pre_placement so the next click
    /// uses the values just edited; a typed position places the next object
    /// there at once (#2532). A typed position OK cannot place, refused up
    /// front or by the engine, keeps the form, the typed fields and the
    /// pause, so Esc still restores it (#2640).
    pub(crate) fn confirm_pre_placement(&mut self) -> Task<Message> {
        if let Some(why) = self.typed_position_refusal() {
            crate::diagnostics::log_warning(t!(self.ui_state.i18n, why).into_string());
            return Task::none();
        }
        let was_paused = self.interaction_state.active_canvas().placement_paused;
        let pause = self.interaction_state.placement_pause.clone();
        self.interaction_state.active_canvas_mut().placement_paused = false;
        self.interaction_state.end_sheet_placement_pause();
        let (task, placed) = self.place_at_typed_position();
        if !placed {
            self.interaction_state.active_canvas_mut().placement_paused = was_paused;
            self.interaction_state.placement_pause = pause;
        }
        task
    }

    /// A typed position: place the next object there, as a click at that
    /// point would (no snapping: the typed point is exact). The wire tool
    /// places one straight wire from Start to End. The typed position is
    /// then forgotten; a failed placement keeps it, says why in Messages
    /// and answers `false`. No typed position answers `true` (nothing to do).
    fn place_at_typed_position(&mut self) -> (Task<Message>, bool) {
        let ctx = &self.document_view.panel_ctx;
        let Some(pp) = ctx.pre_placement.as_ref() else {
            return (Task::none(), true);
        };
        if !pp.position.is_typed() {
            return (Task::none(), true);
        }
        let task = if self.places_typed_wire() {
            let Some((start, end)) = self.typed_wire_ends() else {
                return (Task::none(), true);
            };
            if !self.place_wire_segment(start, end) {
                let why = ids::PROPERTIES_PRE_PLACEMENT_WIRE_NOT_PLACED;
                crate::diagnostics::log_warning(t!(self.ui_state.i18n, why).into_string());
                return (Task::none(), false);
            }
            if self.interaction_state.wire_drawing {
                self.interaction_state.wire_points = vec![end];
                self.interaction_state.active_canvas_mut().wire_preview = vec![end];
            }
            Task::none()
        } else {
            let cursor = Point::new(pp.cursor_x_mm, pp.cursor_y_mm);
            let at = pp.position.start(cursor, ctx);
            self.click_with_tool(
                (at.x, at.y),
                (at.x, at.y),
                crate::app::handlers::canvas::WirePoint::EndsWire,
            )
        };
        self.clear_typed_position();
        (task, true)
    }
}
