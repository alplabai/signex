//! Lock and unlock tracks and vias (#2407), and arcs, strings, dimensions,
//! drawings and copper areas (#2582). A footprint has its own lock
//! (`SetFootprintLocked`); a free pad has none. What a lock refuses: a
//! checked replace of the item ([`super::replace`], [`check_unlock_only`])
//! here, and move and delete in [`super::placement`] and
//! [`super::item_move`].

use std::collections::HashSet;

use signex_types::pcb::{BoardGraphic, BoardText, PcbBoard, Zone};
use signex_types::pcb_arc::TrackArc;

use super::command::{Applied, BoardCommand, BoardPatch, BoardPatchKind};
use super::error::BoardCommandError;
use super::items::{self, BoardItem, BoardItemId};

/// Whether items like `id` store a lock of their own.
pub fn takes_lock(id: BoardItemId) -> bool {
    !matches!(id, BoardItemId::Footprint(_) | BoardItemId::FreePad(_))
}

/// Set each named item locked or not. Refused whole for an id named twice,
/// gone, or of a kind with no lock of its own ([`takes_lock`]). The inverse
/// sets the states it replaced.
pub(super) fn set_locked(
    board: &mut PcbBoard,
    locks: Vec<(BoardItemId, bool)>,
) -> Result<Applied, BoardCommandError> {
    let mut seen = HashSet::with_capacity(locks.len());
    let mut slots = Vec::with_capacity(locks.len());
    for &(id, _) in &locks {
        if !takes_lock(id) {
            return Err(BoardCommandError::NotLockable(id));
        }
        if !seen.insert(id) {
            return Err(BoardCommandError::DuplicateItem(id));
        }
        slots.push(items::position(board, id).ok_or(BoardCommandError::ItemNotFound(id))?);
    }
    let mut previous = Vec::with_capacity(locks.len());
    for ((id, locked), index) in locks.iter().copied().zip(slots) {
        let slot = lock_slot(board, id, index).ok_or(BoardCommandError::NotLockable(id))?;
        previous.push((id, std::mem::replace(slot, locked)));
    }
    Ok(Applied {
        inverse: BoardCommand::SetItemsLocked { items: previous },
        patch: BoardPatch {
            kind: BoardPatchKind::ItemsLockSet,
            items: locks.into_iter().map(|(id, _)| id).collect(),
        },
    })
}

/// The lock of the item `id` at `index` of its list.
fn lock_slot(board: &mut PcbBoard, id: BoardItemId, index: usize) -> Option<&mut bool> {
    Some(match id {
        BoardItemId::Segment(_) => &mut board.segments[index].locked,
        BoardItemId::Via(_) => &mut board.vias[index].locked,
        BoardItemId::Zone(_) => &mut board.zones[index].locked,
        BoardItemId::Text(_) => &mut board.texts[index].locked,
        BoardItemId::Arc(_) => &mut board.free.arcs[index].locked,
        BoardItemId::Dimension(_) => &mut board.free.dimensions[index].locked,
        BoardItemId::Graphic(_) => &mut board.graphics[index].locked,
        BoardItemId::Footprint(_) | BoardItemId::FreePad(_) => return None,
    })
}

/// Whether `id` is a locked track, via, arc, string, dimension, drawing or
/// copper area.
pub fn is_locked(board: &PcbBoard, id: BoardItemId) -> bool {
    match id {
        BoardItemId::Segment(uuid) => board.segments.iter().any(|s| s.uuid == uuid && s.locked),
        BoardItemId::Via(uuid) => board.vias.iter().any(|v| v.uuid == uuid && v.locked),
        BoardItemId::Zone(uuid) => board.zones.iter().any(|z| z.uuid == uuid && z.locked),
        BoardItemId::Text(uuid) => board.texts.iter().any(|t| t.uuid == uuid && t.locked),
        BoardItemId::Arc(uuid) => (board.free.arcs.iter()).any(|a| a.uuid == uuid && a.locked),
        BoardItemId::Dimension(uuid) => {
            (board.free.dimensions.iter()).any(|d| d.uuid == uuid && d.locked)
        }
        BoardItemId::Graphic(uuid) => board.graphics.iter().any(|g| g.uuid == uuid && g.locked),
        BoardItemId::Footprint(_) | BoardItemId::FreePad(_) => false,
    }
}

/// How a lock refusal names each locked item among `items`.
pub fn locked_names(board: &PcbBoard, items: impl IntoIterator<Item = BoardItemId>) -> Vec<String> {
    items
        .into_iter()
        .filter(|id| is_locked(board, *id))
        .map(|id| match id {
            BoardItemId::Segment(uuid) => format!("track {uuid}"),
            BoardItemId::Via(uuid) => format!("via {uuid}"),
            BoardItemId::Zone(uuid) => format!("area {uuid}"),
            BoardItemId::Text(uuid) => format!("string {uuid}"),
            BoardItemId::Arc(uuid) => format!("arc {uuid}"),
            BoardItemId::Dimension(uuid) => format!("dimension {uuid}"),
            BoardItemId::Graphic(uuid) => format!("drawing {uuid}"),
            other => format!("{other:?}"),
        })
        .collect()
}

/// A locked arc, string, dimension, drawing or copper area takes only its
/// unlock (#2582), as a track or via does (`replace::check_segment`). A
/// pour's `unfilled` and its source file's stored fill (#4540) are its fill
/// state, not settings, so Repour and Unfill still reach a locked pour.
/// `index` is the item's place in its list.
pub(super) fn check_unlock_only(
    board: &PcbBoard,
    index: usize,
    new: &BoardItem,
) -> Result<(), BoardCommandError> {
    let refused = match new {
        BoardItem::Zone(new) => {
            let old = &board.zones[index];
            let kept = Zone {
                locked: true,
                unfilled: old.unfilled,
                source_fill: old.source_fill.clone(),
                ..new.clone()
            };
            old.locked && kept != *old
        }
        BoardItem::Text(new) => {
            let old = &board.texts[index];
            old.locked
                && (BoardText {
                    locked: true,
                    ..new.clone()
                }) != *old
        }
        BoardItem::Arc(new) => {
            let old = &board.free.arcs[index];
            old.locked
                && (TrackArc {
                    locked: true,
                    ..new.clone()
                }) != *old
        }
        BoardItem::Dimension(new) => {
            let old = &board.free.dimensions[index];
            // Not a struct update: the dimension's `kind` is private.
            let mut kept = new.clone();
            kept.locked = true;
            old.locked && kept != *old
        }
        BoardItem::Graphic(new) => {
            let old = &board.graphics[index];
            old.locked
                && (BoardGraphic {
                    locked: true,
                    ..new.clone()
                }) != *old
        }
        BoardItem::Footprint(_)
        | BoardItem::Segment(_)
        | BoardItem::Via(_)
        | BoardItem::FreePad(_) => false,
    };
    if refused {
        Err(BoardCommandError::ItemLocked(new.id()))
    } else {
        Ok(())
    }
}

#[cfg(test)]
#[path = "lock_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "item_lock_tests.rs"]
mod item_tests;
