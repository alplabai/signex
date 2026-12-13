//! A closed profile set to Bake as: Pad (mockup row 219): what the pad bakes
//! as, and when the profile bakes no pad at all. A plain axis-aligned
//! rectangle or slot bakes as a standard Rect or Oval pad; any other outline
//! bakes as a custom pad. An open profile, or one that crosses itself, bakes
//! nothing and says where it is open. Rules: `docs/FOOTPRINT_SKETCH.md`,
//! "Custom pads from profiles".

use std::collections::{HashMap, HashSet};

use signex_sketch::attr::{CustomPadShape, PadAttr, PadShape};
use signex_sketch::entity::EntityKind;
use signex_sketch::id::SketchEntityId;
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::FullSolveOutput;
use signex_sketch::solver::state::point_xy;
use signex_types::pcb::Point;
use signex_types::pcb_pad_shape::outline_fault;

use crate::open_ends::warn_open_profiles;
use crate::profile::{
    ProfileEntities, TraceError, TraceResult, connected_edges, profile_polygon,
    trace_closed_profile_entities,
};
use crate::warning::{BakeWarning, ProfileAttr};

/// How far, in mm, a solved position may be from an exact axis-aligned edge.
const TOLERANCE_MM: f64 = 1e-4;

/// The shape a profile pad bakes as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BakesAs {
    Rect,
    Oval,
    Custom,
}

/// A profile that bakes as a standard shape: `Rect` or `Oval`, its size
/// (x, y) and its centre, in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandardProfile {
    pub shape: BakesAs,
    pub size: [f64; 2],
    pub centre: [f64; 2],
}

/// What the closed profile through `seed` bakes as when it is a pad, at
/// `solve`, for the Bake as list.
pub fn bakes_as(sketch: &SketchData, solve: &FullSolveOutput, seed: SketchEntityId) -> BakesAs {
    standard_profile(sketch, solve, seed).map_or(BakesAs::Custom, |standard| standard.shape)
}

/// The standard shape the profile through `seed` bakes as; `None` for any
/// other outline, which bakes as a custom pad. Only an axis-aligned
/// rectangle (four lines) and an axis-aligned slot (two lines, two arcs,
/// the board's slot rule) are standard: a turned one stays custom.
pub fn standard_profile(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    seed: SketchEntityId,
) -> Option<StandardProfile> {
    let traced = trace_closed_profile_entities(sketch, seed).ok()?;
    standard_of(sketch, solve, seed, &traced)
}

/// [`standard_profile`] of the profile through `seed`, already traced.
fn standard_of(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    seed: SketchEntityId,
    traced: &ProfileEntities,
) -> Option<StandardProfile> {
    if traced.edges.len() != 4 {
        return None;
    }
    let mut corners: Vec<(f64, f64)> = Vec::with_capacity(4);
    for edge in &traced.edges {
        corners.push(point_xy(
            edge.from,
            &solve.result.state,
            &solve.result.index,
            sketch,
        )?);
    }
    // One pass over the sketch, not one per edge.
    let lines: HashSet<SketchEntityId> = sketch
        .entities
        .iter()
        .filter(|e| matches!(e.kind, EntityKind::Line { .. }))
        .map(|e| e.id)
        .collect();
    let is_line = |id: SketchEntityId| lines.contains(&id);
    let (min_x, max_x) = extent(corners.iter().map(|c| c.0));
    let (min_y, max_y) = extent(corners.iter().map(|c| c.1));
    let (width, height) = (max_x - min_x, max_y - min_y);
    if width <= TOLERANCE_MM || height <= TOLERANCE_MM {
        return None;
    }
    let centre = [(min_x + max_x) / 2.0, (min_y + max_y) / 2.0];
    let horizontal = |i: usize| (corners[i].1 - corners[(i + 1) % 4].1).abs() <= TOLERANCE_MM;
    let vertical = |i: usize| (corners[i].0 - corners[(i + 1) % 4].0).abs() <= TOLERANCE_MM;

    if traced.edges.iter().all(|edge| is_line(edge.id)) {
        let alternates = (horizontal(0) && vertical(1) && horizontal(2) && vertical(3))
            || (vertical(0) && horizontal(1) && vertical(2) && horizontal(3));
        return alternates.then_some(StandardProfile {
            shape: BakesAs::Rect,
            size: [width, height],
            centre,
        });
    }

    let slot = crate::board::slot_size(sketch, solve, seed)?;
    let line = traced.edges.iter().position(|edge| is_line(edge.id))?;
    let size = if horizontal(line) {
        [slot.length, slot.width]
    } else if vertical(line) {
        [slot.width, slot.length]
    } else {
        return None;
    };
    Some(StandardProfile {
        shape: BakesAs::Oval,
        size,
        centre,
    })
}

/// The standard shape pad `attr` bakes as, when it is a profile pad whose
/// profile is a plain rectangle or slot.
pub(crate) fn standard_pad(
    attr: &PadAttr,
    sketch: &SketchData,
    solve: &FullSolveOutput,
) -> Option<StandardProfile> {
    let seed = profile_seed(attr)?;
    standard_profile(sketch, solve, seed)
}

/// What a profile pad's outline traces to: its polygon (or why it has
/// none) and the standard shape it bakes as, if any.
#[derive(Clone, Debug)]
pub(crate) struct PadProfile {
    pub traced: TraceResult,
    pub standard: Option<StandardProfile>,
}

impl PadProfile {
    fn of(sketch: &SketchData, solve: &FullSolveOutput, seed: SketchEntityId) -> Self {
        match trace_closed_profile_entities(sketch, seed) {
            Ok(entities) => Self {
                traced: profile_polygon(sketch, solve, &entities),
                standard: standard_of(sketch, solve, seed, &entities),
            },
            Err(error) => Self {
                traced: Err(error),
                standard: None,
            },
        }
    }
}

/// The profiles of one pad bake, traced once per seed edge: every instance
/// of a pattern shares its source's outline, so it is not traced again for
/// each one (#3763).
#[derive(Debug, Default)]
pub(crate) struct PadProfiles {
    by_seed: HashMap<SketchEntityId, PadProfile>,
}

impl PadProfiles {
    /// The profile pad `attr` traces; `None` when it is no profile pad.
    pub(crate) fn of(
        &mut self,
        attr: &PadAttr,
        sketch: &SketchData,
        solve: &FullSolveOutput,
    ) -> Option<&PadProfile> {
        let seed = profile_seed(attr)?;
        Some(
            self.by_seed
                .entry(seed)
                .or_insert_with(|| PadProfile::of(sketch, solve, seed)),
        )
    }
}

fn profile_seed(attr: &PadAttr) -> Option<SketchEntityId> {
    match &attr.shape {
        PadShape::Custom(CustomPadShape::SketchProfile { source }) => source.first().copied(),
        _ => None,
    }
}

/// The edges of every profile a pad traces, open or closed: an open one is
/// found from its seed edge through the edges joined to it.
pub fn pad_profile_edges(sketch: &SketchData) -> HashSet<SketchEntityId> {
    sketch
        .entities
        .iter()
        .filter_map(|e| e.pad.as_ref())
        .filter_map(profile_seed)
        .flat_map(|seed| connected_edges(sketch, seed))
        .collect()
}

/// Whether pad `attr` bakes nothing because its profile is open, branches
/// or crosses itself; pushes the warning that says where (each once). A pad
/// that is no profile pad, or whose profile is fine, is not refused.
/// `profile` is the one [`PadProfiles::of`] gave for `attr`.
pub(crate) fn refuses_profile(
    attr: &PadAttr,
    pad: &str,
    profile: Option<&PadProfile>,
    sketch: &SketchData,
    solve: &FullSolveOutput,
    warnings: &mut Vec<BakeWarning>,
) -> bool {
    let (Some(seed), Some(profile)) = (profile_seed(attr), profile) else {
        return false;
    };
    let say = |warnings: &mut Vec<BakeWarning>, warning: BakeWarning| {
        if !warnings.contains(&warning) {
            warnings.push(warning);
        }
    };
    // The pad as a warning names it: its number, and its name when set.
    let pad = if attr.name.is_empty() {
        pad.to_owned()
    } else {
        format!("{pad} {}", attr.name)
    };
    match &profile.traced {
        Ok(vertices) => {
            let outline: Vec<Point> = vertices
                .iter()
                .map(|v| Point { x: v[0], y: v[1] })
                .collect();
            let Some(fault) = outline_fault(&outline) else {
                return false;
            };
            say(warnings, BakeWarning::CustomProfileRefused { pad, fault });
            true
        }
        Err(TraceError::OpenChain) => {
            say(warnings, BakeWarning::CustomProfileOpen { pad });
            let chain = connected_edges(sketch, seed);
            warn_open_profiles(
                sketch,
                solve,
                ProfileAttr::Pad,
                |e| chain.contains(&e.id),
                warnings,
            );
            true
        }
        Err(TraceError::Branching) => {
            say(
                warnings,
                BakeWarning::ProfileBranches {
                    entity: seed,
                    attr: ProfileAttr::Pad,
                },
            );
            true
        }
        // The bake keeps its own fallback for these.
        Err(TraceError::CircleInProfile | TraceError::NotAnEdge) => false,
        Err(error) => {
            say(
                warnings,
                BakeWarning::TraceFailed {
                    entity: seed,
                    attr: ProfileAttr::Pad,
                    error: error.clone(),
                },
            );
            true
        }
    }
}

fn extent(values: impl Iterator<Item = f64>) -> (f64, f64) {
    values.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
        (lo.min(v), hi.max(v))
    })
}

#[cfg(test)]
#[path = "pad_profile_tests.rs"]
mod tests;
