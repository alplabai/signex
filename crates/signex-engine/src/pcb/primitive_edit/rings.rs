//! The removed rings of vias and through-hole pads (#3499): the copper
//! layers on which Remove Unused Pad Shapes took the ring off. Set through
//! [`BoardCommand::SetRemovedRings`], whose inverse holds the lists it
//! replaced. The command does not read locks: it only stores which rings
//! are drawn, and Restore and the live restore put rings back on locked
//! vias too; the Remove tool leaves locked items out itself.

use std::collections::HashSet;

use signex_types::pcb::{Pad, PcbBoard};
use signex_types::pcb_pad_rings::{RemovedRingsFault, RingSpan, removed_rings_fault, ring_layers};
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
/// or named twice, or a list that names a token that is not copper, a layer
/// twice, a layer the item does not span, or a layer the board does not
/// have that the item's list does not hold already (a layer a stack edit
/// took off may stay listed, so a later edit of the list is not refused).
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
        if let Some(fault) = removed_rings_fault(&set.rings, span) {
            return Err(BoardCommandError::RemovedRings(fault));
        }
        let held = rings_of(board, set.item).map_or_else(Vec::new, |r| ring_layers(r));
        let missing = (set.rings.iter().zip(ring_layers(&set.rings)))
            .find(|(_, layer)| !copper.contains(layer) && !held.contains(layer));
        if let Some((token, _)) = missing {
            return Err(BoardCommandError::RemovedRings(
                RemovedRingsFault::OutsideSpan(token.clone()),
            ));
        }
    }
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
        inverse: BoardCommand::SetRemovedRings { rings: previous },
        patch: BoardPatch {
            kind: BoardPatchKind::RingsSet,
            items,
        },
    })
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
