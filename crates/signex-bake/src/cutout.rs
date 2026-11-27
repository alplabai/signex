//! Board cutout bake — turns BoardCutoutAttr-tagged closed profiles
//! into `Footprint::cutouts: Vec<FpCutout>` records.
//!
//! v0.14.1 records the polygon boundary; PCB outline subtraction
//! (the geometric op that combines cutouts with the board outline)
//! runs at PCB gerber-export time and is out of scope here.
//!
//! v0.15 — `edge_radius_mm` (corner fillet radius) and `through`
//! (full-depth vs partial-depth) now propagate from
//! `BoardCutoutAttr` into `FpCutout`. The corner radius expression
//! is evaluated to mm via the parameter table; eval failure falls
//! back to `0.0` (sharp corner) with a warning.

use std::collections::HashMap;

use signex_library::primitive::footprint::{FpCutout, Polygon};
use signex_sketch::SketchError;
use signex_sketch::entity::EntityKind;
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::FullSolveOutput;

use crate::eval_util::{build_ctx, opt_eval_mm, pocket_depth_mm};
use crate::open_ends::warn_open_profiles;
use crate::profile::TraceError;
use crate::traced_loops::TracedLoops;

pub fn bake_cutouts(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    params_canonical: &HashMap<String, f64>,
    out: &mut Vec<FpCutout>,
    warnings: &mut Vec<String>,
) -> Result<(), SketchError> {
    let ctx = build_ctx(sketch, params_canonical);
    let mut open = false;
    let mut loops = TracedLoops::default();
    for entity in &sketch.entities {
        if entity.bake_skipped() {
            continue;
        }
        let attr = match entity.board_cutout.as_ref() {
            Some(a) => a,
            None => continue,
        };
        if !matches!(
            entity.kind,
            EntityKind::Line { .. } | EntityKind::Arc { .. }
        ) {
            warnings.push(format!(
                "entity {}: BoardCutoutAttr requires a Line or Arc seed (Circle seeds are not supported); skipping",
                entity.id
            ));
            continue;
        }
        let attribute = format!("{attr:?}");
        if loops.contains(&attribute, entity.id) {
            continue;
        }

        match loops.trace(&attribute, sketch, solve, entity.id) {
            Ok(vertices) => {
                // v0.15 — evaluate the corner-radius expression into
                // mm. Empty expression → 0 (sharp corner); an eval
                // failure skips the cutout with a warning, since a sharp
                // corner would silently change the board outline.
                let edge_radius_mm = match opt_eval_mm(&attr.edge_radius_expr, &ctx) {
                    Ok(Some(v)) => v,
                    Ok(None) => 0.0,
                    Err(e) => {
                        warnings.push(format!(
                            "entity {}: BoardCutoutAttr.edge_radius_expr failed to evaluate ({e}); cutout skipped",
                            entity.id
                        ));
                        continue;
                    }
                };
                // #2595 — a pocket carries its depth; one that cannot be
                // used is skipped like an unevaluable radius.
                let depth_mm = match pocket_depth_mm(attr, &ctx) {
                    Ok(depth) => depth,
                    Err(e) => {
                        warnings.push(format!(
                            "entity {}: BoardCutoutAttr.depth_expr is not a usable depth ({e}); cutout skipped",
                            entity.id
                        ));
                        continue;
                    }
                };
                out.push(FpCutout {
                    boundary: Polygon::new(vertices),
                    edge_radius_mm,
                    through: attr.through,
                    depth_mm,
                    side: attr.side,
                });
            }
            Err(TraceError::OpenChain) => open = true,
            Err(TraceError::Branching) => warnings.push(format!(
                "entity {}: BoardCutoutAttr profile branches at a vertex; skipping",
                entity.id
            )),
            Err(other) => warnings.push(format!(
                "entity {}: BoardCutoutAttr trace failed ({other:?}); skipping",
                entity.id
            )),
        }
    }
    if open {
        warn_open_profiles(
            sketch,
            solve,
            "Cutout",
            |e| e.board_cutout.is_some(),
            warnings,
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_sketch::attr::BoardCutoutAttr;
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

    fn rectangle_with_cutout(attr: BoardCutoutAttr) -> SketchData {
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
            .push(Entity::new(p2, plane, EntityKind::Point { x: 3.0, y: 0.0 }));
        data.entities
            .push(Entity::new(p3, plane, EntityKind::Point { x: 3.0, y: 3.0 }));
        data.entities
            .push(Entity::new(p4, plane, EntityKind::Point { x: 0.0, y: 3.0 }));
        let mut l1 = Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line { start: p1, end: p2 },
        );
        l1.board_cutout = Some(attr);
        data.entities.push(l1);
        data.entities.push(Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line { start: p2, end: p3 },
        ));
        data.entities.push(Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line { start: p3, end: p4 },
        ));
        data.entities.push(Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line { start: p4, end: p1 },
        ));
        data
    }

    #[test]
    fn bake_cutout_simple() {
        let data = rectangle_with_cutout(BoardCutoutAttr {
            edge_radius_expr: None,
            through: true,
            ..BoardCutoutAttr::default()
        });
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_cutouts(&data, &solved, &HashMap::new(), &mut out, &mut warnings).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].boundary.points.len(), 4);
        assert_eq!(out[0].edge_radius_mm, 0.0);
        assert!(out[0].through);
        assert!(
            warnings.is_empty(),
            "default cutout should bake without warnings, got {warnings:?}"
        );
    }

    #[test]
    fn a_bare_number_edge_radius_is_read_as_millimetres() {
        // The Edge radius field takes free text; "0.5" must not drop the
        // cutout from the footprint (#1440 review).
        let data = rectangle_with_cutout(BoardCutoutAttr {
            edge_radius_expr: Some("0.5".into()),
            through: true,
            ..BoardCutoutAttr::default()
        });
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_cutouts(&data, &solved, &HashMap::new(), &mut out, &mut warnings).unwrap();
        assert_eq!(out.len(), 1, "{warnings:?}");
        assert!((out[0].edge_radius_mm - 0.5).abs() < 1e-9);
    }

    #[test]
    fn bake_cutout_edge_radius_evaluated() {
        let data = rectangle_with_cutout(BoardCutoutAttr {
            edge_radius_expr: Some("1mm".into()),
            through: true,
            ..BoardCutoutAttr::default()
        });
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_cutouts(&data, &solved, &HashMap::new(), &mut out, &mut warnings).unwrap();
        assert_eq!(out.len(), 1);
        assert!((out[0].edge_radius_mm - 1.0).abs() < 1e-9);
        assert!(
            warnings.is_empty(),
            "v0.15 — edge_radius is now baked, no warning expected; got {warnings:?}"
        );
    }

    #[test]
    fn bake_cutout_partial_depth_baked() {
        let data = rectangle_with_cutout(BoardCutoutAttr {
            edge_radius_expr: None,
            through: false,
            ..BoardCutoutAttr::default()
        });
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_cutouts(&data, &solved, &HashMap::new(), &mut out, &mut warnings).unwrap();
        assert_eq!(out.len(), 1);
        assert!(!out[0].through, "v0.15 — partial-depth flag now propagates");
        assert!(warnings.is_empty());
    }

    fn bake(attr: BoardCutoutAttr) -> (Vec<FpCutout>, Vec<String>) {
        let data = rectangle_with_cutout(attr);
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_cutouts(&data, &solved, &HashMap::new(), &mut out, &mut warnings).unwrap();
        (out, warnings)
    }

    #[test]
    fn a_pocket_carries_its_depth_and_side() {
        use signex_sketch::attr::PocketSide;
        let (out, warnings) = bake(BoardCutoutAttr {
            through: false,
            depth_expr: Some("0.8mm".into()),
            side: PocketSide::Bottom,
            ..BoardCutoutAttr::default()
        });
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].depth_mm, Some(0.8));
        assert_eq!(out[0].side, PocketSide::Bottom);
        assert!(!out[0].through);
    }

    #[test]
    fn a_through_cutout_bakes_no_depth_even_with_one_written() {
        let (out, warnings) = bake(BoardCutoutAttr {
            through: true,
            depth_expr: Some("0.8mm".into()),
            ..BoardCutoutAttr::default()
        });
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(out[0].depth_mm, None);
    }

    #[test]
    fn a_pocket_with_an_unusable_depth_is_skipped_with_a_warning() {
        for depth in ["0mm", "-1mm", "= no_such_param"] {
            let (out, warnings) = bake(BoardCutoutAttr {
                through: false,
                depth_expr: Some(depth.into()),
                ..BoardCutoutAttr::default()
            });
            assert!(out.is_empty(), "{depth}: {out:?}");
            assert!(
                warnings
                    .iter()
                    .any(|w| w.contains("depth_expr") && w.contains("skipped")),
                "{depth}: {warnings:?}"
            );
        }
    }

    #[test]
    fn tagging_every_edge_bakes_the_loop_once() {
        let attr = BoardCutoutAttr {
            edge_radius_expr: None,
            through: true,
            ..BoardCutoutAttr::default()
        };
        let mut data = rectangle_with_cutout(attr.clone());
        for e in data
            .entities
            .iter_mut()
            .filter(|e| matches!(e.kind, EntityKind::Line { .. }))
        {
            e.board_cutout = Some(attr.clone());
        }
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_cutouts(&data, &solved, &HashMap::new(), &mut out, &mut warnings).unwrap();
        assert_eq!(out.len(), 1);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn one_loop_tagged_with_two_attributes_bakes_once_per_attribute() {
        let through = BoardCutoutAttr {
            edge_radius_expr: None,
            through: true,
            ..BoardCutoutAttr::default()
        };
        let partial = BoardCutoutAttr {
            edge_radius_expr: None,
            through: false,
            ..BoardCutoutAttr::default()
        };
        let mut data = rectangle_with_cutout(through);
        let third = data
            .entities
            .iter_mut()
            .filter(|e| matches!(e.kind, EntityKind::Line { .. }))
            .nth(2)
            .unwrap();
        third.board_cutout = Some(partial);
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_cutouts(&data, &solved, &HashMap::new(), &mut out, &mut warnings).unwrap();
        let mut through_flags: Vec<bool> = out.iter().map(|c| c.through).collect();
        through_flags.sort();
        assert_eq!(through_flags, vec![false, true]);
    }

    #[test]
    fn a_cutout_with_an_unevaluable_radius_is_skipped_not_baked_sharp() {
        let data = rectangle_with_cutout(BoardCutoutAttr {
            edge_radius_expr: Some("= no_such_param".into()),
            through: true,
            ..BoardCutoutAttr::default()
        });
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_cutouts(&data, &solved, &HashMap::new(), &mut out, &mut warnings).unwrap();
        assert!(out.is_empty(), "{out:?}");
        assert!(
            warnings
                .iter()
                .any(|w| w.contains("edge_radius_expr") && w.contains("skipped")),
            "{warnings:?}"
        );
    }
}
