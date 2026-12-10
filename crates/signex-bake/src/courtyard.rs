//! Courtyard bake — turns CourtyardAttr-tagged closed-profile sketches
//! into the footprint's `courtyard: Polygon` field.
//!
//! Phase B / Stage 3 of the v0.14 sketch-mode plan. The courtyard is
//! a single polygon (IPC-7351 calls it the courtyard outline) that
//! tells PCB DRC how much room the part claims. Per the v3 schema,
//! `Footprint::courtyard: Polygon` is a single polygon — only the
//! first closed profile tagged with [`CourtyardAttr`] becomes the
//! courtyard; subsequent tagged profiles emit a warning.
//!
//! v0.14 scope:
//! - One CourtyardAttr per footprint becomes the courtyard polygon.
//! - Additional CourtyardAttr-tagged entities warn + skip.
//! - Open / branching / circle-containing profiles surface a warning
//!   from `signex_bake::trace_closed_profile` and skip.
//! - Construction entities are excluded from the trace by the walker.

use signex_library::primitive::footprint::Polygon;
use signex_sketch::SketchError;
use signex_sketch::entity::EntityKind;
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::FullSolveOutput;

use crate::open_ends::warn_open_profiles;
use crate::profile::TraceError;
use crate::traced_loops::TracedLoops;
use crate::warning::{BakeWarning, ProfileAttr};

/// Bake the first CourtyardAttr-tagged closed profile into
/// `courtyard_out`. The first non-construction Line entity carrying
/// CourtyardAttr is used as the trace seed.
///
/// Returns Ok even when the trace fails — failures are reported via
/// `warnings` so the bake pipeline can continue.
pub fn bake_courtyard(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    courtyard_out: &mut Polygon,
    warnings: &mut Vec<BakeWarning>,
) -> Result<(), SketchError> {
    let mut found_first = false;
    let mut open = false;
    let mut loops = TracedLoops::default();
    for entity in &sketch.entities {
        if entity.bake_skipped() {
            continue;
        }
        if entity.courtyard.is_none() {
            continue;
        }
        // The walker takes Line + Arc seeds (Circle seeds are skipped:
        // Circle profiles are not supported).
        if !matches!(
            entity.kind,
            EntityKind::Line { .. } | EntityKind::Arc { .. }
        ) {
            warnings.push(BakeWarning::SeedNotAnEdge {
                entity: entity.id,
                attr: ProfileAttr::Courtyard,
            });
            continue;
        }
        // The other edges of an already-traced courtyard loop are not
        // "another courtyard".
        if loops.contains("", entity.id) {
            continue;
        }

        match loops.trace("", sketch, solve, entity.id) {
            // Tracing records every edge of this loop, so an extra loop warns
            // once, not once per tagged edge.
            Ok(_) if found_first => {
                warnings.push(BakeWarning::CourtyardExtra { entity: entity.id })
            }
            Ok(vertices) => {
                *courtyard_out = Polygon::new(vertices);
                found_first = true;
            }
            Err(TraceError::OpenChain) => open = true,
            Err(TraceError::Branching) => warnings.push(BakeWarning::ProfileBranches {
                entity: entity.id,
                attr: ProfileAttr::Courtyard,
            }),
            Err(TraceError::CircleInProfile) => {
                warnings.push(BakeWarning::CourtyardCircle { entity: entity.id })
            }
            Err(error) => warnings.push(BakeWarning::TraceFailed {
                entity: entity.id,
                attr: ProfileAttr::Courtyard,
                error,
            }),
        }
    }
    if open {
        warn_open_profiles(
            sketch,
            solve,
            ProfileAttr::Courtyard,
            |e| e.courtyard.is_some(),
            warnings,
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_sketch::attr::CourtyardAttr;
    use signex_sketch::entity::Entity;
    use signex_sketch::id::SketchEntityId;
    use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
    use signex_sketch::solver::Solver;
    use signex_sketch::solver::residual::ResolvedParams;

    fn solve(sketch: &SketchData) -> FullSolveOutput {
        Solver::default()
            .solve(sketch, &ResolvedParams::new())
            .unwrap()
    }

    /// Build a 1×1 mm rectangle of 4 Lines and tag the first Line with
    /// CourtyardAttr. Returns the sketch + the seed Line ID.
    fn rectangle_with_courtyard() -> (SketchData, SketchEntityId) {
        let plane = PlaneId::new();
        let mut data = SketchData::default();
        data.planes.push(Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        });
        let p1 = SketchEntityId::new();
        let p2 = SketchEntityId::new();
        let p3 = SketchEntityId::new();
        let p4 = SketchEntityId::new();
        data.entities
            .push(Entity::new(p1, plane, EntityKind::Point { x: 0.0, y: 0.0 }));
        data.entities
            .push(Entity::new(p2, plane, EntityKind::Point { x: 1.0, y: 0.0 }));
        data.entities
            .push(Entity::new(p3, plane, EntityKind::Point { x: 1.0, y: 1.0 }));
        data.entities
            .push(Entity::new(p4, plane, EntityKind::Point { x: 0.0, y: 1.0 }));
        let l1 = SketchEntityId::new();
        let mut line1 = Entity::new(l1, plane, EntityKind::Line { start: p1, end: p2 });
        line1.courtyard = Some(CourtyardAttr {});
        data.entities.push(line1);
        let l2 = SketchEntityId::new();
        let l3 = SketchEntityId::new();
        let l4 = SketchEntityId::new();
        data.entities.push(Entity::new(
            l2,
            plane,
            EntityKind::Line { start: p2, end: p3 },
        ));
        data.entities.push(Entity::new(
            l3,
            plane,
            EntityKind::Line { start: p3, end: p4 },
        ));
        data.entities.push(Entity::new(
            l4,
            plane,
            EntityKind::Line { start: p4, end: p1 },
        ));
        (data, l1)
    }

    #[test]
    fn bake_courtyard_rectangle() {
        let (data, _l1) = rectangle_with_courtyard();
        let solved = solve(&data);
        let mut courtyard = Polygon::default();
        let mut warnings = Vec::new();
        bake_courtyard(&data, &solved, &mut courtyard, &mut warnings).unwrap();
        assert_eq!(courtyard.points.len(), 4);
        assert!(
            warnings.is_empty(),
            "rectangle should bake without warnings, got {warnings:?}"
        );
    }

    #[test]
    fn tagging_every_edge_is_one_courtyard_without_warnings() {
        let (mut data, _l1) = rectangle_with_courtyard();
        for e in data
            .entities
            .iter_mut()
            .filter(|e| matches!(e.kind, EntityKind::Line { .. }))
        {
            e.courtyard = Some(CourtyardAttr {});
        }
        let solved = solve(&data);
        let mut courtyard = Polygon::default();
        let mut warnings = Vec::new();
        bake_courtyard(&data, &solved, &mut courtyard, &mut warnings).unwrap();
        assert_eq!(courtyard.points.len(), 4);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn a_branching_courtyard_warns_once_not_once_per_tagged_edge() {
        let (mut data, _l1) = rectangle_with_courtyard();
        for e in data
            .entities
            .iter_mut()
            .filter(|e| matches!(e.kind, EntityKind::Line { .. }))
        {
            e.courtyard = Some(CourtyardAttr {});
        }
        // A stray edge at the third corner makes every seed fork there.
        let plane = data.planes[0].id;
        let corner = match data.entities[2].kind {
            EntityKind::Point { .. } => data.entities[2].id,
            _ => unreachable!(),
        };
        let tail = SketchEntityId::new();
        data.entities.push(Entity::new(
            tail,
            plane,
            EntityKind::Point { x: 2.0, y: 2.0 },
        ));
        data.entities.push(Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line {
                start: corner,
                end: tail,
            },
        ));

        let solved = solve(&data);
        let mut courtyard = Polygon::default();
        let mut warnings = Vec::new();
        bake_courtyard(&data, &solved, &mut courtyard, &mut warnings).unwrap();

        assert_eq!(
            warnings
                .iter()
                .filter(|w| matches!(w, BakeWarning::ProfileBranches { .. }))
                .count(),
            1,
            "{warnings:?}"
        );
    }

    #[test]
    fn bake_courtyard_second_loop_warns_once() {
        // A second, separate loop with all four edges tagged: only the
        // first loop bakes, and the extra loop warns once, not per edge.
        let (mut data, _l1) = rectangle_with_courtyard();
        let plane = data.planes[0].id;
        let corners: Vec<SketchEntityId> = [(5.0, 5.0), (6.0, 5.0), (6.0, 6.0), (5.0, 6.0)]
            .into_iter()
            .map(|(x, y)| {
                let id = SketchEntityId::new();
                data.entities
                    .push(Entity::new(id, plane, EntityKind::Point { x, y }));
                id
            })
            .collect();
        for i in 0..4 {
            let mut line = Entity::new(
                SketchEntityId::new(),
                plane,
                EntityKind::Line {
                    start: corners[i],
                    end: corners[(i + 1) % 4],
                },
            );
            line.courtyard = Some(CourtyardAttr {});
            data.entities.push(line);
        }

        let solved = solve(&data);
        let mut courtyard = Polygon::default();
        let mut warnings = Vec::new();
        bake_courtyard(&data, &solved, &mut courtyard, &mut warnings).unwrap();

        assert_eq!(courtyard.points.len(), 4);
        assert_eq!(
            warnings
                .iter()
                .filter(|w| matches!(w, BakeWarning::CourtyardExtra { .. }))
                .count(),
            1,
            "{warnings:?}"
        );
    }

    #[test]
    fn bake_courtyard_open_chain_warns() {
        // Two-line open path tagged with CourtyardAttr.
        let plane = PlaneId::new();
        let mut data = SketchData::default();
        data.planes.push(Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        });
        let p1 = SketchEntityId::new();
        let p2 = SketchEntityId::new();
        let p3 = SketchEntityId::new();
        data.entities
            .push(Entity::new(p1, plane, EntityKind::Point { x: 0.0, y: 0.0 }));
        data.entities
            .push(Entity::new(p2, plane, EntityKind::Point { x: 1.0, y: 0.0 }));
        data.entities
            .push(Entity::new(p3, plane, EntityKind::Point { x: 2.0, y: 0.0 }));
        let mut l1 = Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line { start: p1, end: p2 },
        );
        l1.courtyard = Some(CourtyardAttr {});
        data.entities.push(l1);
        data.entities.push(Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line { start: p2, end: p3 },
        ));

        let solved = solve(&data);
        let mut courtyard = Polygon::default();
        let mut warnings = Vec::new();
        bake_courtyard(&data, &solved, &mut courtyard, &mut warnings).unwrap();

        assert!(courtyard.points.is_empty());
        assert!(
            warnings.iter().any(|w| matches!(
                w,
                BakeWarning::ProfileOpen {
                    attr: ProfileAttr::Courtyard,
                    ..
                }
            )),
            "expected open-chain warning, got {warnings:?}"
        );
    }

    #[test]
    fn bake_courtyard_construction_seed_skipped() {
        // The CourtyardAttr is on a construction line — walker won't
        // reach it (construction entities are excluded), but the
        // outer bake_courtyard's `if entity.construction continue`
        // also short-circuits.
        let (mut data, l1) = rectangle_with_courtyard();
        let l1_entity = data.entities.iter_mut().find(|e| e.id == l1).unwrap();
        l1_entity.construction = true;

        let solved = solve(&data);
        let mut courtyard = Polygon::default();
        let mut warnings = Vec::new();
        bake_courtyard(&data, &solved, &mut courtyard, &mut warnings).unwrap();

        assert!(
            courtyard.points.is_empty(),
            "construction-tagged seed must not bake"
        );
        assert!(warnings.is_empty(), "construction skip is silent");
    }

    #[test]
    fn an_extra_open_courtyard_chain_warns_with_its_real_reason() {
        let (mut data, _l1) = rectangle_with_courtyard();
        let plane = data.planes[0].id;
        let pts: Vec<SketchEntityId> = [(5.0, 5.0), (6.0, 5.0), (7.0, 5.0)]
            .into_iter()
            .map(|(x, y)| {
                let id = SketchEntityId::new();
                data.entities
                    .push(Entity::new(id, plane, EntityKind::Point { x, y }));
                id
            })
            .collect();
        let mut line = Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line {
                start: pts[0],
                end: pts[1],
            },
        );
        line.courtyard = Some(CourtyardAttr {});
        data.entities.push(line);
        data.entities.push(Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line {
                start: pts[1],
                end: pts[2],
            },
        ));
        let solved = solve(&data);
        let mut courtyard = Polygon::default();
        let mut warnings = Vec::new();
        bake_courtyard(&data, &solved, &mut courtyard, &mut warnings).unwrap();
        assert_eq!(courtyard.points.len(), 4);
        assert!(
            warnings.iter().any(|w| matches!(
                w,
                BakeWarning::ProfileOpen {
                    attr: ProfileAttr::Courtyard,
                    ..
                }
            )),
            "{warnings:?}"
        );
        assert!(
            !warnings
                .iter()
                .any(|w| matches!(w, BakeWarning::CourtyardExtra { .. })),
            "{warnings:?}"
        );
    }
}
