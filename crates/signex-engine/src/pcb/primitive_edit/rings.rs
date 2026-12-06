//! The removed rings of vias and through-hole pads (#3499): the copper
//! layers on which Remove Unused Pad Shapes took the ring off. Set through
//! [`BoardCommand::SetRemovedRings`], whose inverse holds the lists it
//! replaced. The command does not read locks: it only stores which rings
//! are drawn, and Restore and the live restore put rings back on locked
//! vias too; the Remove tool leaves locked items out itself.

use std::collections::HashSet;

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Pad, PcbBoard};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_pad_rings::{
    RemovedRingsFault, RingSpan, outer_pad_fault, removed_rings_fault, ring_layers,
};
use signex_types::pcb_stack::board_copper_layers;
use uuid::Uuid;

use crate::pcb::command::{Applied, BoardCommand, BoardPatch, BoardPatchKind};
use crate::pcb::error::BoardCommandError;
use crate::pcb::items::BoardItemId;

/// A via or pad whose rings a [`RingSet`] sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RingItem {
    Via(Uuid),
    Pad { footprint: Uuid, pad: Uuid },
    FreePad(Uuid),
}

impl RingItem {
    /// The board item a patch names: the via, the free pad, or the
    /// footprint of a pad.
    pub fn board_item(self) -> BoardItemId {
        match self {
            Self::Via(id) => BoardItemId::Via(id),
            Self::Pad { footprint, .. } => BoardItemId::Footprint(footprint),
            Self::FreePad(id) => BoardItemId::FreePad(id),
        }
    }
}

/// The whole removed-ring list of one item, as layer tokens.
#[derive(Debug, Clone, PartialEq)]
pub struct RingSet {
    pub item: RingItem,
    pub rings: Vec<String>,
}

/// The removed-ring list of `item` on `board`.
pub fn rings_of(board: &PcbBoard, item: RingItem) -> Option<&Vec<String>> {
    match item {
        RingItem::Via(id) => board
            .vias
            .iter()
            .find(|v| v.uuid == id)
            .map(|v| &v.removed_rings),
        RingItem::Pad { footprint, pad } => board
            .footprints
            .iter()
            .find(|f| f.uuid == footprint)
            .and_then(|f| f.pads.iter().find(|p| p.uuid == pad))
            .map(|p| &p.removed_rings),
        RingItem::FreePad(id) => board
            .free
            .pads
            .iter()
            .find(|p| p.uuid == id)
            .map(|p| &p.removed_rings),
    }
}

/// Set each item's list. Refused whole, before any write, for an item gone
/// or named twice, a list that names a token that is not copper or a layer
/// twice, or a layer the list does not hold already that the item does not
/// span or the board does not have. A stale layer the list holds (outside
/// the span, or one a stack edit took off) may stay, as the file keeps it.
pub(in crate::pcb) fn set(
    board: &mut PcbBoard,
    sets: Vec<RingSet>,
) -> Result<Applied, BoardCommandError> {
    let copper = board_copper_layers(&board.layers);
    let mut seen = HashSet::with_capacity(sets.len());
    for set in &sets {
        let id = set.item.board_item();
        if !seen.insert(set.item) {
            return Err(BoardCommandError::DuplicateItem(id));
        }
        let span = span_of(board, set.item).ok_or_else(|| not_found(set.item))?;
        if let Some(fault) = removed_rings_fault(&set.rings) {
            return Err(BoardCommandError::RemovedRings(fault));
        }
        let held_tokens = rings_of(board, set.item).cloned().unwrap_or_default();
        let is_pad = !matches!(set.item, RingItem::Via(_));
        if let Some(fault) = (is_pad)
            .then(|| outer_pad_fault(&set.rings, &held_tokens))
            .flatten()
        {
            return Err(BoardCommandError::RemovedRings(fault));
        }
        let held = ring_layers(&held_tokens);
        let missing = (set.rings.iter().zip(ring_layers(&set.rings))).find(|(_, layer)| {
            !held.contains(layer) && !(copper.contains(layer) && span.contains(*layer))
        });
        if let Some((token, _)) = missing {
            return Err(BoardCommandError::RemovedRings(
                RemovedRingsFault::OutsideSpan(token.clone()),
            ));
        }
    }
    write_lists(board, sets)
}

/// Put back lists a [`set`] replaced: the inverse of it and of itself.
/// Only the items are checked; the lists were on the board before, so an
/// undo or redo always replays, stale tokens and all.
pub(in crate::pcb) fn restore(
    board: &mut PcbBoard,
    sets: Vec<RingSet>,
) -> Result<Applied, BoardCommandError> {
    if let Some(set) = sets.iter().find(|set| rings_of(board, set.item).is_none()) {
        return Err(not_found(set.item));
    }
    write_lists(board, sets)
}

/// Write each list, the items checked present; the inverse holds the old
/// lists.
fn write_lists(board: &mut PcbBoard, sets: Vec<RingSet>) -> Result<Applied, BoardCommandError> {
    let mut previous = Vec::with_capacity(sets.len());
    let mut items = Vec::with_capacity(sets.len());
    for set in sets {
        let slot = slot(board, set.item).ok_or_else(|| not_found(set.item))?;
        let old = std::mem::replace(slot, set.rings);
        previous.push(RingSet {
            item: set.item,
            rings: old,
        });
        let id = set.item.board_item();
        if !items.contains(&id) {
            items.push(id);
        }
    }
    Ok(Applied {
        inverse: BoardCommand::RestoreRemovedRings { rings: previous },
        patch: BoardPatch {
            kind: BoardPatchKind::RingsSet,
            items,
        },
    })
}

/// Every via and pad of `board` as a ring item.
fn ring_items(board: &PcbBoard) -> Vec<RingItem> {
    let vias = board.vias.iter().map(|v| RingItem::Via(v.uuid));
    let pads = board.footprints.iter().flat_map(|f| {
        f.pads.iter().map(|p| RingItem::Pad {
            footprint: f.uuid,
            pad: p.uuid,
        })
    });
    let free = board.free.pads.iter().map(|p| RingItem::FreePad(p.uuid));
    vias.chain(pads).chain(free).collect()
}

/// A stack edit (#3499), before its rename: drop from every list the
/// tokens of the copper layers `removed` takes off, and every token of a
/// layer `on_board` (the board's copper before the edit) lacks, as the
/// rename would give such a stale token a layer it never named. The lists
/// it changed, as they were, so the stack's inverse puts them back in the
/// same undo step.
pub(in crate::pcb) fn drop_layers(
    board: &mut PcbBoard,
    removed: &[String],
    on_board: &[CopperLayer],
) -> Vec<RingSet> {
    let goes = |token: &String| {
        removed.contains(token)
            || parse_pcb_layer(token)
                .and_then(PcbLayer::copper)
                .is_none_or(|layer| !on_board.contains(&layer))
    };
    let mut held = Vec::new();
    for item in ring_items(board) {
        let Some(list) = slot(board, item) else {
            continue;
        };
        if !list.iter().any(goes) {
            continue;
        }
        let kept: Vec<String> = list.iter().filter(|token| !goes(*token)).cloned().collect();
        let old = std::mem::replace(list, kept);
        held.push(RingSet { item, rings: old });
    }
    held
}

/// What each item `held` names lists now.
pub(in crate::pcb) fn current_lists(board: &PcbBoard, held: &[RingSet]) -> Vec<RingSet> {
    held.iter()
        .map(|set| RingSet {
            item: set.item,
            rings: rings_of(board, set.item).cloned().unwrap_or_default(),
        })
        .collect()
}

/// Give each item `held` names its list; the values were on the board
/// before, so nothing is checked.
pub(in crate::pcb) fn put_lists(board: &mut PcbBoard, held: Vec<RingSet>) {
    for set in held {
        if let Some(list) = slot(board, set.item) {
            *list = set.rings;
        }
    }
}

fn not_found(item: RingItem) -> BoardCommandError {
    match item {
        RingItem::Pad { footprint, pad } => BoardCommandError::PadNotFound { footprint, pad },
        other => BoardCommandError::ItemNotFound(other.board_item()),
    }
}

fn span_of(board: &PcbBoard, item: RingItem) -> Option<RingSpan> {
    match item {
        RingItem::Via(id) => board
            .vias
            .iter()
            .find(|v| v.uuid == id)
            .map(|v| v.ring_span()),
        RingItem::Pad { .. } | RingItem::FreePad(_) => pad(board, item).map(Pad::ring_span),
    }
}

fn pad(board: &PcbBoard, item: RingItem) -> Option<&Pad> {
    match item {
        RingItem::Pad { footprint, pad } => board
            .footprints
            .iter()
            .find(|f| f.uuid == footprint)?
            .pads
            .iter()
            .find(|p| p.uuid == pad),
        RingItem::FreePad(id) => board.free.pads.iter().find(|p| p.uuid == id),
        RingItem::Via(_) => None,
    }
}

fn slot(board: &mut PcbBoard, item: RingItem) -> Option<&mut Vec<String>> {
    match item {
        RingItem::Via(id) => board
            .vias
            .iter_mut()
            .find(|v| v.uuid == id)
            .map(|v| &mut v.removed_rings),
        RingItem::Pad { footprint, pad } => board
            .footprints
            .iter_mut()
            .find(|f| f.uuid == footprint)?
            .pads
            .iter_mut()
            .find(|p| p.uuid == pad)
            .map(|p| &mut p.removed_rings),
        RingItem::FreePad(id) => board
            .free
            .pads
            .iter_mut()
            .find(|p| p.uuid == id)
            .map(|p| &mut p.removed_rings),
    }
}
