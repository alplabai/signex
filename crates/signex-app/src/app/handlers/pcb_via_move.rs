//! Vias moved by a drag: a press on a via carries it, the release moves it
//! as one board undo step through `signex_engine::pcb::placement`, which
//! refuses a locked via. The track ends on it follow as they do for a
//! footprint's pads (#2379); once Ctrl has been down in the drag they stay.

use std::collections::BTreeSet;
use std::path::Path;

use signex_engine::pcb::placement;
use signex_types::pcb::Point;

use super::pcb_placement::refuse;
use crate::app::Signex;
use crate::pcb_canvas::{CarryKind, PcbCarry, via_carry_delta};

impl Signex {
    /// A press at `from` on a via starts a drag of it. Whether it did. A
    /// locked via refuses at once, and the press then carries nothing.
    pub(super) fn start_via_drag(&mut self, path: &Path, from: Point, reach: f64) -> bool {
        start_via_drag(self, path, from, reach)
    }

    /// The offset of the vias `carry` holds for a pointer gone from `from`
    /// to `to`, under the Snap options.
    pub(super) fn via_drag_delta(&self, carry: &PcbCarry, from: Point, to: Point) -> Option<Point> {
        via_drag_delta(self, carry, from, to)
    }

    /// The offset the preview shows: the drag's, or none while the drop
    /// there would be refused, so the preview shows what a release leaves.
    pub(super) fn via_preview_delta(
        &self,
        carry: &PcbCarry,
        from: Point,
        to: Point,
    ) -> Option<Point> {
        via_preview_delta(self, carry, from, to)
    }

    /// Release a via drag at `to`: move the vias as one step.
    pub(super) fn drop_via_carry(&mut self, carry: &PcbCarry, from: Point, to: Point) {
        drop_via_carry(self, carry, from, to)
    }
}

fn start_via_drag(app: &mut Signex, path: &Path, from: Point, reach: f64) -> bool {
    let Some(vias) = app
        .with_pcb_selection(|state, board| state.grab_vias_for_drag(board, from, reach))
        .flatten()
    else {
        return false;
    };
    let refused = app
        .active_pcb()
        .and_then(|board| placement::editable_vias(board, &vias).err());
    let window = app.interaction_state.acting_window;
    let mut carry = PcbCarry::new(CarryKind::Drag, path.to_path_buf(), window, BTreeSet::new());
    carry.anchor = Some(from);
    carry.stretch_corner = pcb_geom::stretch_rule(app.interaction_state.board_corner_rule());
    match refused {
        Some(refusal) => refuse("Move", &refusal),
        None => {
            carry.via_tracks = app.active_pcb().is_some_and(|board| {
                !pcb_geom::tracks_on_vias(board, &vias).is_empty()
                    || !pcb_geom::arcs_on_vias(board, &vias).is_empty()
            });
            carry.vias = vias;
        }
    }
    app.interaction_state.pcb_carry = Some(carry);
    app.refresh_pcb_highlight();
    true
}

fn via_drag_delta(app: &Signex, carry: &PcbCarry, from: Point, to: Point) -> Option<Point> {
    let board = app.active_pcb()?;
    Some(via_carry_delta(
        board,
        &carry.vias,
        &carry.snap_skip(board),
        from,
        to,
        app.pcb_snap_view(),
    ))
}

fn via_preview_delta(app: &Signex, carry: &PcbCarry, from: Point, to: Point) -> Option<Point> {
    let delta = app.via_drag_delta(carry, from, to)?;
    let board = app.active_pcb()?;
    let refused = !carry.leaves_tracks
        && placement::move_vias(
            board,
            &carry.vias,
            delta,
            carry.stretch_corner,
            &mut crate::app::engine_ids::app_ids(),
        )
        .is_err();
    Some(if refused { Point::new(0.0, 0.0) } else { delta })
}

fn drop_via_carry(app: &mut Signex, carry: &PcbCarry, from: Point, to: Point) {
    // Logged with its offset and corner rule, so a Replay bends the
    // tracks on the vias as this drop does (#2513).
    let delta = app.via_drag_delta(carry, from, to);
    app.drop_dragged(carry, delta);
}
