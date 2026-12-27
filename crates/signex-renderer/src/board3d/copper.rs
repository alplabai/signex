//! The board's laminate: its outline, the openings through it and its
//! walls. The layers on it are in `layers`.

use std::ops::Range;

use signex_gfx::ring_fill::{disjoint_holes, retain_holes_inside};
use signex_gfx::scene3d::Scene3d;
use signex_types::pcb::PadType;

use super::stack::StackHeights;
use super::{Board3dColors, board_xy};
use crate::pcb::PcbSnapshot;

/// Points round a drill hole or a via.
pub(super) const ROUND_SEGMENTS: usize = 16;
/// Points round each end of a track.
const CAP_SEGMENTS: usize = 8;
/// Space round the copper when the board has no outline, mm.
const NO_OUTLINE_MARGIN_MM: f32 = 1.0;

/// The laminate between its two copper planes: its outline (or, with none,
/// the box round the copper) less the cutouts, mounting holes, pad drills
/// and via drills that lie inside it. The walls run the board's full
/// thickness, FR-4 on the edge and in unplated holes, plated in a plated
/// drill; a pocket opens only its own face, its walls stop at its floor
/// and a drill in its floor runs through the floor only (#2595). Empty
/// when there is nothing to frame. A hole that meets one cut before it
/// (two vias at one point, a drill in a cutout) is left out, so one such
/// pair cannot cost every hole; the openings count them. Without
/// `include_vias` the via drills are left out, as the STEP file leaves
/// them; the vias still frame a board with no outline.
pub(super) fn append_board_slab(
    scene: &mut Scene3d,
    every: &PcbSnapshot,
    heights: &StackHeights,
    colors: &Board3dColors,
    include_vias: bool,
) -> (Range<u32>, SlabOpenings) {
    let start = scene.indices.len() as u32;
    let Some(outline) = slab_outline(every) else {
        return (start..start, SlabOpenings::default());
    };
    let slab = if include_vias {
        slab_openings(every, &outline, heights.thickness)
    } else {
        let mut drilled = every.clone();
        drilled.vias.clear();
        slab_openings(&drilled, &outline, heights.thickness)
    };
    let rings: Vec<Vec<[f32; 2]>> = slab.openings.iter().map(Opening::ring).collect();
    for (z, bottom) in [(heights.bottom_core, true), (heights.top_core, false)] {
        let holes: Vec<Vec<[f32; 2]>> = (0..rings.len())
            .filter(|&i| slab.breaks_face(i, bottom))
            .map(|i| rings[i].clone())
            .collect();
        scene.append_face(&outline, &holes, z, colors.substrate);
    }
    scene.append_walls(&outline, 0.0, heights.thickness, colors.substrate);
    for (index, (opening, ring)) in slab.openings.iter().zip(&rings).enumerate() {
        let wall = if opening.is_plated() {
            colors.finish
        } else {
            colors.substrate
        };
        let (z0, z1) = slab.wall_span(index, heights.thickness);
        // A pocket's floor: the board left under (or over) the cut, less
        // the drills through it.
        if let Opening::Pocket { from_bottom, .. } = opening {
            let floor = if *from_bottom { z1 } else { z0 };
            let drills: Vec<Vec<[f32; 2]>> =
                slab.drills_in(index).map(|i| rings[i].clone()).collect();
            scene.append_face(ring, &drills, floor, colors.substrate);
        }
        scene.append_walls(ring, z0, z1, wall);
    }
    (start..scene.indices.len() as u32, slab)
}

/// An opening through the board slab, in the 3D frame.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Opening {
    /// A cutout, closing point not repeated.
    Cutout(Vec<[f32; 2]>),
    /// A pocket (#2595): a cutout from one face that stops `depth` mm in,
    /// leaving a floor; strictly inside the board's thickness.
    Pocket {
        ring: Vec<[f32; 2]>,
        depth: f32,
        from_bottom: bool,
    },
    /// A mounting hole, pad drill or via drill.
    Drill {
        center: [f32; 2],
        diameter: f32,
        /// A via or plated pad's drill: its wall is metal.
        plated: bool,
        /// The index of the pocket whose floor it is drilled through, in
        /// [`SlabOpenings::openings`]; `None` for a drill through the
        /// whole board.
        in_pocket: Option<usize>,
        /// An exact slot's outline in the 3D frame (#3128); empty for a
        /// round drill.
        slot: Vec<[f32; 2]>,
    },
}

impl Opening {
    /// The opening as a ring: a slot as its outline, a round drill as a
    /// circle of `ROUND_SEGMENTS` points.
    pub(super) fn ring(&self) -> Vec<[f32; 2]> {
        match self {
            Self::Cutout(ring) | Self::Pocket { ring, .. } => ring.clone(),
            Self::Drill { slot, .. } if !slot.is_empty() => slot.clone(),
            Self::Drill {
                center, diameter, ..
            } => circle(*center, diameter * 0.5, ROUND_SEGMENTS),
        }
    }

    fn is_plated(&self) -> bool {
        matches!(self, Self::Drill { plated: true, .. })
    }

    /// Whether the opening breaks the bottom face (`bottom`) or the top
    /// face: a through opening breaks both, a pocket only its own.
    pub(super) fn opens(&self, bottom: bool) -> bool {
        match self {
            Self::Pocket { from_bottom, .. } => *from_bottom == bottom,
            Self::Cutout(_) | Self::Drill { .. } => true,
        }
    }

    /// The heights its walls run between in a board `thickness` mm thick.
    pub(super) fn span(&self, thickness: f32) -> (f32, f32) {
        match self {
            Self::Pocket {
                depth, from_bottom, ..
            } if *from_bottom => (0.0, *depth),
            Self::Pocket { depth, .. } => (thickness - depth, thickness),
            Self::Cutout(_) | Self::Drill { .. } => (0.0, thickness),
        }
    }
}

/// The openings the slab cuts, cutouts and pockets first, then the drills,
/// and what was left out.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct SlabOpenings {
    pub openings: Vec<Opening>,
    /// Holes left out because each meets a hole cut before it, and through
    /// cutouts left out because each crosses the outline (#3320).
    pub dropped: usize,
    /// Pockets not cut (#2595): no depth, a depth not inside the board's
    /// thickness, fewer than three points, a ring crossing the outline, or
    /// one meeting an opening cut before it.
    pub pockets_left_out: usize,
}

impl SlabOpenings {
    /// Whether opening `index` is a hole in the bottom face (`bottom`) or
    /// the top face: a drill in the floor of a pocket that opens that face
    /// is inside the pocket's hole, not a hole of its own.
    fn breaks_face(&self, index: usize, bottom: bool) -> bool {
        let opening = &self.openings[index];
        match opening {
            Opening::Drill {
                in_pocket: Some(pocket),
                ..
            } => !self.openings[*pocket].opens(bottom),
            _ => opening.opens(bottom),
        }
    }

    /// The heights opening `index`'s walls run between: a drill in a
    /// pocket's floor through the floor only.
    fn wall_span(&self, index: usize, thickness: f32) -> (f32, f32) {
        let opening = &self.openings[index];
        let Opening::Drill {
            in_pocket: Some(pocket),
            ..
        } = opening
        else {
            return opening.span(thickness);
        };
        let pocket = &self.openings[*pocket];
        let (z0, z1) = pocket.span(thickness);
        if pocket.opens(true) {
            (z1, thickness)
        } else {
            (0.0, z0)
        }
    }

    /// The drills through pocket `index`'s floor.
    fn drills_in(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        self.openings.iter().enumerate().filter_map(move |(i, o)| {
            matches!(o, Opening::Drill { in_pocket: Some(p), .. } if *p == index).then_some(i)
        })
    }
}

/// The slab's outline in the 3D frame: the board outline, or with none the
/// box round the copper; `None` when there is nothing to frame.
pub(super) fn slab_outline(every: &PcbSnapshot) -> Option<Vec<[f32; 2]>> {
    let features = &every.board_features;
    if features.outline.len() >= 3 {
        Some(features.outline.iter().copied().map(board_xy).collect())
    } else {
        copper_box(every)
    }
}

/// The cutouts, pockets, mounting holes, pad drills and via drills that lie
/// inside `outline`. A cutout or pocket that meets one before it is left
/// out (`disjoint_holes`), as is a drill that meets a cutout or a drill
/// before it or crosses a pocket's edge; a drill wholly inside a pocket is
/// drilled through its floor. A through cutout that crosses the outline is
/// left out and counted in `dropped` (#3320). A pocket whose `PocketInput::fault` is set,
/// whose depth the `f32` rounding puts at `thickness`, that crosses the
/// outline or that meets an opening before it is not cut and is counted in
/// `pockets_left_out`, never in `dropped`.
pub(super) fn slab_openings(
    every: &PcbSnapshot,
    outline: &[[f32; 2]],
    thickness: f32,
) -> SlabOpenings {
    let features = &every.board_features;
    let cutouts = features
        .cutouts
        .iter()
        .filter(|cutout| cutout.len() >= 3)
        .map(|cutout| Opening::Cutout(cutout.iter().copied().map(board_xy).collect()));
    let mut pockets_left_out = 0;
    let pockets: Vec<Opening> = features
        .pockets
        .iter()
        .filter_map(|pocket| {
            let depth = pocket
                .depth_mm
                .filter(|d| pocket.fault.is_none() && *d < thickness && pocket.ring.len() >= 3);
            let Some(depth) = depth else {
                pockets_left_out += 1;
                return None;
            };
            Some(Opening::Pocket {
                ring: pocket.ring.iter().copied().map(board_xy).collect(),
                depth,
                from_bottom: pocket.from_bottom,
            })
        })
        .collect();
    let drills: Vec<Opening> = features
        .holes
        .iter()
        .map(|hole| (hole.center, hole.drill_mm, false, &[][..]))
        .chain(every.pads.iter().map(|pad| {
            let plated = pad.pad_type == PadType::Thru;
            (pad.center, pad.drill_mm, plated, &pad.drill_outline[..])
        }))
        .chain(
            every
                .vias
                .iter()
                .map(|via| (via.center, via.drill_mm, true, &[][..])),
        )
        .filter(|(_, drill, _, _)| drill.is_finite() && *drill > 0.0)
        .map(|(center, drill, plated, slot)| Opening::Drill {
            center: board_xy(center),
            diameter: drill,
            plated,
            in_pocket: None,
            slot: slot.iter().copied().map(board_xy).collect(),
        })
        .collect();
    // A pocket that crosses the outline (an edge rebate) or meets an
    // opening before it (a top and a bottom pocket stacked) is a pocket
    // left out, not a hole. A through cutout that crosses the outline, or
    // lies outside it, is a hole left out (#3320).
    let shaped: Vec<Opening> = cutouts.chain(pockets).collect();
    let pockets_shaped = pocket_count(&shaped);
    let cutouts_shaped = shaped.len() - pockets_shaped;
    let inside = keep_inside(outline, shaped);
    let pockets_inside = pocket_count(&inside);
    let cutouts_outside = cutouts_shaped - (inside.len() - pockets_inside);
    let (mut openings, mut dropped) = keep_disjoint(inside);
    let pockets_met = pockets_inside - pocket_count(&openings);
    dropped = dropped.saturating_sub(pockets_met) + cutouts_outside;
    pockets_left_out += pockets_shaped - pockets_inside + pockets_met;
    // The drills against the cutouts and each other; the pockets apart.
    let through: Vec<Opening> = openings
        .iter()
        .filter(|o| !matches!(o, Opening::Pocket { .. }))
        .cloned()
        .collect();
    let first_drill = through.len();
    let (with_drills, drills_dropped) = keep_disjoint(
        through
            .into_iter()
            .chain(keep_inside(outline, drills))
            .collect(),
    );
    dropped += drills_dropped;
    for mut drill in with_drills.into_iter().skip(first_drill) {
        match pocket_of(&openings, &drill) {
            Ok(pocket) => {
                if let Opening::Drill { in_pocket, .. } = &mut drill {
                    *in_pocket = pocket;
                }
                openings.push(drill);
            }
            Err(()) => dropped += 1,
        }
    }
    SlabOpenings {
        openings,
        dropped,
        pockets_left_out,
    }
}

/// The pocket among `openings` whose floor `drill` lies wholly inside
/// (`Ok(None)` for none); `Err` when it crosses a pocket's edge.
fn pocket_of(openings: &[Opening], drill: &Opening) -> Result<Option<usize>, ()> {
    let ring = drill.ring();
    for (index, pocket) in openings.iter().enumerate() {
        let Opening::Pocket { ring: edge, .. } = pocket else {
            continue;
        };
        let mut inside = vec![ring.clone()];
        retain_holes_inside(edge, &mut inside);
        if !inside.is_empty() {
            return Ok(Some(index));
        }
        if disjoint_holes(vec![edge.clone(), ring.clone()]).1 > 0 {
            return Err(());
        }
    }
    Ok(None)
}

/// How many of `openings` are pockets.
fn pocket_count(openings: &[Opening]) -> usize {
    openings
        .iter()
        .filter(|o| matches!(o, Opening::Pocket { .. }))
        .count()
}

/// `openings` less each whose ring is not wholly inside `outline`.
fn keep_inside(outline: &[[f32; 2]], openings: Vec<Opening>) -> Vec<Opening> {
    openings
        .into_iter()
        .filter(|opening| {
            let mut one = vec![opening.ring()];
            retain_holes_inside(outline, &mut one);
            !one.is_empty()
        })
        .collect()
}

/// `openings` less each that meets one kept before it
/// (`disjoint_holes`), and how many were left out.
fn keep_disjoint(mut openings: Vec<Opening>) -> (Vec<Opening>, usize) {
    let rings: Vec<Vec<[f32; 2]>> = openings.iter().map(Opening::ring).collect();
    let (kept, dropped) = disjoint_holes(rings.clone());
    // `kept` is `rings` in order less the dropped ones: walk both.
    let mut next = kept.iter().peekable();
    let survived: Vec<bool> = rings
        .iter()
        .map(|ring| {
            let hit = next.peek().is_some_and(|k| *k == ring);
            if hit {
                next.next();
            }
            hit
        })
        .collect();
    let mut keep = survived.iter();
    openings.retain(|_| keep.next().copied().unwrap_or(false));
    (openings, dropped)
}

/// A circle of `segments` points, counter-clockwise.
pub(super) fn circle(center: [f32; 2], radius: f32, segments: usize) -> Vec<[f32; 2]> {
    (0..segments)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / segments as f32;
            [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
        })
        .collect()
}

/// The outline of a track from `a` to `b`, `radius` half its width, with
/// round ends.
pub(super) fn capsule(a: [f32; 2], b: [f32; 2], radius: f32) -> Vec<[f32; 2]> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = (dx * dx + dy * dy).sqrt();
    let heading = if len > 0.0 { dy.atan2(dx) } else { 0.0 };
    let half_turn = std::f32::consts::PI;
    let mut points = Vec::with_capacity(2 * (CAP_SEGMENTS + 1));
    // Round the `b` end from one side to the other, then the `a` end.
    for (end, start) in [
        (b, heading - half_turn / 2.0),
        (a, heading + half_turn / 2.0),
    ] {
        for i in 0..=CAP_SEGMENTS {
            let t = start + half_turn * i as f32 / CAP_SEGMENTS as f32;
            points.push([end[0] + radius * t.cos(), end[1] + radius * t.sin()]);
        }
    }
    points
}

/// The ring of a stroke from `a` to `b`, `radius` either side, cut square
/// at both points: a Square or Flat track end (#2575), whose reach the
/// emitter has already added.
pub(super) fn bar(a: [f32; 2], b: [f32; 2], radius: f32) -> Vec<[f32; 2]> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = (dx * dx + dy * dy).sqrt();
    let (nx, ny) = if len > 0.0 {
        (-dy / len * radius, dx / len * radius)
    } else {
        (0.0, radius)
    };
    vec![
        [a[0] - nx, a[1] - ny],
        [b[0] - nx, b[1] - ny],
        [b[0] + nx, b[1] + ny],
        [a[0] + nx, a[1] + ny],
    ]
}

/// The box round the copper, with a margin, as a ring; `None` with none.
fn copper_box(every: &PcbSnapshot) -> Option<Vec<[f32; 2]>> {
    let points = every
        .pads
        .iter()
        .flat_map(|pad| pad.outline.iter().copied())
        .chain(every.traces.iter().flat_map(|t| [t.p0, t.p1]))
        .chain(every.vias.iter().map(|v| v.center))
        .chain(every.zones.iter().flat_map(|z| z.vertices.iter().copied()))
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .map(board_xy);
    let mut extent: Option<([f32; 2], [f32; 2])> = None;
    for p in points {
        extent = Some(match extent {
            None => (p, p),
            Some((lo, hi)) => (
                [lo[0].min(p[0]), lo[1].min(p[1])],
                [hi[0].max(p[0]), hi[1].max(p[1])],
            ),
        });
    }
    let (lo, hi) = extent?;
    let m = NO_OUTLINE_MARGIN_MM;
    Some(vec![
        [lo[0] - m, lo[1] - m],
        [hi[0] + m, lo[1] - m],
        [hi[0] + m, hi[1] + m],
        [lo[0] - m, hi[1] + m],
    ])
}
