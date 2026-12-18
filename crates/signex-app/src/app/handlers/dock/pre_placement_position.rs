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
        handle_pre_placement_position(self, msg)
    }

    /// The anchor of the wire being drawn, if one is.
    pub(crate) fn wire_anchor(&self) -> Option<Point> {
        wire_anchor(self)
    }

    /// The cursor moved over the sheet: the untyped Location fields follow
    /// it, snapped as a click there would place.
    pub(crate) fn pre_placement_cursor_moved(&mut self, x: f64, y: f64) {
        pre_placement_cursor_moved(self, x, y)
    }

    /// Forget the typed position, so the next object starts from the cursor.
    pub(crate) fn clear_typed_position(&mut self) {
        clear_typed_position(self)
    }

    /// Whether OK runs the wire tool's typed Start and End.
    fn places_typed_wire(&self) -> bool {
        places_typed_wire(self)
    }

    /// The Start and End a typed wire is placed from: the typed coordinates
    /// over the wire's anchor (Start) and the cursor.
    fn typed_wire_ends(&self) -> Option<(Point, Point)> {
        typed_wire_ends(self)
    }

    /// Why OK cannot place at the typed position, if it cannot: a field
    /// that does not read, a coordinate the file cannot store, or a typed
    /// wire whose ends meet. OK then keeps the pause and the typed fields.
    fn typed_position_refusal(&self) -> Option<MessageId> {
        typed_position_refusal(self)
    }

    /// OK / Enter: resume placement and keep pre_placement so the next click
    /// uses the values just edited; a typed position places the next object
    /// there at once (#2532). A typed position OK cannot place, refused up
    /// front or by the engine, keeps the form, the typed fields and the
    /// pause, so Esc still restores it (#2640).
    pub(crate) fn confirm_pre_placement(&mut self) -> Task<Message> {
        confirm_pre_placement(self)
    }

    /// A typed position: place the next object there, as a click at that
    /// point would (no snapping: the typed point is exact). The wire tool
    /// places one straight wire from Start to End. The typed position is
    /// then forgotten; a failed placement keeps it, says why in Messages
    /// and answers `false`. No typed position answers `true` (nothing to do).
    fn place_at_typed_position(&mut self) -> (Task<Message>, bool) {
        place_at_typed_position(self)
    }
}

fn handle_pre_placement_position(app: &mut Signex, msg: &PrePlacementPositionMsg) {
    match msg {
        PrePlacementPositionMsg::FieldTyped(field, text) => {
            let ctx = &app.document_view.panel_ctx;
            let reads = ctx.read_coordinate(*field, text).is_some();
            if let Some(pp) = app.document_view.panel_ctx.pre_placement.as_mut() {
                pp.position.typed(*field, text.clone(), reads);
            }
        }
        PrePlacementPositionMsg::AnchorPicked(h, v) => {
            if let Some(pp) = app.document_view.panel_ctx.pre_placement.as_mut() {
                pp.justify_h = *h;
                pp.justify_v = *v;
            }
            let canvas = app.interaction_state.active_canvas_mut();
            if let Some(g) = &mut canvas.ghost_label {
                g.justify = *h;
            }
            if let Some(g) = &mut canvas.ghost_text {
                g.justify_h = *h;
            }
        }
    }
}

fn wire_anchor(app: &Signex) -> Option<Point> {
    if app.interaction_state.wire_drawing {
        app.interaction_state.wire_points.last().copied()
    } else {
        None
    }
}

fn pre_placement_cursor_moved(app: &mut Signex, x: f64, y: f64) {
    if app.document_view.panel_ctx.pre_placement.is_none() {
        return;
    }
    let (x, y) = if app.interaction_state.current_tool == Tool::Wire {
        app.snap_wire_point(app.active_render_snapshot(), x, y)
    } else {
        app.snap_to_grid(x, y)
    };
    let anchor = app.wire_anchor();
    if let Some(pp) = app.document_view.panel_ctx.pre_placement.as_mut() {
        pp.cursor_x_mm = x;
        pp.cursor_y_mm = y;
        pp.position.wire_anchor = anchor;
    }
}

fn clear_typed_position(app: &mut Signex) {
    if let Some(pp) = app.document_view.panel_ctx.pre_placement.as_mut() {
        pp.position.clear_typed();
    }
}

fn places_typed_wire(app: &Signex) -> bool {
    let pp = app.document_view.panel_ctx.pre_placement.as_ref();
    pp.is_some_and(|pp| pp.kind == PrePlacementKind::Wire)
        && app.interaction_state.current_tool == Tool::Wire
        && app.interaction_state.placement.is_none()
}

fn typed_wire_ends(app: &Signex) -> Option<(Point, Point)> {
    let ctx = &app.document_view.panel_ctx;
    let pp = ctx.pre_placement.as_ref()?;
    let cursor = Point::new(pp.cursor_x_mm, pp.cursor_y_mm);
    let start = pp.position.start(app.wire_anchor().unwrap_or(cursor), ctx);
    Some((start, pp.position.end(cursor, ctx)))
}

fn typed_position_refusal(app: &Signex) -> Option<MessageId> {
    let ctx = &app.document_view.panel_ctx;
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
    if app.places_typed_wire() && app.typed_wire_ends().is_some_and(meets) {
        return Some(ids::PROPERTIES_PRE_PLACEMENT_ENDS_MEET);
    }
    None
}

fn confirm_pre_placement(app: &mut Signex) -> Task<Message> {
    if let Some(why) = app.typed_position_refusal() {
        crate::diagnostics::log_warning(t!(app.ui_state.i18n, why).into_string());
        return Task::none();
    }
    let was_paused = app.interaction_state.active_canvas().placement_paused;
    let pause = app.interaction_state.placement_pause.clone();
    app.interaction_state.active_canvas_mut().placement_paused = false;
    app.interaction_state.end_sheet_placement_pause();
    let (task, placed) = app.place_at_typed_position();
    if !placed {
        app.interaction_state.active_canvas_mut().placement_paused = was_paused;
        app.interaction_state.placement_pause = pause;
    }
    task
}

fn place_at_typed_position(app: &mut Signex) -> (Task<Message>, bool) {
    let ctx = &app.document_view.panel_ctx;
    let Some(pp) = ctx.pre_placement.as_ref() else {
        return (Task::none(), true);
    };
    if !pp.position.is_typed() {
        return (Task::none(), true);
    }
    let task = if app.places_typed_wire() {
        let Some((start, end)) = app.typed_wire_ends() else {
            return (Task::none(), true);
        };
        if !app.place_wire_segment(start, end) {
            let why = ids::PROPERTIES_PRE_PLACEMENT_WIRE_NOT_PLACED;
            crate::diagnostics::log_warning(t!(app.ui_state.i18n, why).into_string());
            return (Task::none(), false);
        }
        if app.interaction_state.wire_drawing {
            app.interaction_state.wire_points = vec![end];
            app.interaction_state.active_canvas_mut().wire_preview = vec![end];
        }
        Task::none()
    } else {
        let cursor = Point::new(pp.cursor_x_mm, pp.cursor_y_mm);
        let at = pp.position.start(cursor, ctx);
        app.click_with_tool(
            (at.x, at.y),
            (at.x, at.y),
            crate::app::handlers::canvas::WirePoint::EndsWire,
        )
    };
    app.clear_typed_position();
    (task, true)
}
