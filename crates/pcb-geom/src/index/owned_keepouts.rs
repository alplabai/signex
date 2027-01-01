//! The parts' own keepouts in the pick index (#4357): a side list of
//! polygon entries of their part, outside the tree. A click inside one
//! picks the part, ranked last; a box select, an item's box and the body
//! lookups (a dimension's attach, Measure, a via's drag) do not read it.

use signex_types::pcb::{PcbBoard, Point};

use super::{BoardIndex, IndexedItem, ItemRef, sorted};
use crate::shape::Shape;
use crate::units::{GeomError, PointNm, mm_to_nm};

/// Each placed part's own keepouts as entries of their part: the placed
/// outline as a polygon, so a point inside it is on the part. One whose
/// outline cannot convert is left out: the design rule check says so for
/// the keepout.
pub(super) fn entries(board: &PcbBoard) -> Vec<IndexedItem> {
    let mut out = Vec::new();
    for footprint in &board.footprints {
        for keepout in footprint.placed_keepouts() {
            let ring: Option<Vec<PointNm>> = (keepout.boundary.iter())
                .map(|p| PointNm::from_mm(*p, "keepout.boundary").ok())
                .collect();
            let Some(ring) = ring.filter(|r| r.len() >= 3) else {
                continue;
            };
            let shape = Shape::Polygon {
                ring: ring.into(),
                radius: 0,
            };
            if let Ok(entry) = IndexedItem::new(ItemRef::Footprint(footprint.uuid), shape) {
                out.push(entry);
            }
        }
    }
    out
}

impl BoardIndex {
    /// Add to `hits` each part whose own keepout holds `p`, unless its body
    /// is already there.
    pub(super) fn push_owned_keepouts<'a>(
        &'a self,
        hits: &mut Vec<&'a IndexedItem>,
        p: PointNm,
        tolerance: i64,
    ) {
        for keepout in &self.owned_keepouts {
            if !hits.iter().any(|h| h.item == keepout.item) && keepout.shape.contains(p, tolerance)
            {
                hits.push(keepout);
            }
        }
    }

    /// [`hit_point`](Self::hit_point) without the parts' own keepouts: a
    /// part is hit by its body only, as a dimension attaching to what lies
    /// under a point reads it.
    pub fn hit_point_bodies(&self, p: PointNm, tolerance: i64) -> Vec<ItemRef> {
        sorted(
            self.items_at_bodies(p, tolerance)
                .into_iter()
                .map(|e| e.item),
        )
    }

    /// [`hit_point_bodies`](Self::hit_point_bodies) for a model point and
    /// tolerance in mm.
    pub fn hit_point_bodies_mm(
        &self,
        p: Point,
        tolerance_mm: f64,
    ) -> Result<Vec<ItemRef>, GeomError> {
        let p = PointNm::from_mm(p, "hit point")?;
        Ok(self.hit_point_bodies(p, mm_to_nm(tolerance_mm, "hit tolerance")?))
    }

    /// [`items_at`](Self::items_at) without the parts' own keepouts.
    pub fn items_at_bodies(&self, p: PointNm, tolerance: i64) -> Vec<&IndexedItem> {
        self.items_with(p, tolerance, false)
    }

    /// This index without the parts' own keepouts: what the View Options'
    /// hidden Keepouts leave pickable, as they are not drawn.
    pub fn without_owned_keepouts(mut self) -> Self {
        self.owned_keepouts.clear();
        self
    }

    /// Whether `entry` is one of a part's own keepouts, not its body: the
    /// pick order ranks it last.
    pub fn is_owned_keepout(&self, entry: &IndexedItem) -> bool {
        (self.owned_keepouts.iter()).any(|keepout| std::ptr::eq(keepout, entry))
    }
}
