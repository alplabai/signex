//! The board as a STEP file (#2488): the board body as an exact solid on
//! the MCAD kernel, with each component's body placed as the 3D view
//! places it. The slab's outline and openings and the parts come from the
//! same code as the 3D view, so the file and the view agree. Rules:
//! `docs/BOARD_OUTPUT.md`, "STEP export".

use std::collections::HashMap;

use signex_gfx::scene3d::Scene3d;
use signex_mcad::{
    BuildWatch, Hole, McadError, StepHeader, StepMesh, StepModel, StepSchema, StepSolid, Unwatched,
    board_body_watched, write_step_watched,
};
use signex_types::part::FootprintSourceRef;
use signex_types::pcb::PcbBoard;

use super::copper::{Opening, slab_openings, slab_outline};
use super::{Board3dColors, Board3dInput, ComponentModel, board_thickness_mm, parts};
use crate::pcb::{PcbLayerView, PcbSnapshot};

/// What a board STEP file is made from.
pub struct BoardStepInput<'a> {
    pub board: &'a PcbBoard,
    /// The models read for the board's library footprints; a footprint
    /// whose source has none is a plain body, as in the 3D view.
    pub models: &'a HashMap<FootprintSourceRef, ComponentModel>,
    pub schema: StepSchema,
    pub header: StepHeader,
    /// The product's name, e.g. the board's file stem.
    pub product: String,
    /// Whether the via drills are cut into the board body (#2498). A
    /// mechanical model is often wanted without them; pad drills and
    /// mounting holes are cut either way.
    pub include_vias: bool,
}

/// A board STEP file and what went into it.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardStep {
    pub bytes: Vec<u8>,
    /// Component bodies written.
    pub parts: usize,
    /// Holes left out of the board body because each meets a hole cut
    /// before it or, for a through cutout, crosses the board outline
    /// (#3320), as in the 3D view.
    pub dropped_holes: usize,
    /// Board sketch pockets the body does not cut (#2595), as in the 3D
    /// view (`SlabOpenings::pockets_left_out`); never in `dropped_holes`.
    pub pockets_left_out: usize,
}

/// The STEP file of `input.board`.
///
/// # Errors
///
/// [`McadError::InvalidInput`] when the board has no outline and no copper
/// to frame; any [`McadError`] the board body or the writer gives.
pub fn board_step(input: &BoardStepInput<'_>) -> Result<BoardStep, McadError> {
    board_step_watched(input, &mut Unwatched)
}

/// [`board_step`], telling `watch` how far the board body and the file
/// are and stopping when it asks to.
///
/// # Errors
///
/// Those of [`board_step`]; [`McadError::Cancelled`] when `watch` asks to
/// stop.
pub fn board_step_watched(
    input: &BoardStepInput<'_>,
    watch: &mut dyn BuildWatch,
) -> Result<BoardStep, McadError> {
    let board = input.board;
    let thickness = board_thickness_mm(board);
    let mut every = PcbSnapshot::from_board(board);
    // The outline first: with no board outline, the vias still frame the
    // copper box.
    let outline = slab_outline(&every).ok_or_else(|| McadError::InvalidInput {
        operation: "board STEP",
        reason: "the board has no outline and no copper".to_owned(),
    })?;
    if !input.include_vias {
        every.vias.clear();
    }
    let slab = slab_openings(&every, &outline, thickness as f32);
    let mut pockets_left_out = slab.pockets_left_out;
    let mut holes: Vec<Hole> = Vec::with_capacity(slab.openings.len());
    for opening in &slab.openings {
        match opening {
            Opening::Cutout(ring) => {
                holes.push(Hole::Polygon(ring.iter().map(|&p| xy(p)).collect()))
            }
            // A blind cut to its depth (#2595); one the rounding puts at
            // the far face is counted and left out rather than cut through.
            Opening::Pocket {
                ring,
                depth,
                from_bottom,
            } => {
                if mm(*depth) < thickness {
                    holes.push(Hole::Pocket {
                        outline: ring.iter().map(|&p| xy(p)).collect(),
                        depth: mm(*depth),
                        from_bottom: *from_bottom,
                    });
                } else {
                    pockets_left_out += 1;
                }
            }
            // Through the whole body, a pocket's floor included; an exact
            // slot (#3128) as its outline.
            Opening::Drill { slot, .. } if !slot.is_empty() => {
                holes.push(Hole::Polygon(slot.iter().map(|&p| xy(p)).collect()))
            }
            Opening::Drill {
                center, diameter, ..
            } => holes.push(Hole::Round {
                center: xy(*center),
                diameter: mm(*diameter),
            }),
        }
    }
    let outline: Vec<[f64; 2]> = outline.iter().map(|&p| xy(p)).collect();
    let body = board_body_watched(&outline, &holes, thickness, watch)?;
    let meshes = part_meshes(board, input.models, thickness as f32);
    let parts = meshes.len();
    let model = StepModel {
        schema: input.schema,
        header: input.header.clone(),
        product: input.product.clone(),
        solids: vec![StepSolid {
            name: "Board",
            solid: &body,
        }],
        meshes,
    };
    let bytes = write_step_watched(&model, watch)?;
    Ok(BoardStep {
        bytes,
        parts,
        dropped_holes: slab.dropped,
        pockets_left_out,
    })
}

/// Each footprint's part as the 3D view builds it, with every layer shown,
/// named by its designator.
fn part_meshes(
    board: &PcbBoard,
    models: &HashMap<FootprintSourceRef, ComponentModel>,
    thickness: f32,
) -> Vec<StepMesh> {
    let view = PcbLayerView::default();
    let input = Board3dInput {
        board,
        view: &view,
        models,
        colors: UNUSED_COLORS,
        // Only the parts are built here; the via drills do not reach them,
        // nor does pour copper (the STEP file holds no copper).
        include_vias: true,
        edge_gaps: &pcb_geom::EdgeGaps::none(),
    };
    board
        .footprints
        .iter()
        .enumerate()
        .filter_map(|(n, footprint)| {
            let mut scene = Scene3d::default();
            let part = parts::append_part(&mut scene, footprint, n, &input, thickness)?;
            Some(StepMesh {
                name: part.name,
                positions: scene
                    .vertices
                    .iter()
                    .map(|v| [mm(v.position[0]), mm(v.position[1]), mm(v.position[2])])
                    .collect(),
                triangles: scene
                    .indices
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .map(|t| [t[0], t[1], t[2]])
                    .collect(),
            })
        })
        .collect()
}

/// The file carries no colours.
const UNUSED_COLORS: Board3dColors = Board3dColors {
    mask: [0.0; 4],
    substrate: [0.0; 4],
    copper: [0.0; 4],
    finish: [0.0; 4],
    silk: [0.0; 4],
    body: [0.0; 4],
};

/// A 3D-frame length, mm, as f64 rounded to the nanometre, so the f32 of
/// the 3D view's `12.7` is written `12.7`, not `12.699999809265137`.
fn mm(x: f32) -> f64 {
    (f64::from(x) * 1e6).round() / 1e6
}

fn xy(p: [f32; 2]) -> [f64; 2] {
    [mm(p[0]), mm(p[1])]
}
