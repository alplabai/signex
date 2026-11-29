//! The DOF card's free-motion rows (mockup row 179, #3242): each motion of
//! the solve with what it moves, named as Caner (2026-11-28) asked: the
//! closed shape it moves, else one entity by kind and creation order.

use signex_bake::closed_profiles::closed_profiles;
use signex_sketch::SketchData;
use signex_sketch::entity::EntityKind;
use signex_sketch::id::SketchEntityId;
use signex_sketch::solver::free_motion::{FreeMotion, FreeMotions, MotionKind};

use crate::panels::{EntityNameKind, EntityOrdinal, FreeMotionSummary, MotionObject};

/// One row per motion of `motions`, a solve of `sketch`; the first entity a
/// motion moves is Show's target.
pub(super) fn build_free_motion_summaries(
    motions: &FreeMotions,
    sketch: Option<&SketchData>,
) -> Vec<FreeMotionSummary> {
    let Some(sketch) = sketch else {
        return Vec::new();
    };
    let profiles = profile_members(sketch);
    motions
        .motions
        .iter()
        .filter_map(|motion| {
            let focus_entity_id = *motion.entities.first()?;
            let entity = ordinal(sketch, subject(motion, sketch)?)?;
            let object = profiles
                .iter()
                .find(|(_, members)| motion.entities.iter().all(|id| members.contains(id)))
                .map_or(MotionObject::Entity(entity), |(seed, _)| {
                    MotionObject::Profile {
                        seed: *seed,
                        entity,
                    }
                });
            let pivot = match motion.kind {
                MotionKind::Rotate { about } => ordinal(sketch, about).map(MotionObject::Entity),
                _ => None,
            };
            Some(FreeMotionSummary {
                focus_entity_id,
                object,
                kind: motion.kind,
                pivot,
            })
        })
        .collect()
}

/// Each closed profile's seed and every entity it is made of: its edges and
/// their end, centre and circle entities.
fn profile_members(sketch: &SketchData) -> Vec<(SketchEntityId, Vec<SketchEntityId>)> {
    closed_profiles(sketch)
        .into_iter()
        .map(|profile| {
            let mut members = Vec::new();
            for id in &profile.edges {
                members.push(*id);
                let Some(edge) = sketch.entities.iter().find(|e| e.id == *id) else {
                    continue;
                };
                match edge.kind {
                    EntityKind::Line { start, end } => members.extend([start, end]),
                    EntityKind::Arc {
                        center, start, end, ..
                    } => members.extend([center, start, end]),
                    EntityKind::Circle { center, .. } => members.push(center),
                    EntityKind::Point { .. } => {}
                }
            }
            (profile.seed, members)
        })
        .collect()
}

/// The entity a motion line names when no closed shape holds it: the line
/// that turns or slides as a whole, else the first entity it moves.
fn subject(motion: &FreeMotion, sketch: &SketchData) -> Option<SketchEntityId> {
    let first = *motion.entities.first()?;
    let line = |a: SketchEntityId, b: SketchEntityId| {
        sketch.entities.iter().find_map(|e| match e.kind {
            EntityKind::Line { start, end }
                if (start == a && end == b) || (start == b && end == a) =>
            {
                Some(e.id)
            }
            _ => None,
        })
    };
    Some(match (motion.kind, motion.entities.as_slice()) {
        (MotionKind::Rotate { about }, [point]) => line(*point, about).unwrap_or(first),
        (_, [a, b]) => line(*a, *b).unwrap_or(first),
        _ => first,
    })
}

/// `id` as "Line 3": its kind and its place among the sketch's entities of
/// that kind, in creation (sketch) order, from one.
fn ordinal(sketch: &SketchData, id: SketchEntityId) -> Option<EntityOrdinal> {
    let name_kind = |kind: &EntityKind| match kind {
        EntityKind::Point { .. } => EntityNameKind::Point,
        EntityKind::Line { .. } => EntityNameKind::Line,
        EntityKind::Arc { .. } => EntityNameKind::Arc,
        EntityKind::Circle { .. } => EntityNameKind::Circle,
    };
    let kind = name_kind(&sketch.entities.iter().find(|e| e.id == id)?.kind);
    let ordinal = sketch
        .entities
        .iter()
        .filter(|e| name_kind(&e.kind) == kind)
        .position(|e| e.id == id)?
        + 1;
    Some(EntityOrdinal { kind, ordinal })
}

#[cfg(test)]
#[path = "free_motion_summaries_tests.rs"]
mod tests;
