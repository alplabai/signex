//! Depth-limited cutouts (pockets, #2595) on a depth-routing image per
//! side. A pocket is not on the profile: the board is not cut through
//! there. Each pocket is a filled region of the area to remove, with its
//! depth in mm as the `PocketDepth` object attribute; the side is the
//! image's own (`Depthrout,Top` or `Depthrout,Bot`). See
//! `docs/FABRICATION_OUTPUTS.md`, "Pockets".

use pcb_geom::mm_to_nm;
use signex_types::pcb::PcbBoard;
use signex_types::sketch::attr::PocketSide;

use super::collect::{Images, push};
use super::frame::FabFrame;
use super::layers::{FabLayer, Face};
use super::marks::{Attributes, Mark};
use super::notes::Tally;

/// The sides whose depth-routing image has pockets, top first.
pub(crate) fn pocket_faces(images: &Images) -> Vec<Face> {
    images
        .keys()
        .filter_map(|layer| match layer {
            FabLayer::DepthRout(face) => Some(*face),
            _ => None,
        })
        .collect()
}

/// The depth-routing image of the side a pocket is cut from.
pub(crate) fn pocket_image(side: PocketSide) -> FabLayer {
    FabLayer::DepthRout(match side {
        PocketSide::Top => Face::Top,
        PocketSide::Bottom => Face::Bottom,
    })
}

/// Every board sketch cutout that is not through the board, as a region on
/// its side's depth-routing image. A pocket whose ring or depth cannot be
/// written is counted as skipped.
pub(crate) fn pockets(images: &mut Images, board: &PcbBoard, frame: FabFrame, tally: &mut Tally) {
    let cutouts = board.sketch.iter().flat_map(|s| s.cutouts.iter());
    for cutout in cutouts.filter(|c| !c.through) {
        let outline = cutout
            .boundary
            .iter()
            .map(|p| frame.of_mm(*p, "pocket"))
            .collect::<Result<Vec<_>, _>>();
        let depth = cutout
            .depth
            .map(|d| mm_to_nm(d, "pocket.depth"))
            .transpose();
        match (outline, depth) {
            (Ok(outline), Ok(depth)) if outline.len() >= 3 => push(
                images,
                pocket_image(cutout.side),
                Mark::Region {
                    outline,
                    holes: Vec::new(),
                    attributes: Attributes {
                        depth,
                        ..Attributes::default()
                    },
                },
            ),
            _ => tally.skipped += 1,
        }
    }
}
