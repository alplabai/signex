//! Board items other than footprints and vias moved by an offset, as a drag
//! moves them (#2870): tracks, free arcs and pads, drawn areas (fills,
//! solid regions, pours, keepouts, cutouts), board strings, dimensions and
//! drawings. Pure: one `ReplaceItems`, so a move is one undo step, refused
//! whole when any item is locked. Footprints and vias keep their own
//! builders in `placement`, which also carry the tracks on them.

use std::collections::BTreeSet;

use signex_types::pcb::{PcbBoard, Point};

use super::command::BoardCommand;
use super::error::BoardCommandError;
use super::items::{BoardItem, BoardItemId, cloned};
use super::placement::PlacementRefusal;

/// The item `id` of `board` moved by `by`; `None` for an id the board does
/// not hold, or a footprint or via (moved by `placement`).
pub fn moved_item(board: &PcbBoard, id: BoardItemId, by: Point) -> Option<BoardItem> {
    if matches!(id, BoardItemId::Footprint(_) | BoardItemId::Via(_)) {
        return None;
    }
    let mut item = cloned(board, id)?;
    shift_item(&mut item, by);
    Some(item)
}

/// Every point of `item` moved by `by`: its geometry only. A footprint's
/// pads and drawings are held relative to it and go with its position; the
/// tracks on a footprint or via are not followed (that is `placement`).
pub(super) fn shift_item(item: &mut BoardItem, by: Point) {
    let s = |p: &mut Point| *p = Point::new(p.x + by.x, p.y + by.y);
    match item {
        BoardItem::Footprint(fp) => s(&mut fp.position),
        BoardItem::Segment(t) => [&mut t.start, &mut t.end].into_iter().for_each(s),
        BoardItem::Via(v) => s(&mut v.position),
        BoardItem::Zone(z) => {
            z.outline.iter_mut().for_each(s);
            z.holes.iter_mut().flatten().for_each(s);
        }
        BoardItem::Text(t) => s(&mut t.position),
        BoardItem::Arc(a) => [&mut a.start, &mut a.mid, &mut a.end]
            .into_iter()
            .for_each(s),
        BoardItem::FreePad(p) => s(&mut p.position),
        BoardItem::Dimension(d) => d.map_points(|p| Point::new(p.x + by.x, p.y + by.y)),
        BoardItem::Graphic(g) => (g.start.iter_mut())
            .chain(g.end.iter_mut())
            .chain(g.center.iter_mut())
            .chain(g.points.iter_mut())
            .for_each(s),
    }
}

/// Move every item in `ids` by `delta` as one undo step. Refused whole when
/// one is locked or not on the board; nothing for a zero offset.
pub fn move_items(
    board: &PcbBoard,
    ids: &BTreeSet<BoardItemId>,
    delta: Point,
) -> Result<Vec<BoardCommand>, PlacementRefusal> {
    if ids.is_empty() {
        return Err(PlacementRefusal::NothingSelected);
    }
    let locked = super::lock::locked_names(board, ids.iter().copied());
    if !locked.is_empty() {
        return Err(PlacementRefusal::Locked(locked));
    }
    let items = ids
        .iter()
        .map(|&id| moved_item(board, id, delta).ok_or(BoardCommandError::ItemNotFound(id)))
        .collect::<Result<Vec<_>, _>>()?;
    if delta.x == 0.0 && delta.y == 0.0 {
        return Ok(Vec::new());
    }
    Ok(vec![BoardCommand::ReplaceItems { items }])
}

#[cfg(test)]
#[path = "item_move_tests.rs"]
mod tests;
