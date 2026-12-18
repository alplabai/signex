//! Every other selectable board object moved by a drag (#2870): tracks,
//! free arcs and pads, fills, solid regions, pours, keepouts and cutouts,
//! strings, dimensions, drawings and rooms. A press on one carries it, or
//! the selection it is part of; the release moves them as one board undo
//! step (`signex_engine::pcb::item_move`, a room by `MoveRoom` with the
//! parts in it), snapped as a Move snaps. A locked object refuses at the
//! press, and the press then carries nothing.

use std::collections::BTreeSet;
use std::path::Path;

use signex_engine::pcb::item_move::move_items;
use signex_engine::pcb::placement::{self, PlacementRefusal};
use signex_engine::pcb::{BoardCommand, BoardCommandError, BoardItemId};
use signex_types::object_id::IdSource;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use super::command_log::BoardDrop;
use super::pcb_placement::refuse;
use crate::app::Signex;
use crate::app::engine_ids::app_ids;
use crate::pcb_canvas::{
    CarryKind, DraggedItems, DraggedSelection, PcbCarry, carried_item_ids, carry_delta,
    item_carry_delta, item_points, via_carry_delta,
};

/// The commands that move `items` and `rooms` of `board` by `delta`, one
/// undo step; refused whole when one is locked or a room is not a box. A
/// room takes its unlocked parts along, except the `carried_parts` the drag
/// moves itself, so each part moves by the offset once.
fn move_commands(
    board: &PcbBoard,
    items: &BTreeSet<Uuid>,
    rooms: &BTreeSet<Uuid>,
    carried_parts: &BTreeSet<Uuid>,
    delta: Point,
) -> Result<Vec<BoardCommand>, PlacementRefusal> {
    let ids: BTreeSet<BoardItemId> = carried_item_ids(board, items).into_iter().collect();
    let mut commands = if ids.is_empty() {
        Vec::new()
    } else {
        move_items(board, &ids, delta)?
    };
    for &id in rooms {
        let room = (board.rooms.iter().find(|r| r.uuid == id))
            .ok_or(BoardCommandError::RoomInvalid { field: "room" })?;
        if room.locked {
            return Err(BoardCommandError::RoomLocked(id).into());
        }
        if room.outline.bounds().is_none() {
            return Err(BoardCommandError::RoomInvalid { field: "outline" }.into());
        }
        if delta.x != 0.0 || delta.y != 0.0 {
            // `MoveRoom` with the parts the drag does not move already.
            let footprints = (room.members(&board.footprints))
                .filter(|fp| !fp.locked && !carried_parts.contains(&fp.uuid))
                .map(|fp| {
                    let to = Point::new(fp.position.x + delta.x, fp.position.y + delta.y);
                    (fp.uuid, to)
                })
                .collect();
            commands.push(BoardCommand::PlaceRoom {
                room: id,
                outline: room.outline.translated(delta.x, delta.y),
                footprints,
            });
        }
    }
    Ok(commands)
}

/// Why the whole selection `all` cannot be dragged: a locked or missing
/// footprint, via, object or room.
fn selection_refusal(board: &PcbBoard, all: &DraggedSelection) -> Option<PlacementRefusal> {
    let zero = Point::new(0.0, 0.0);
    let footprints = (!all.footprints.is_empty())
        .then(|| placement::editable_footprints(board, &all.footprints).err())
        .flatten();
    let vias = || {
        (!all.vias.is_empty())
            .then(|| placement::editable_vias(board, &all.vias).err())
            .flatten()
    };
    let rest = || {
        let (items, rooms) = (&all.rest.items, &all.rest.rooms);
        move_commands(board, items, rooms, &all.footprints, zero).err()
    };
    footprints.or_else(vias).or_else(rest)
}

/// The commands that move everything `carry` holds by `delta`: footprints
/// and vias, then the track and arc ends on them as one follow per track or
/// arc (`PcbCarry::following`, `following_arcs`; none with Ctrl), so one
/// from a moved pad to a moved via follows by both ends, then the other
/// objects and rooms. A track or arc carried whole moves whole, not again
/// by an end. One undo step.
fn mixed_commands(
    board: &PcbBoard,
    carry: &PcbCarry,
    delta: Point,
    new_ids: &mut dyn IdSource,
) -> Result<Vec<BoardCommand>, PlacementRefusal> {
    let mut commands = Vec::new();
    if !carry.footprints.is_empty() {
        commands.extend(placement::move_footprints_only(
            board,
            &carry.footprints,
            delta,
        )?);
    }
    if !carry.vias.is_empty() {
        commands.extend(placement::move_vias_only(board, &carry.vias, delta)?);
    }
    let arcs = follow_arc_command(board, carry, delta)?;
    commands.extend(follow_commands(board, carry, delta, new_ids));
    commands.extend(arcs);
    let (items, rooms) = (&carry.items, &carry.rooms);
    commands.extend(move_commands(
        board,
        items,
        rooms,
        &carry.footprints,
        delta,
    )?);
    Ok(commands)
}

/// The track ends that follow what `carry` holds (`PcbCarry::following`),
/// moved by `delta` and bent at the carry's corner as the drag preview draws
/// them, with their new legs added (`placement::stretch_commands`, #2513);
/// none for a zero offset.
fn follow_commands(
    board: &PcbBoard,
    carry: &PcbCarry,
    delta: Point,
    new_ids: &mut dyn IdSource,
) -> Vec<BoardCommand> {
    if delta.x == 0.0 && delta.y == 0.0 {
        return Vec::new();
    }
    let following = carry.following(board);
    placement::stretch_commands(board, &following, delta, carry.stretch_corner, new_ids)
}

/// The arc ends that follow what `carry` holds (`PcbCarry::following_arcs`,
/// #2725), moved by `delta`, refused as `placement::followed_arc_items`
/// refuses; none for a zero offset or when no arc follows. It takes no new
/// ids, so a refusal comes before the track legs take any.
fn follow_arc_command(
    board: &PcbBoard,
    carry: &PcbCarry,
    delta: Point,
) -> Result<Option<BoardCommand>, PlacementRefusal> {
    if delta.x == 0.0 && delta.y == 0.0 {
        return Ok(None);
    }
    let items = placement::followed_arc_items(board, &carry.following_arcs(board), delta)?;
    Ok((!items.is_empty()).then_some(BoardCommand::ReplaceItems { items }))
}

/// The commands that move what a drag carries by `delta`, one undo step: a
/// mixed carry by [`mixed_commands`]; vias or footprints with the tracks on
/// them (none with Ctrl); other objects and rooms with the tracks they
/// stretch. The drop and its Command Log Replay both build them here, so a
/// Replay bends the tracks as the drop did (#2513).
pub(crate) fn drag_commands(
    board: &PcbBoard,
    carry: &PcbCarry,
    delta: Point,
    new_ids: &mut dyn IdSource,
) -> Result<Vec<BoardCommand>, PlacementRefusal> {
    let (corner, leaves) = (carry.stretch_corner, carry.leaves_tracks);
    if carry.is_mixed() {
        return mixed_commands(board, carry, delta, new_ids);
    }
    if !carry.vias.is_empty() {
        return if leaves {
            placement::move_vias_only(board, &carry.vias, delta)
        } else {
            placement::move_vias(board, &carry.vias, delta, corner, new_ids)
        };
    }
    if carry.items.is_empty() && carry.rooms.is_empty() {
        return if leaves {
            placement::move_footprints_only(board, &carry.footprints, delta)
        } else {
            placement::move_commands(board, &carry.footprints, delta, corner, new_ids)
        };
    }
    let (items, rooms) = (&carry.items, &carry.rooms);
    let mut commands = move_commands(board, items, rooms, &carry.footprints, delta)?;
    let arcs = follow_arc_command(board, carry, delta)?;
    commands.extend(follow_commands(board, carry, delta, new_ids));
    commands.extend(arcs);
    Ok(commands)
}

/// What a Command Log Replay of `drop` carries (#2513): a drag carry with
/// its objects, offset, Ctrl state and corner, for [`drag_commands`].
pub(crate) fn carry_of_drop(drop: &BoardDrop) -> PcbCarry {
    let mut carry = PcbCarry::new(
        CarryKind::Drag,
        std::path::PathBuf::new(),
        None,
        drop.footprints.clone(),
    );
    carry.vias = drop.vias.clone();
    carry.items = drop.items.clone();
    carry.rooms = drop.rooms.clone();
    carry.delta = drop.delta;
    carry.leaves_tracks = drop.leaves_tracks;
    carry.stretch_corner = drop.corner;
    carry
}

/// The Command Log's record of a drop of `carry` by `delta`.
fn drop_of_carry(carry: &PcbCarry, delta: Point) -> BoardDrop {
    BoardDrop {
        footprints: carry.footprints.clone(),
        vias: carry.vias.clone(),
        items: carry.items.clone(),
        rooms: carry.rooms.clone(),
        delta,
        leaves_tracks: carry.leaves_tracks,
        corner: carry.stretch_corner,
    }
}

impl Signex {
    /// A press at `from` on a track, arc, area, string, dimension, drawing
    /// or room starts a drag of it. Whether it did.
    pub(super) fn start_item_drag(&mut self, path: &Path, from: Point, reach: f64) -> bool {
        start_item_drag(self, path, from, reach)
    }

    /// The offset of what `carry` holds for a pointer gone from `from` to
    /// `to`, under the Snap options.
    pub(super) fn item_drag_delta(
        &self,
        carry: &PcbCarry,
        from: Point,
        to: Point,
    ) -> Option<Point> {
        item_drag_delta(self, carry, from, to)
    }

    /// A drag just started on a member of the selection carries all of it
    /// (#2870): its footprints, vias, other objects and rooms, whichever
    /// member was pressed. A locked member refuses the whole drag at the
    /// press, which then carries nothing. A footprint text drag, a refused
    /// press and a press that replaced the selection are left as they are.
    /// It does not repaint: its callers repaint once the carry has its
    /// offset, so a footprint drag does not build the preview at no offset
    /// first (#3957). A via or item drag still repaints in `start_*` before.
    pub(super) fn widen_drag_to_selection(&mut self) {
        widen_drag_to_selection(self)
    }

    /// The offset of a mixed carry for a pointer gone from `from` to `to`:
    /// snapped by its footprints when it holds any, else by its vias, else
    /// as an item drag.
    pub(super) fn mixed_drag_delta(
        &self,
        carry: &PcbCarry,
        from: Point,
        to: Point,
    ) -> Option<Point> {
        mixed_drag_delta(self, carry, from, to)
    }

    /// Release a mixed drag at `to`: everything it carries moves by one
    /// offset as one undo step.
    pub(super) fn drop_mixed_carry(&mut self, carry: &PcbCarry, from: Point, to: Point) {
        drop_mixed_carry(self, carry, from, to)
    }

    /// Release an item drag at `to`: move what it carries, and stretch the
    /// tracks joined to a carried track's ends (#2513), as one step.
    pub(super) fn drop_item_carry(&mut self, carry: &PcbCarry, from: Point, to: Point) {
        drop_item_carry(self, carry, from, to)
    }

    /// Move what `carry` holds by `delta` ([`drag_commands`]) as one step,
    /// logged as an offset move with its corner so a Replay rebuilds the
    /// same bent tracks (#2513).
    pub(super) fn drop_dragged(&mut self, carry: &PcbCarry, delta: Option<Point>) {
        drop_dragged(self, carry, delta)
    }
}

fn start_item_drag(app: &mut Signex, path: &Path, from: Point, reach: f64) -> bool {
    let Some(dragged) = app
        .with_pcb_selection(|state, board| state.grab_items_for_drag(board, from, reach))
        .flatten()
    else {
        return false;
    };
    let DraggedItems { items, rooms } = dragged;
    let refused = (app.active_pcb()).and_then(|board| {
        let zero = Point::new(0.0, 0.0);
        move_commands(board, &items, &rooms, &BTreeSet::new(), zero).err()
    });
    let window = app.interaction_state.acting_window;
    let mut carry = PcbCarry::new(CarryKind::Drag, path.to_path_buf(), window, BTreeSet::new());
    carry.anchor = Some(from);
    carry.stretch_corner = pcb_geom::stretch_rule(app.interaction_state.board_corner_rule());
    match refused {
        Some(refusal) => refuse("Move", &refusal),
        None => {
            carry.items = items;
            carry.rooms = rooms;
        }
    }
    app.interaction_state.pcb_carry = Some(carry);
    app.refresh_pcb_highlight();
    true
}

fn item_drag_delta(app: &Signex, carry: &PcbCarry, from: Point, to: Point) -> Option<Point> {
    let board = app.active_pcb()?;
    let skip = carry.snap_skip(board);
    let mut points = item_points(board, &carry.items);
    let rooms = board.rooms.iter().filter(|r| carry.rooms.contains(&r.uuid));
    points.extend(rooms.flat_map(|r| r.outline.corners()));
    let view = app.pcb_snap_view();
    Some(item_carry_delta(board, &points, &skip, from, to, view))
}

fn widen_drag_to_selection(app: &mut Signex) {
    let Some(carry) = app
        .live_carry(CarryKind::Drag)
        .filter(|c| c.text.is_none() && (!c.carried().is_empty() || !c.rooms.is_empty()))
        .cloned()
    else {
        return;
    };
    let Some(all) = app.with_pcb_selection(|state, _| state.selection_for_drag()) else {
        return;
    };
    let inside = carry.footprints.is_subset(&all.footprints)
        && carry.vias.is_subset(&all.vias)
        && carry.items.is_subset(&all.rest.items)
        && carry.rooms.is_subset(&all.rest.rooms);
    let Some(board) = app.active_pcb().filter(|_| inside) else {
        return;
    };
    let refused = selection_refusal(board, &all);
    let via_tracks = !pcb_geom::tracks_on_vias(board, &all.vias).is_empty()
        || !pcb_geom::arcs_on_vias(board, &all.vias).is_empty();
    let corner = pcb_geom::stretch_rule(app.interaction_state.board_corner_rule());
    let Some(carry) = app.interaction_state.pcb_carry.as_mut() else {
        return;
    };
    carry.stretch_corner = corner;
    match refused {
        Some(refusal) => {
            refuse("Move", &refusal);
            carry.footprints.clear();
            carry.vias.clear();
            carry.items.clear();
            carry.rooms.clear();
            carry.via_tracks = false;
        }
        None => {
            carry.footprints = all.footprints;
            carry.vias = all.vias;
            carry.items = all.rest.items;
            carry.rooms = all.rest.rooms;
            carry.via_tracks = via_tracks;
        }
    }
}

fn mixed_drag_delta(app: &Signex, carry: &PcbCarry, from: Point, to: Point) -> Option<Point> {
    let board = app.active_pcb()?;
    let skip = carry.snap_skip(board);
    let view = app.pcb_snap_view();
    if !carry.footprints.is_empty() {
        return Some(carry_delta(board, &carry.footprints, &skip, from, to, view));
    }
    if !carry.vias.is_empty() {
        return Some(via_carry_delta(board, &carry.vias, &skip, from, to, view));
    }
    app.item_drag_delta(carry, from, to)
}

fn drop_mixed_carry(app: &mut Signex, carry: &PcbCarry, from: Point, to: Point) {
    let delta = app.mixed_drag_delta(carry, from, to);
    app.drop_dragged(carry, delta);
}

fn drop_item_carry(app: &mut Signex, carry: &PcbCarry, from: Point, to: Point) {
    let delta = app.item_drag_delta(carry, from, to);
    app.drop_dragged(carry, delta);
}

fn drop_dragged(app: &mut Signex, carry: &PcbCarry, delta: Option<Point>) {
    let built = delta.and_then(|delta| {
        let board = app.active_pcb()?;
        Some((delta, drag_commands(board, carry, delta, &mut app_ids())))
    });
    app.end_pcb_carry();
    if let Some((delta, built)) = built {
        let drop = drop_of_carry(carry, delta);
        app.ui_state.command_replay.note_drop(drop);
        app.run_placement("Move", built);
        app.ui_state.command_replay.forget_board_marks();
    }
}
