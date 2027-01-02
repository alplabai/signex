//! Dimensions that follow an object by its move (#2906). A leader's tip
//! follows the object under it when it was placed (`measures`); a baseline
//! or datum dimension that names an object in `measures` moves whole with
//! it (the tools place them on free points, naming none). When an edit
//! moves the object, the dimension moves by as much as the object's anchor
//! moved, in the same undo step. The anchor is one point of the object (a
//! track's start, a part's or pad's position, a drawing's start), so a
//! turn of the object is not followed, only its move. A dimension moved by
//! the edit itself is left where the edit put it. See docs/PCB_TOOLS.md,
//! "Dimension kinds".

use pcb_geom::{BoardIndex, ItemRef};
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_dimension_kind::{DimensionKind, RADIAL_FIT_TOLERANCE_MM};
use uuid::Uuid;

/// The point of the object `uuid` names on `board` a dimension on it
/// follows: a track's or a free arc's start, a via's, a part's, a free
/// pad's or a string's position, a drawing's start (its centre when it has
/// none), an area's first corner; `None` for an id that is none of them.
pub fn object_anchor(board: &PcbBoard, uuid: Uuid) -> Option<Point> {
    let free = &board.free;
    let found = board
        .segments
        .iter()
        .find(|t| t.uuid == uuid)
        .map(|t| t.start)
        .or_else(|| {
            board
                .vias
                .iter()
                .find(|v| v.uuid == uuid)
                .map(|v| v.position)
        })
        .or_else(|| {
            let mut footprints = board.footprints.iter();
            footprints.find(|f| f.uuid == uuid).map(|f| f.position)
        })
        .or_else(|| {
            board
                .texts
                .iter()
                .find(|t| t.uuid == uuid)
                .map(|t| t.position)
        })
        .or_else(|| free.arcs.iter().find(|a| a.uuid == uuid).map(|a| a.start))
        .or_else(|| {
            free.pads
                .iter()
                .find(|p| p.uuid == uuid)
                .map(|p| p.position)
        });
    found
        .or_else(|| {
            let graphic = board.graphics.iter().find(|g| g.uuid == uuid)?;
            graphic.start.or(graphic.center)
        })
        .or_else(|| {
            let zone = board.zones.iter().find(|z| z.uuid == uuid)?;
            zone.outline.first().copied()
        })
}

/// The object a leader whose tip is at `at` points at: the first the
/// selection finds within `reach` mm that [`object_anchor`] can follow. A
/// pad, a part's designator or its comment names the part; a point inside
/// a part's own keepout, off its body, does not (#4357).
pub fn object_under(board: &PcbBoard, at: Point, reach: f64) -> Option<Uuid> {
    let index = BoardIndex::build_selectable(board);
    let hits = index.hit_point_bodies_mm(at, reach).ok()?;
    hits.into_iter()
        .filter_map(|hit| match hit {
            ItemRef::Pad { footprint, .. }
            | ItemRef::Footprint(footprint)
            | ItemRef::FootprintText { footprint, .. }
            | ItemRef::FreeText { footprint, .. }
            | ItemRef::FootprintGraphic { footprint, .. } => Some(footprint),
            ItemRef::Track(id)
            | ItemRef::Via(id)
            | ItemRef::Text(id)
            | ItemRef::Arc(id)
            | ItemRef::FreePad(id) => Some(id),
            ItemRef::Zone { zone, .. } => Some(zone),
            ItemRef::Graphic { graphic, .. } => Some(graphic),
            ItemRef::Dimension(_) | ItemRef::Room(_) => None,
        })
        .find(|id| object_anchor(board, *id).is_some())
}

/// Whether `dimension` follows its object by the object's move; a kind
/// this build does not know follows nothing.
fn follows_by_move(dimension: &BoardDimension) -> bool {
    matches!(
        dimension.effective_kind(),
        Some(DimensionKind::Leader | DimensionKind::Baseline | DimensionKind::Datum)
    )
}

/// Where a dimension's `start` and its object's anchor were before an edit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FollowMark {
    pub dimension: Uuid,
    pub start: Point,
    pub anchor: Point,
}

/// The marks of every unlocked leader, baseline and datum dimension of
/// `board` on an object: taken before an edit, so the edit's move of the
/// object can be followed after it ([`follow_object`]).
pub fn follow_marks(board: &PcbBoard) -> Vec<FollowMark> {
    board
        .free
        .dimensions
        .iter()
        .filter(|d| follows_by_move(d) && !d.locked)
        .filter_map(|d| {
            Some(FollowMark {
                dimension: d.uuid,
                start: d.start,
                anchor: object_anchor(board, d.measures?)?,
            })
        })
        .collect()
}

/// `dimension` (as `board` holds it after an edit) moved by as much as its
/// object's anchor moved since `mark`: a leader's tip alone, a baseline or
/// datum dimension whole. `None` when it is locked, the edit moved the
/// dimension itself, or its object is gone or did not move.
pub fn follow_object(
    dimension: &BoardDimension,
    mark: &FollowMark,
    board: &PcbBoard,
) -> Option<BoardDimension> {
    if dimension.locked || !follows_by_move(dimension) || dimension.start != mark.start {
        return None;
    }
    let anchor = object_anchor(board, dimension.measures?)?;
    let (dx, dy) = (anchor.x - mark.anchor.x, anchor.y - mark.anchor.y);
    if dx.hypot(dy) <= RADIAL_FIT_TOLERANCE_MM {
        return None;
    }
    let by = |p: Point| Point::new(p.x + dx, p.y + dy);
    let mut followed = dimension.clone();
    if dimension.effective_kind() == Some(DimensionKind::Leader) {
        followed.start = by(followed.start);
    } else {
        followed.map_points(by);
    }
    Some(followed)
}
