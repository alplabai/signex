//! The boxes of a list of copper pieces, for a pair search over exactly
//! that list (#4139). [`BoardIndex`](crate::BoardIndex) holds what can be
//! picked: it leaves out strings and drawings on copper, and holds a via or
//! pad with per-layer sizes by its base size only, so a search in it can
//! pass over copper the list has.

use rstar::RTree;
use rstar::primitives::{GeomWithData, Rectangle};

use crate::copper::CopperItem;
use crate::index::envelope_of;
use crate::rect::RectNm;

/// The boxes of a list of copper pieces, each by its place in the list.
pub struct PieceIndex {
    boxes: RTree<GeomWithData<Rectangle<[i128; 2]>, usize>>,
}

impl PieceIndex {
    pub fn new<'a>(pieces: impl IntoIterator<Item = &'a CopperItem>) -> Self {
        let boxes = (pieces.into_iter().enumerate())
            .map(|(at, piece)| {
                let bounds = Rectangle::from_aabb(envelope_of(&piece.shape.aabb()));
                GeomWithData::new(bounds, at)
            })
            .collect();
        Self {
            boxes: RTree::bulk_load(boxes),
        }
    }

    /// The pieces whose box meets `rect`, in no fixed order.
    pub fn meeting(&self, rect: &RectNm) -> impl Iterator<Item = usize> {
        self.boxes
            .locate_in_envelope_intersecting(&envelope_of(rect))
            .map(|found| found.data)
    }
}
