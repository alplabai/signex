//! Edits of board items named by uuid: the lock (#2407, #2582), a via's span
//! and per-layer sizes (#2401), and a pad's sizes and shape (#2242). Each is
//! one undo step, named as the Properties row that makes the same edit, and
//! answers with what the board then holds.

use std::path::Path;

use serde_json::{Value, json};
use signex_engine::pcb::lock::is_locked;
use signex_engine::pcb::primitive_edit::{PadEdit, ViaEdit, pad_edit_command, via_edit_command};
use signex_engine::pcb::{BoardCommand, BoardItemId};
use signex_i18n_ids::ids;
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Pad, PadShape, PcbBoard, Point};
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_stack::parse_layer_sizes;
use uuid::Uuid;

use super::board::{BoardAnswer, item_ids, labelled_edit};
use super::{CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::core::typed_mm::{mm_corners, mm_pair, parse_number};
use crate::app::state::DocumentState;
use crate::app::state::queries::text;

impl DocumentState {
    /// `lock_board_items document=.. ids=..`.
    pub(super) fn plan_lock_board_items(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_lock(self, call, operands, true)
    }

    /// `unlock_board_items document=.. ids=..`.
    pub(super) fn plan_unlock_board_items(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_lock(self, call, operands, false)
    }

    /// `set_via_span document=.. ids=.. layers=TopCopper,Inner2Copper`.
    pub(super) fn plan_set_via_span(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.board_for(call, operands, "`set_via_span`")?;
        let vias = item_ids(operands)?;
        let [from, to] = span(operands)?;
        let command = via_edit_command(board, vias, ViaEdit::Span(from, to))
            .map_err(|refusal| refusal.to_string())?;
        let held = vias.to_vec();
        let answer =
            BoardAnswer::read(move |path, engine, _| via_spans(path, engine.board(), &held));
        labelled_edit(path, board, command, ids::PCB_PRIM_VIA_NAME, answer)
    }

    /// `set_layer_sizes document=.. ids=.. sizes=..`: vias (a diameter per
    /// layer) or pads (`<x>x<y>` per layer), all of one kind.
    pub(super) fn plan_set_layer_sizes(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.board_for(call, operands, "`set_layer_sizes`")?;
        let items = item_ids(operands)?;
        let sizes = text(operands, "sizes").unwrap_or_default();
        let is_via = |id: &Uuid| board.vias.iter().any(|v| v.uuid == *id);
        let (command, label) = if items.iter().all(is_via) {
            let edit = ViaEdit::Sizes(parse_layer_sizes(sizes, parse_number)?);
            let command = via_edit_command(board, items, edit);
            (command, ids::PCB_PRIM_VIA_STACK)
        } else if let Some(pads) = pads_of(board, items) {
            let edit = PadEdit::Sizes(parse_layer_sizes(sizes, |size| mm_pair(size, 'x'))?);
            let command = pad_edit_command(board, &pads, &edit);
            (command, ids::PCB_PRIM_PAD_STACK)
        } else {
            let reason = "`ids` names vias, or pads, of the board; not both and nothing else";
            return Err(reason.to_string().into());
        };
        let command = command.map_err(|refusal| refusal.to_string())?;
        let held = items.to_vec();
        let answer =
            BoardAnswer::read(move |path, engine, _| layer_sizes(path, engine.board(), &held));
        labelled_edit(path, board, command, label, answer)
    }

    /// `set_pad_shape document=.. ids=.. shape=.. [delta=<x>,<y>]
    /// [corners=<x>,<y>;..]`: footprint pads take the shape with the
    /// parameters it reads, in pad-local mm. A trapezoid needs `delta`, a
    /// custom pad `corners`; the board's rule (`signex_types::pcb_pad_shape`)
    /// refuses ones that make no copper.
    pub(super) fn plan_set_pad_shape(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (path, board) = self.board_for(call, operands, "`set_pad_shape`")?;
        let named = item_ids(operands)?;
        let edit = pad_geometry(operands)?;
        let pads = named_pads(board, named)?;
        let command =
            pad_edit_command(board, &pads, &edit).map_err(|refusal| refusal.to_string())?;
        let held = named.to_vec();
        let answer =
            BoardAnswer::read(move |path, engine, _| pad_shapes(path, engine.board(), &held));
        labelled_edit(path, board, command, ids::PCB_PRIM_SHAPE, answer)
    }
}

/// The command that leaves `items` of `board` locked, or unlocked. Items
/// already so are left out; `None` when none is left.
pub(crate) fn lock_command(
    board: &PcbBoard,
    items: &[BoardItemId],
    locked: bool,
) -> Option<BoardCommand> {
    let items: Vec<(BoardItemId, bool)> = items
        .iter()
        .filter(|id| is_locked(board, **id) != locked)
        .map(|id| (*id, locked))
        .collect();
    (!items.is_empty()).then_some(BoardCommand::SetItemsLocked { items })
}

fn plan_lock(
    docs: &DocumentState,
    call: &CommandCall,
    operands: &OperandValues,
    locked: bool,
) -> Result<CommandPlan, PlanRefusal> {
    let (path, board) = docs.board_for(call, operands, "the lock")?;
    let named = item_ids(operands)?;
    let items = named
        .iter()
        .map(|id| lockable_item(board, *id).ok_or_else(|| not_lockable(*id)))
        .collect::<Result<Vec<_>, _>>()?;
    let verb = if locked { "locked" } else { "unlocked" };
    let answer = json!({
        "document": path,
        "locked": locked,
        "ids": named,
        "edits": named.len(),
        "summary": format!("{verb} {} items", named.len()),
    });
    let command = lock_command(board, &items, locked);
    let answer = BoardAnswer::Planned(answer);
    labelled_edit(path, board, command, ids::PCB_PRIM_LOCK, answer)
}

fn not_lockable(id: Uuid) -> String {
    format!("{id} is not a track, via, arc, string, dimension, drawing or copper area on the board")
}

/// The lockable item with uuid `id` on `board`: a track, via, arc, string,
/// dimension, drawing or copper area.
fn lockable_item(board: &PcbBoard, id: Uuid) -> Option<BoardItemId> {
    let free = &board.free;
    [
        (board.segments.iter().any(|s| s.uuid == id)).then_some(BoardItemId::Segment(id)),
        (board.vias.iter().any(|v| v.uuid == id)).then_some(BoardItemId::Via(id)),
        (board.zones.iter().any(|z| z.uuid == id)).then_some(BoardItemId::Zone(id)),
        (board.texts.iter().any(|t| t.uuid == id)).then_some(BoardItemId::Text(id)),
        (free.arcs.iter().any(|a| a.uuid == id)).then_some(BoardItemId::Arc(id)),
        (free.dimensions.iter().any(|d| d.uuid == id)).then_some(BoardItemId::Dimension(id)),
        (board.graphics.iter().any(|g| g.uuid == id)).then_some(BoardItemId::Graphic(id)),
    ]
    .into_iter()
    .flatten()
    .next()
}

/// The two copper layers `layers` names.
fn span(operands: &OperandValues) -> Result<[CopperLayer; 2], String> {
    let layers: Option<Vec<CopperLayer>> = text(operands, "layers")
        .unwrap_or_default()
        .split(',')
        .map(|name| parse_pcb_layer(name.trim()).and_then(|l| l.copper()))
        .collect();
    layers
        .and_then(|layers| layers.try_into().ok())
        .ok_or_else(|| "`layers` names two copper layers, as TopCopper,Inner2Copper".to_string())
}

/// `pads` of the board's footprints, each with its footprint; `None` when
/// one names no such pad.
fn pads_of(board: &PcbBoard, pads: &[Uuid]) -> Option<Vec<(Uuid, Uuid)>> {
    pads.iter()
        .map(|id| {
            let has_pad = |pads: &[Pad]| pads.iter().any(|p| p.uuid == *id);
            let owner = board.footprints.iter().find(|fp| has_pad(&fp.pads))?;
            Some((owner.uuid, *id))
        })
        .collect()
}

/// [`pads_of`] for an edit that takes pads only.
pub(super) fn named_pads(board: &PcbBoard, pads: &[Uuid]) -> Result<Vec<(Uuid, Uuid)>, String> {
    pads_of(board, pads)
        .filter(|pads| !pads.is_empty())
        .ok_or_else(|| "`ids` names pads of the board's footprints and nothing else".to_string())
}

/// The `shape`, `delta` and `corners` operands as one pad edit.
fn pad_geometry(operands: &OperandValues) -> Result<PadEdit, String> {
    let shape = text(operands, "shape")
        .ok_or_else(|| "`set_pad_shape` needs the operand `shape`".to_string())
        .and_then(pad_shape_named)?;
    let trapezoid_delta = match text(operands, "delta") {
        None => Point::ZERO,
        Some(raw) => mm_pair(raw, ',')
            .ok_or_else(|| format!("`delta` must be <x>,<y> in mm, not `{raw}`"))?,
    };
    let custom_outline = text(operands, "corners").map_or(Ok(Vec::new()), mm_corners)?;
    Ok(PadEdit::Geometry {
        shape,
        trapezoid_delta,
        custom_outline,
    })
}

/// The pad shape a command's `shape` names.
pub(super) fn pad_shape_named(token: &str) -> Result<PadShape, String> {
    Ok(match token.trim() {
        "circle" => PadShape::Circle,
        "rect" => PadShape::Rect,
        "oval" => PadShape::Oval,
        "roundrect" => PadShape::RoundRect,
        "trapezoid" => PadShape::Trapezoid,
        "custom" => PadShape::Custom,
        other => {
            return Err(format!(
                "`{other}` is not a pad shape (circle, rect, oval, roundrect, trapezoid, custom)"
            ));
        }
    })
}

/// The span and type of `vias` as the board holds them.
fn via_spans(path: &Path, board: &PcbBoard, vias: &[Uuid]) -> Value {
    let vias: Vec<Value> = board
        .vias
        .iter()
        .filter(|v| vias.contains(&v.uuid))
        .map(|v| json!({ "id": v.uuid, "layers": v.layers, "via_type": v.via_type }))
        .collect();
    json!({ "document": path, "edits": vias.len(), "vias": vias })
}

/// The per-layer sizes of the vias and pads `items` names.
fn layer_sizes(path: &Path, board: &PcbBoard, items: &[Uuid]) -> Value {
    let vias = board
        .vias
        .iter()
        .filter(|v| items.contains(&v.uuid))
        .map(|v| json!({ "id": v.uuid, "layer_sizes": v.layer_sizes }));
    let pads =
        pads_named(board, items).map(|p| json!({ "id": p.uuid, "layer_sizes": p.layer_sizes }));
    let held: Vec<Value> = vias.chain(pads).collect();
    json!({ "document": path, "edits": held.len(), "items": held })
}

/// The shape of `pads` and what it reads.
fn pad_shapes(path: &Path, board: &PcbBoard, pads: &[Uuid]) -> Value {
    let held: Vec<Value> = pads_named(board, pads)
        .map(|p| {
            json!({
                "id": p.uuid,
                "shape": p.shape,
                "trapezoid_delta": p.trapezoid_delta,
                "custom_outline": p.custom_outline,
            })
        })
        .collect();
    json!({ "document": path, "edits": held.len(), "pads": held })
}

/// The footprint pads `ids` names, in the board's order.
pub(super) fn pads_named<'a>(
    board: &'a PcbBoard,
    ids: &'a [Uuid],
) -> impl Iterator<Item = &'a Pad> {
    (board.footprints.iter().flat_map(|fp| fp.pads.iter())).filter(move |p| ids.contains(&p.uuid))
}
