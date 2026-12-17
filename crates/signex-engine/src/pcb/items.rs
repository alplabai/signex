//! Add board items, delete them and put them back where they were.

use std::collections::HashSet;

use signex_types::pcb::{
    BoardGraphic, BoardText, Footprint, Pad, PcbBoard, Point, Segment, Via, Zone,
};
use signex_types::pcb_arc::TrackArc;
use signex_types::pcb_dimension::BoardDimension;
use uuid::Uuid;

use super::command::{Applied, BoardCommand, BoardPatch, BoardPatchKind};
use super::error::BoardCommandError;

/// A board item that carries a UUID. A board drawing carries one since
/// #2424.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum BoardItemId {
    Footprint(Uuid),
    Segment(Uuid),
    Via(Uuid),
    Zone(Uuid),
    Text(Uuid),
    /// A free arc (#2373).
    Arc(Uuid),
    /// A pad with no footprint (#2373).
    FreePad(Uuid),
    Dimension(Uuid),
    Graphic(Uuid),
}

/// A removed item, owned so it can be put back.
#[derive(Debug, Clone, PartialEq)]
pub enum BoardItem {
    Footprint(Footprint),
    Segment(Segment),
    Via(Via),
    Zone(Zone),
    Text(BoardText),
    Arc(TrackArc),
    FreePad(Pad),
    Dimension(BoardDimension),
    Graphic(BoardGraphic),
}

impl BoardItem {
    pub fn id(&self) -> BoardItemId {
        match self {
            Self::Footprint(fp) => BoardItemId::Footprint(fp.uuid),
            Self::Segment(s) => BoardItemId::Segment(s.uuid),
            Self::Via(v) => BoardItemId::Via(v.uuid),
            Self::Zone(z) => BoardItemId::Zone(z.uuid),
            Self::Text(t) => BoardItemId::Text(t.uuid),
            Self::Arc(a) => BoardItemId::Arc(a.uuid),
            Self::FreePad(p) => BoardItemId::FreePad(p.uuid),
            Self::Dimension(d) => BoardItemId::Dimension(d.uuid),
            Self::Graphic(g) => BoardItemId::Graphic(g.uuid),
        }
    }
}

/// An item and the index it held in its board list before removal.
#[derive(Debug, Clone, PartialEq)]
pub struct RemovedItem {
    pub index: usize,
    pub item: BoardItem,
}

/// Which board list an item lives in. Ordered so sorting by
/// `(ListKind, index)` groups each list's items together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ListKind {
    Footprints,
    Segments,
    Vias,
    Zones,
    Texts,
    Arcs,
    FreePads,
    Dimensions,
    Graphics,
}

impl BoardItemId {
    /// The item's uuid, whatever its kind.
    pub fn uuid(self) -> Uuid {
        self.split().1
    }

    /// The item of `board` that `uuid` names, whatever its kind: what a
    /// command naming board items by uuid acts on (#2326).
    #[must_use]
    pub fn on_board(board: &PcbBoard, uuid: Uuid) -> Option<Self> {
        let kinds: [fn(Uuid) -> Self; 9] = [
            Self::Footprint,
            Self::Segment,
            Self::Via,
            Self::Zone,
            Self::Text,
            Self::Arc,
            Self::FreePad,
            Self::Dimension,
            Self::Graphic,
        ];
        kinds
            .into_iter()
            .map(|kind| kind(uuid))
            .find(|id| position(board, *id).is_some())
    }

    fn split(self) -> (ListKind, Uuid) {
        match self {
            Self::Footprint(u) => (ListKind::Footprints, u),
            Self::Segment(u) => (ListKind::Segments, u),
            Self::Via(u) => (ListKind::Vias, u),
            Self::Zone(u) => (ListKind::Zones, u),
            Self::Text(u) => (ListKind::Texts, u),
            Self::Arc(u) => (ListKind::Arcs, u),
            Self::FreePad(u) => (ListKind::FreePads, u),
            Self::Dimension(u) => (ListKind::Dimensions, u),
            Self::Graphic(u) => (ListKind::Graphics, u),
        }
    }
}

pub(super) fn position(board: &PcbBoard, id: BoardItemId) -> Option<usize> {
    let (list, uuid) = id.split();
    match list {
        ListKind::Footprints => board.footprints.iter().position(|x| x.uuid == uuid),
        ListKind::Segments => board.segments.iter().position(|x| x.uuid == uuid),
        ListKind::Vias => board.vias.iter().position(|x| x.uuid == uuid),
        ListKind::Zones => board.zones.iter().position(|x| x.uuid == uuid),
        ListKind::Texts => board.texts.iter().position(|x| x.uuid == uuid),
        ListKind::Arcs => board.free.arcs.iter().position(|x| x.uuid == uuid),
        ListKind::FreePads => board.free.pads.iter().position(|x| x.uuid == uuid),
        ListKind::Dimensions => board.free.dimensions.iter().position(|x| x.uuid == uuid),
        ListKind::Graphics => board.graphics.iter().position(|x| x.uuid == uuid),
    }
}

/// A copy of the item `id` names on `board`; `None` when it is not there.
pub(super) fn cloned(board: &PcbBoard, id: BoardItemId) -> Option<BoardItem> {
    let index = position(board, id)?;
    Some(match id {
        BoardItemId::Footprint(_) => BoardItem::Footprint(board.footprints[index].clone()),
        BoardItemId::Segment(_) => BoardItem::Segment(board.segments[index].clone()),
        BoardItemId::Via(_) => BoardItem::Via(board.vias[index].clone()),
        BoardItemId::Zone(_) => BoardItem::Zone(board.zones[index].clone()),
        BoardItemId::Text(_) => BoardItem::Text(board.texts[index].clone()),
        BoardItemId::Arc(_) => BoardItem::Arc(board.free.arcs[index].clone()),
        BoardItemId::FreePad(_) => BoardItem::FreePad(board.free.pads[index].clone()),
        BoardItemId::Dimension(_) => BoardItem::Dimension(board.free.dimensions[index].clone()),
        BoardItemId::Graphic(_) => BoardItem::Graphic(board.graphics[index].clone()),
    })
}

/// Append `item` to the end of its list, unchecked: for a board built only
/// to be drawn, never for the document (that is [`add`]).
pub(super) fn append_unchecked(board: &mut PcbBoard, item: BoardItem) {
    let end = list_len(board, item.id().split().0);
    put(board, end, item);
}

fn list_len(board: &PcbBoard, list: ListKind) -> usize {
    match list {
        ListKind::Footprints => board.footprints.len(),
        ListKind::Segments => board.segments.len(),
        ListKind::Vias => board.vias.len(),
        ListKind::Zones => board.zones.len(),
        ListKind::Texts => board.texts.len(),
        ListKind::Arcs => board.free.arcs.len(),
        ListKind::FreePads => board.free.pads.len(),
        ListKind::Dimensions => board.free.dimensions.len(),
        ListKind::Graphics => board.graphics.len(),
    }
}

fn take(board: &mut PcbBoard, list: ListKind, index: usize) -> BoardItem {
    match list {
        ListKind::Footprints => BoardItem::Footprint(board.footprints.remove(index)),
        ListKind::Segments => BoardItem::Segment(board.segments.remove(index)),
        ListKind::Vias => BoardItem::Via(board.vias.remove(index)),
        ListKind::Zones => BoardItem::Zone(board.zones.remove(index)),
        ListKind::Texts => BoardItem::Text(board.texts.remove(index)),
        ListKind::Arcs => BoardItem::Arc(board.free.arcs.remove(index)),
        ListKind::FreePads => BoardItem::FreePad(board.free.pads.remove(index)),
        ListKind::Dimensions => BoardItem::Dimension(board.free.dimensions.remove(index)),
        ListKind::Graphics => BoardItem::Graphic(board.graphics.remove(index)),
    }
}

fn put(board: &mut PcbBoard, index: usize, item: BoardItem) {
    match item {
        BoardItem::Footprint(x) => board.footprints.insert(index, x),
        BoardItem::Segment(x) => board.segments.insert(index, x),
        BoardItem::Via(x) => board.vias.insert(index, x),
        BoardItem::Zone(x) => board.zones.insert(index, x),
        BoardItem::Text(x) => board.texts.insert(index, x),
        BoardItem::Arc(x) => board.free.arcs.insert(index, x),
        BoardItem::FreePad(x) => board.free.pads.insert(index, x),
        BoardItem::Dimension(x) => board.free.dimensions.insert(index, x),
        BoardItem::Graphic(x) => board.graphics.insert(index, x),
    }
}

/// Put `item` at `index` of its list, returning what was there. The caller
/// found `index` with [`position`].
pub(super) fn swap_at(board: &mut PcbBoard, index: usize, item: BoardItem) -> BoardItem {
    match item {
        BoardItem::Footprint(x) => {
            BoardItem::Footprint(std::mem::replace(&mut board.footprints[index], x))
        }
        BoardItem::Segment(x) => {
            BoardItem::Segment(std::mem::replace(&mut board.segments[index], x))
        }
        BoardItem::Via(x) => BoardItem::Via(std::mem::replace(&mut board.vias[index], x)),
        BoardItem::Zone(x) => BoardItem::Zone(std::mem::replace(&mut board.zones[index], x)),
        BoardItem::Text(x) => BoardItem::Text(std::mem::replace(&mut board.texts[index], x)),
        BoardItem::Arc(x) => BoardItem::Arc(std::mem::replace(&mut board.free.arcs[index], x)),
        BoardItem::FreePad(x) => {
            BoardItem::FreePad(std::mem::replace(&mut board.free.pads[index], x))
        }
        BoardItem::Dimension(x) => {
            BoardItem::Dimension(std::mem::replace(&mut board.free.dimensions[index], x))
        }
        BoardItem::Graphic(x) => {
            BoardItem::Graphic(std::mem::replace(&mut board.graphics[index], x))
        }
    }
}

pub(super) fn delete(
    board: &mut PcbBoard,
    ids: &[BoardItemId],
) -> Result<Applied, BoardCommandError> {
    let mut seen = HashSet::with_capacity(ids.len());
    let mut slots = Vec::with_capacity(ids.len());
    for &id in ids {
        if !seen.insert(id) {
            return Err(BoardCommandError::DuplicateItem(id));
        }
        let index = position(board, id).ok_or(BoardCommandError::ItemNotFound(id))?;
        slots.push((id.split().0, index));
    }
    // Remove back to front so the indices still to remove stay valid.
    slots.sort_unstable();
    let mut removed: Vec<RemovedItem> = slots
        .into_iter()
        .rev()
        .map(|(list, index)| RemovedItem {
            index,
            item: take(board, list, index),
        })
        .collect();
    removed.reverse();
    Ok(Applied {
        inverse: BoardCommand::RestoreItems { items: removed },
        patch: BoardPatch {
            kind: BoardPatchKind::ItemsDeleted,
            items: ids.to_vec(),
        },
    })
}

/// Append `items` to the end of their lists, in the order given. Refused
/// whole when an item is named twice or is already on the board.
pub(super) fn add(
    board: &mut PcbBoard,
    items: Vec<BoardItem>,
) -> Result<Applied, BoardCommandError> {
    let ids: Vec<BoardItemId> = items.iter().map(BoardItem::id).collect();
    let mut seen = HashSet::with_capacity(ids.len());
    for &id in &ids {
        if !seen.insert(id) {
            return Err(BoardCommandError::DuplicateItem(id));
        }
        if position(board, id).is_some() {
            return Err(BoardCommandError::ItemAlreadyPresent(id));
        }
    }
    items.iter().try_for_each(check_finite)?;
    // A new pad loses inner rings only (#3499).
    let added_pads = items.iter().flat_map(|item| match item {
        BoardItem::Footprint(fp) => fp.pads.as_slice(),
        BoardItem::FreePad(pad) => std::slice::from_ref(pad),
        _ => &[],
    });
    for pad in added_pads {
        if let Some(fault) = signex_types::pcb_pad_rings::outer_pad_fault(&pad.removed_rings, &[]) {
            return Err(BoardCommandError::RemovedRings(fault));
        }
    }
    check_item_uuids(board, &ids)?;
    let new_pads = items.iter().flat_map(|item| match item {
        BoardItem::Footprint(fp) => fp.pads.as_slice(),
        _ => &[],
    });
    let new_ids: Vec<Uuid> = ids.iter().map(|id| id.split().1).collect();
    check_pad_uuids(board, new_pads, None, &new_ids)?;
    for item in items {
        let end = list_len(board, item.id().split().0);
        put(board, end, item);
    }
    Ok(Applied {
        inverse: BoardCommand::DeleteItems { items: ids.clone() },
        patch: BoardPatch {
            kind: BoardPatchKind::ItemsAdded,
            items: ids,
        },
    })
}

/// Footprints, pads, tracks, vias, zones and texts share one id space (the
/// load repair treats it so; selection, the pick index and net edits key on
/// it): refuse `pads` if one repeats, is used by any board item or pad, or is
/// one of `new_items`. Only the pads of `except`, the footprint a replace
/// removes, may be reused.
pub(super) fn check_pad_uuids<'a>(
    board: &PcbBoard,
    pads: impl Iterator<Item = &'a Pad>,
    except: Option<Uuid>,
    new_items: &[Uuid],
) -> Result<(), BoardCommandError> {
    let mut taken: HashSet<Uuid> = board
        .footprints
        .iter()
        .filter(|fp| Some(fp.uuid) != except)
        .flat_map(|fp| fp.pads.iter().map(|p| p.uuid))
        .chain(board.footprints.iter().map(|fp| fp.uuid))
        .chain(board.segments.iter().map(|s| s.uuid))
        .chain(board.vias.iter().map(|v| v.uuid))
        .chain(board.zones.iter().map(|z| z.uuid))
        .chain(board.texts.iter().map(|t| t.uuid))
        .chain(board.free.uuids())
        .chain(board.graphics.iter().map(|g| g.uuid))
        .chain(std::iter::once(board.uuid))
        .chain(new_items.iter().copied())
        .collect();
    for pad in pads {
        if !taken.insert(pad.uuid) {
            return Err(BoardCommandError::PadAlreadyPresent(pad.uuid));
        }
    }
    Ok(())
}

/// The same id space for the new items themselves: refuse one whose uuid the
/// board itself, any board pad, or a board item or new item of another kind
/// already uses. (Same-kind repeats are `ItemAlreadyPresent` and
/// `DuplicateItem`, checked first.)
fn check_item_uuids(board: &PcbBoard, ids: &[BoardItemId]) -> Result<(), BoardCommandError> {
    let mut taken: HashSet<Uuid> = board
        .footprints
        .iter()
        .flat_map(|fp| std::iter::once(fp.uuid).chain(fp.pads.iter().map(|p| p.uuid)))
        .chain(board.segments.iter().map(|s| s.uuid))
        .chain(board.vias.iter().map(|v| v.uuid))
        .chain(board.zones.iter().map(|z| z.uuid))
        .chain(board.texts.iter().map(|t| t.uuid))
        .chain(board.free.uuids())
        .chain(board.graphics.iter().map(|g| g.uuid))
        .chain(std::iter::once(board.uuid))
        .collect();
    for &id in ids {
        if !taken.insert(id.split().1) {
            return Err(BoardCommandError::UuidAlreadyUsed(id));
        }
    }
    Ok(())
}

/// A new item's position and angle must be numbers, as for a move or turn.
pub(super) fn check_finite(item: &BoardItem) -> Result<(), BoardCommandError> {
    let finite = |p: Point| p.x.is_finite() && p.y.is_finite();
    let (position_ok, rotation_ok) = match item {
        BoardItem::Footprint(fp) => {
            check_pads_finite(&fp.pads)?;
            (finite(fp.position), fp.rotation.is_finite())
        }
        BoardItem::Segment(s) => (finite(s.start) && finite(s.end), true),
        BoardItem::Via(v) => {
            check_ring_list(&v.removed_rings)?;
            (finite(v.position), true)
        }
        BoardItem::Zone(z) => (z.outline.iter().all(|p| finite(*p)), true),
        BoardItem::Text(t) => (finite(t.position), t.rotation.is_finite()),
        BoardItem::Arc(a) => (finite(a.start) && finite(a.mid) && finite(a.end), true),
        BoardItem::FreePad(p) => {
            check_pads_finite(std::slice::from_ref(p))?;
            (true, true)
        }
        BoardItem::Dimension(d) => {
            if let Some(kind) = &d.unknown_kind {
                return Err(BoardCommandError::UnknownDimensionKind {
                    dimension: d.uuid,
                    kind: kind.clone(),
                });
            }
            (
                finite(d.start) && finite(d.end) && d.offset.is_finite(),
                true,
            )
        }
        BoardItem::Graphic(g) => {
            let points = [g.start, g.end, g.center].into_iter().flatten();
            let placed = points.chain(g.points.iter().copied()).all(finite);
            let sizes = [g.width, g.radius, g.font_size];
            (placed && sizes.iter().all(|v| v.is_finite()), true)
        }
    };
    if !position_ok {
        return Err(BoardCommandError::NonFinite { field: "position" });
    }
    if !rotation_ok {
        return Err(BoardCommandError::NonFinite { field: "rotation" });
    }
    let masks_ok = match item {
        BoardItem::Segment(s) => s.attributes.is_finite(),
        BoardItem::Via(v) => v.attributes.is_finite(),
        _ => true,
    };
    if !masks_ok {
        return Err(BoardCommandError::NonFinite {
            field: "mask expansion",
        });
    }
    Ok(())
}

/// A removed-ring list (#3499) must be one the board file can store, or
/// every later save would be refused: copper layer tokens, each once.
fn check_ring_list(rings: &[String]) -> Result<(), BoardCommandError> {
    match signex_types::pcb_pad_rings::removed_rings_fault(rings) {
        Some(fault) => Err(BoardCommandError::RemovedRings(fault)),
        None => Ok(()),
    }
}

/// A footprint's pads must sit at a number and turn by one, and hold a
/// removed-ring list the file can store.
pub(super) fn check_pads_finite(pads: &[Pad]) -> Result<(), BoardCommandError> {
    for pad in pads {
        check_ring_list(&pad.removed_rings)?;
        if !pad.position.x.is_finite() || !pad.position.y.is_finite() {
            return Err(BoardCommandError::NonFinite {
                field: "pad position",
            });
        }
        if !pad.rotation.is_finite() {
            return Err(BoardCommandError::NonFinite {
                field: "pad rotation",
            });
        }
    }
    Ok(())
}

pub(super) fn restore(
    board: &mut PcbBoard,
    mut removed: Vec<RemovedItem>,
) -> Result<Applied, BoardCommandError> {
    let ids: Vec<BoardItemId> = removed.iter().map(|r| r.item.id()).collect();
    removed.sort_by_key(|r| (r.item.id().split().0, r.index));
    check_restorable(board, &removed, &ids)?;
    // A restored footprint's pads take ids as an added one's do (#3779).
    let pads = removed.iter().flat_map(|r| match &r.item {
        BoardItem::Footprint(fp) => fp.pads.as_slice(),
        _ => &[],
    });
    let restored: Vec<Uuid> = ids.iter().map(|id| id.split().1).collect();
    check_pad_uuids(board, pads, None, &restored)?;
    // Front to back: each item lands at its index once the earlier ones of
    // its list are back, which is the list it was removed from.
    for r in removed {
        put(board, r.index, r.item);
    }
    Ok(Applied {
        inverse: BoardCommand::DeleteItems { items: ids.clone() },
        patch: BoardPatch {
            kind: BoardPatchKind::ItemsRestored,
            items: ids,
        },
    })
}

/// `sorted` is ordered by `(list, index)`.
fn check_restorable(
    board: &PcbBoard,
    sorted: &[RemovedItem],
    ids: &[BoardItemId],
) -> Result<(), BoardCommandError> {
    let mut seen = HashSet::with_capacity(ids.len());
    for &id in ids {
        if !seen.insert(id) {
            return Err(BoardCommandError::DuplicateItem(id));
        }
        if position(board, id).is_some() {
            return Err(BoardCommandError::ItemAlreadyPresent(id));
        }
    }
    let mut previous: Option<(ListKind, usize)> = None;
    let mut inserted = 0;
    for r in sorted {
        let id = r.item.id();
        let list = id.split().0;
        match previous {
            Some((l, i)) if l == list && i == r.index => {
                return Err(BoardCommandError::DuplicateRestoreIndex { index: r.index });
            }
            Some((l, _)) if l == list => inserted += 1,
            _ => inserted = 0,
        }
        let len = list_len(board, list) + inserted;
        if r.index > len {
            return Err(BoardCommandError::RestoreIndexOutOfRange {
                id,
                index: r.index,
                len,
            });
        }
        previous = Some((list, r.index));
    }
    Ok(())
}
