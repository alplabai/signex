//! A placed part's own cutouts and pockets on the board (#3201).
//!
//! A footprint keeps its cutouts in its own frame, like its pads
//! ([`Footprint::cutouts`]); the board form is placed with the pad world
//! transform: mirror x on the bottom side, turn counter-clockwise by the
//! footprint's rotation, then move to its position (ADR-0005 §7). Every
//! board reader of cutouts (the fabrication files, the 3D view and STEP,
//! zone fill, DRC) asks [`PcbBoard::cutouts`], so a footprint pocket is cut
//! wherever a board sketch pocket is.

use std::borrow::Cow;

use super::{Footprint, PcbBoard, Point};
use crate::format::parse_pcb_layer;
use crate::pcb_layer::BoardSide;
use crate::pcb_sketch::PcbCutout;

impl Footprint {
    /// Whether the footprint sits on the bottom face: its layer token names
    /// a bottom-side layer. A token this build does not read is the top.
    pub fn is_bottom_side(&self) -> bool {
        parse_pcb_layer(&self.layer).and_then(|layer| layer.side()) == Some(BoardSide::Bottom)
    }

    /// A footprint-local point on the board.
    pub fn local_to_board(&self, local: Point) -> Point {
        let x = if self.is_bottom_side() {
            -local.x
        } else {
            local.x
        };
        let (sin, cos) = sin_cos_deg(self.rotation);
        Point {
            x: x * cos - local.y * sin + self.position.x,
            y: x * sin + local.y * cos + self.position.y,
        }
    }

    /// The part's cutouts and pockets as the board has them: each boundary
    /// placed by [`Self::local_to_board`], its winding kept on the bottom
    /// side (the mirror would reverse it). Uuid, edge radius, depth and side
    /// are as stored; the side is already the board face.
    pub fn placed_cutouts(&self) -> impl Iterator<Item = PcbCutout> + '_ {
        let bottom = self.is_bottom_side();
        self.cutouts.iter().map(move |cutout| {
            let mut boundary: Vec<Point> = cutout
                .boundary
                .iter()
                .map(|&p| self.local_to_board(p))
                .collect();
            if bottom {
                boundary.reverse();
            }
            PcbCutout {
                boundary,
                ..cutout.clone()
            }
        })
    }
}

impl PcbBoard {
    /// Every cutout and pocket of the board, in board coordinates: the board
    /// sketch's baked ones first, as stored, then each footprint's
    /// ([`Footprint::placed_cutouts`]), footprints in board order.
    pub fn cutouts(&self) -> Vec<Cow<'_, PcbCutout>> {
        let sketch = self
            .sketch
            .iter()
            .flat_map(|stored| stored.cutouts.iter())
            .map(Cow::Borrowed);
        let placed = self
            .footprints
            .iter()
            .flat_map(Footprint::placed_cutouts)
            .map(Cow::Owned);
        sketch.chain(placed).collect()
    }

    /// Whether any placed footprint carries a cutout or pocket of its own:
    /// the `snxpcb/1.16` content.
    pub fn has_footprint_cutouts(&self) -> bool {
        self.footprints.iter().any(|fp| !fp.cutouts.is_empty())
    }
}

/// `sin` and `cos` of `deg`, exact on the quarter turns, as the pad world
/// transform turns.
fn sin_cos_deg(deg: f64) -> (f64, f64) {
    let turn = deg.rem_euclid(360.0);
    if turn == 0.0 || turn == 360.0 {
        (0.0, 1.0)
    } else if turn == 90.0 {
        (1.0, 0.0)
    } else if turn == 180.0 {
        (0.0, -1.0)
    } else if turn == 270.0 {
        (-1.0, 0.0)
    } else {
        turn.to_radians().sin_cos()
    }
}

#[cfg(test)]
#[path = "footprint_cutouts_tests.rs"]
mod tests;
