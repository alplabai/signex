//! The live ring restore (#3499): after every new edit the board engine
//! puts back, in the same undo step, each removed ring that copper of its
//! item's net now touches, locked or not (it only adds copper). Only the
//! nets whose copper the run added or changed are read, so an edit far from
//! any removed ring builds no net graph.

use std::collections::BTreeSet;

use pcb_geom::copper_layers;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::CopperLayer;

use super::pad_rings::{PadShapeScope, candidates, ring_contacts};
use crate::pcb::command::{BoardCommand, BoardPatch, BoardPatchKind};
use crate::pcb::dimension_refit::follow_up;
use crate::pcb::error::BoardCommandError;
use crate::pcb::items::BoardItemId;
use crate::pcb::primitive_edit::{RingItem, RingSet};

/// The inverses and patches of a run, with [`touched_rings_command`]
/// applied after it when it owes one, in the same undo step.
pub(crate) fn restore_touched_rings(
    board: &mut PcbBoard,
    inverses: Vec<BoardCommand>,
    patches: Vec<BoardPatch>,
) -> Result<(Vec<BoardCommand>, Vec<BoardPatch>), BoardCommandError> {
    match touched_rings_command(board, &patches) {
        Some(restore) => follow_up(board, inverses, patches, restore),
        None => Ok((inverses, patches)),
    }
}

/// The command that puts back each effective removed ring that copper of
/// its item's net now touches, on the nets `patches` changed; `None` when
/// there is none. A pass-by that does not touch the ring brings nothing
/// back, and a stale token is left as it is.
fn touched_rings_command(board: &PcbBoard, patches: &[BoardPatch]) -> Option<BoardCommand> {
    if !signex_types::pcb_pad_rings::board_has_removed_rings(board) {
        return None;
    }
    let scope = PadShapeScope {
        nets: changed_nets(board, patches),
        ..PadShapeScope::default()
    };
    if scope.nets.as_ref().is_some_and(BTreeSet::is_empty) {
        return None;
    }
    let removed: Vec<_> = candidates(board, &scope)
        .into_iter()
        .filter(|c| !c.removed.is_empty())
        .collect();
    let items: Vec<(RingItem, u32)> = removed.iter().map(|c| (c.item, c.net)).collect();
    let contacts = ring_contacts(board, &items);
    let sets: Vec<RingSet> = removed
        .iter()
        .filter_map(|candidate| {
            let touched = copper_layers(*contacts.get(&candidate.item)?);
            let back: Vec<CopperLayer> = (candidate.removed.iter().copied())
                .filter(|layer| touched.contains(layer))
                .collect();
            (!back.is_empty()).then(|| RingSet {
                item: candidate.item,
                rings: candidate.tokens_without(&back),
            })
        })
        .collect();
    (!sets.is_empty()).then_some(BoardCommand::SetRemovedRings { rings: sets })
}

/// The nets whose copper `patches` added, moved or changed, read on the
/// board after the run; `None` when a patch changes copper it does not
/// name (a stack or board sketch edit), so every net is read. Deleted copper
/// never touches a ring, and a patch of no copper adds no net.
fn changed_nets(board: &PcbBoard, patches: &[BoardPatch]) -> Option<BTreeSet<u32>> {
    use BoardPatchKind as K;
    let mut nets = BTreeSet::new();
    for patch in patches {
        match patch.kind {
            K::ItemsAdded
            | K::ItemsRestored
            | K::ItemsReplaced
            | K::PadsReplaced
            | K::FootprintMoved
            | K::FootprintRotated
            | K::FootprintFlipped
            | K::FootprintReplaced
            | K::NetsChanged
            | K::RingsSet
            | K::RoomsChanged => {
                for id in &patch.items {
                    nets.extend(item_nets(board, *id));
                }
            }
            K::LayerStackChanged | K::BoardSketchReplaced => return None,
            K::OutlineReplaced
            | K::ItemsDeleted
            | K::FootprintTextSet
            | K::FootprintLinkSet
            | K::FootprintLockSet
            | K::FootprintPropertySet
            | K::FootprintComponentSet
            | K::GridChanged
            | K::SetupChanged
            | K::OptionsChanged
            | K::ItemsLockSet
            | K::GraphicsChanged
            | K::PanelChanged
            // A whole board put back is the state it held, rings and all.
            | K::BoardReplaced => {}
        }
    }
    Some(nets)
}

/// The nets of the copper `id` names on `board`: a footprint's pads' nets.
fn item_nets(board: &PcbBoard, id: BoardItemId) -> Vec<u32> {
    let pad_net = |pad: &signex_types::pcb::Pad| pad.net.as_ref().map_or(0, |n| n.number);
    match id {
        BoardItemId::Segment(uuid) => (board.segments.iter())
            .filter(|s| s.uuid == uuid)
            .map(|s| s.net)
            .collect(),
        BoardItemId::Via(uuid) => (board.vias.iter())
            .filter(|v| v.uuid == uuid)
            .map(|v| v.net)
            .collect(),
        BoardItemId::Zone(uuid) => (board.zones.iter())
            .filter(|z| z.uuid == uuid)
            .map(|z| z.net)
            .collect(),
        BoardItemId::Arc(uuid) => (board.free.arcs.iter())
            .filter(|a| a.uuid == uuid)
            .map(|a| a.net)
            .collect(),
        BoardItemId::FreePad(uuid) => (board.free.pads.iter())
            .filter(|p| p.uuid == uuid)
            .map(pad_net)
            .collect(),
        BoardItemId::Footprint(uuid) => (board.footprints.iter())
            .filter(|f| f.uuid == uuid)
            .flat_map(|f| f.pads.iter().map(pad_net))
            .collect(),
        BoardItemId::Text(_) | BoardItemId::Dimension(_) | BoardItemId::Graphic(_) => Vec::new(),
    }
}
