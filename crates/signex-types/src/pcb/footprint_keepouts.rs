//! A placed part's own keepouts on the board (#4355).
//!
//! A footprint keeps its keepouts' outlines in its own frame, like its
//! cutouts ([`Footprint::keepouts`]), and their layers as the board reads
//! them, like its pad layers: a flip swaps the layers, the placement mirrors
//! the outline. The board form is placed with the same transform as the
//! cutouts ([`Footprint::local_to_board`]).

use super::{Footprint, PcbBoard, Point};
use crate::pcb_sketch::PcbKeepout;

impl Footprint {
    /// The part's keepouts as the board has them: each outline placed by
    /// [`Self::local_to_board`], its winding kept on the bottom side (the
    /// mirror would reverse it). Uuid, layers and kinds are as stored.
    pub fn placed_keepouts(&self) -> impl Iterator<Item = PcbKeepout> + '_ {
        let bottom = self.is_bottom_side();
        self.keepouts.iter().map(move |keepout| {
            let mut boundary: Vec<Point> = keepout
                .boundary
                .iter()
                .map(|&p| self.local_to_board(p))
                .collect();
            if bottom {
                boundary.reverse();
            }
            PcbKeepout {
                boundary,
                ..keepout.clone()
            }
        })
    }
}

impl PcbBoard {
    /// Whether any placed footprint owns a keepout: content only
    /// the keepout token (`snxpcb/1.28`) holds.
    pub fn has_footprint_keepouts(&self) -> bool {
        self.footprints.iter().any(|fp| !fp.keepouts.is_empty())
    }

    /// The footprint that owns keepout `id`, when a footprint does.
    pub fn keepout_owner(&self, id: uuid::Uuid) -> Option<&Footprint> {
        (self.footprints.iter()).find(|fp| fp.keepouts.iter().any(|k| k.uuid == id))
    }
}
