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

/// The side a depth-routing image of `face` holds the pockets of.
pub(crate) fn pocket_side(face: Face) -> PocketSide {
    match face {
        Face::Top => PocketSide::Top,
        Face::Bottom => PocketSide::Bottom,
    }
}

/// The depth-routing image of the side a pocket is cut from.
pub(crate) fn pocket_image(side: PocketSide) -> FabLayer {
    FabLayer::DepthRout(match side {
        PocketSide::Top => Face::Top,
        PocketSide::Bottom => Face::Bottom,
    })
}

/// Every cutout that is not through the board, the board sketch's and the
/// placed parts' (#3201), as a region on its side's depth-routing image. A
/// pocket with no depth, or a depth not
/// inside the board's thickness (`PcbCutout::pocket_cut_depth`, the
/// check the 3D view and the STEP model make), is left out with a note
/// naming it; one whose ring or depth cannot be written is counted as
/// skipped.
pub(crate) fn pockets(images: &mut Images, board: &PcbBoard, frame: FabFrame, tally: &mut Tally) {
    let thickness = board.effective_thickness_mm();
    let cutouts = board.cutouts();
    for cutout in cutouts.iter().filter(|c| !c.through) {
        let depth = match cutout.pocket_cut_depth(thickness) {
            Ok(depth) => depth,
            Err(fault) => {
                tally.skip_pocket(cutout.uuid, fault);
                continue;
            }
        };
        let outline = cutout
            .boundary
            .iter()
            .map(|p| frame.of_mm(*p, "pocket"))
            .collect::<Result<Vec<_>, _>>();
        match (outline, mm_to_nm(depth, "pocket.depth")) {
            (Ok(outline), Ok(depth)) if outline.len() >= 3 => push(
                images,
                pocket_image(cutout.side),
                Mark::Region {
                    outline,
                    holes: Vec::new(),
                    attributes: Attributes {
                        depth: Some(depth),
                        ..Attributes::default()
                    },
                },
            ),
            _ => tally.skipped += 1,
        }
    }
}
