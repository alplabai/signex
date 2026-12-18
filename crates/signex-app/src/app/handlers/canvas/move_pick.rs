//! Click-click Move / Move Selection (#271): arming from the Active Bar and
//! resolving the picking press. The canvas owns the floating gesture and the
//! drop commits through `CanvasEvent::MoveSelected`, so this file only holds
//! the app-side arm.

use super::super::super::*;
use crate::canvas::MovePick;

impl Signex {
    /// Cancel an armed or floating click-click move on every window's
    /// canvas. The canvas drops a float whose epoch no longer matches, so
    /// this also covers a move already floating (tab switch, reload, undo,
    /// tool change).
    pub(crate) fn cancel_move_pick(&mut self) {
        cancel_move_pick(self)
    }

    /// Arm `pick` on the app state and the active canvas, then switch to the
    /// Select tool. Move Selection needs a selection to lift; with none it
    /// logs a hint and stays unarmed.
    pub(in crate::app) fn arm_move_pick(&mut self, pick: MovePick) {
        arm_move_pick(self, pick)
    }

    /// `drag_keep_connections` (#1266): arm a click-click Move whose float keeps
    /// the wires attached. With no schematic open it says so.
    pub(crate) fn arm_drag_keeping_connections(&mut self) {
        arm_drag_keeping_connections(self)
    }

    /// The canvas picked up the move at `(world_x, world_y)`: consume the arm
    /// and, for Move, make the object under the cursor the only selection.
    pub(crate) fn handle_canvas_move_picked(&mut self, world_x: f64, world_y: f64) {
        handle_canvas_move_picked(self, world_x, world_y)
    }
}

fn cancel_move_pick(app: &mut Signex) {
    app.ui_state.command_replay.drop_pending_move();
    app.ui_state.move_pick = None;
    let cancel = |canvas: &mut crate::canvas::CanvasSlot| {
        canvas.move_pick = None;
        canvas.keep_connections_next = false;
        canvas.move_epoch += 1;
    };
    cancel(&mut app.interaction_state.canvas);
    for canvas in app.interaction_state.canvases.values_mut() {
        cancel(canvas);
    }
}

fn arm_move_pick(app: &mut Signex, pick: MovePick) {
    if pick == MovePick::Selection && app.interaction_state.active_canvas().selected.is_empty() {
        crate::diagnostics::log_warning("Select something to move first");
        return;
    }
    app.clear_transient_schematic_tool_state();
    app.interaction_state.current_tool = Tool::Select;
    app.ui_state.move_pick = Some(pick);
    let canvas = app.interaction_state.active_canvas_mut();
    canvas.move_pick = Some(pick);
    canvas.clear_overlay_cache();
    crate::diagnostics::log_info(match pick {
        MovePick::Object => "Click an object to move it (Esc to cancel)",
        MovePick::Selection => {
            "Click a reference point, then click where it should go (Esc to cancel)"
        }
    });
}

fn arm_drag_keeping_connections(app: &mut Signex) {
    if !app.has_active_schematic() {
        crate::diagnostics::log_info("Drag with connections works on schematic sheets");
        return;
    }
    app.arm_move_pick(MovePick::Object);
    app.interaction_state
        .active_canvas_mut()
        .keep_connections_next = true;
    crate::diagnostics::log_info(
        "Click an object to drag it with its wires attached (Esc to cancel)",
    );
}

fn handle_canvas_move_picked(app: &mut Signex, world_x: f64, world_y: f64) {
    let pick = app.ui_state.move_pick.take();
    let canvas = app.interaction_state.active_canvas_mut();
    canvas.move_pick = None;
    // The float the canvas just started carries the keep-wires intent.
    canvas.keep_connections_next = false;
    if pick == Some(MovePick::Object) {
        let filters = &app.interaction_state.selection_filters;
        let hit = app.active_render_snapshot().and_then(|snapshot| {
            crate::schematic_runtime::hit_test::hit_test_styled(
                snapshot,
                &app.interaction_state.active_canvas().designators,
                world_x,
                world_y,
                app.active_wire_widths(),
            )
            .filter(|h| crate::app::passes_filter(h, snapshot, filters))
        });
        if let Some(hit) = hit {
            app.interaction_state.active_canvas_mut().selected = vec![hit];
            // A union member lifts its whole union (#2745).
            app.expand_selection_to_unions();
            app.update_selection_info();
        } else {
            // The canvas already floats; with nothing to lift the old
            // selection would move instead, so cancel the float.
            app.interaction_state.active_canvas_mut().move_epoch += 1;
        }
    }
    app.interaction_state
        .active_canvas_mut()
        .clear_overlay_cache();
}
