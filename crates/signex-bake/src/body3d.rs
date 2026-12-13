//! 3D-extrude bake — closed profile on a `PlaneKind::BodyTop` plane
//! becomes the `body_3d.outline` polygon (driving the procedural 3D
//! render with the actual body shape rather than the default fab
//! outline convex hull).
//!
//! Phase B / Stage 5 of the v0.14.1 sketch-mode plan. Per the v3
//! library schema:
//! ```text
//! struct Body3D {
//!     shape: BodyShape,           // Extrude / Dome / Cylinder / ...
//!     height_mm: f32,
//!     offset_z_mm: f32,           // <-- bake sets from plane's offset_z_expr
//!     outline: Option<Polygon>,   // <-- bake sets from closed profile
//!     ...
//! }
//! ```
//!
//! v0.14.1 scope:
//! - Find the first `PlaneKind::BodyTop` plane.
//! - Trace every non-construction Line / Arc on that plane; the first
//!   closed profile bakes and the others warn.
//! - Set `body_3d.outline = Some(Polygon)` and
//!   `body_3d.offset_z_mm = eval(plane.offset_z_expr)`.
//! - `height_mm` stays at whatever the caller had pre-set (Body3D
//!   defaults to 1.0 mm; user-edited values are preserved).
//! - Multiple BodyTop planes / multiple closed profiles per plane:
//!   first wins; subsequent emit warnings. Each kind of chain that does
//!   not close (open, branching) warns once that it is ignored.

use std::collections::HashMap;

use signex_library::primitive::footprint::{Body3D, Polygon};
use signex_sketch::SketchError;
use signex_sketch::baked_kinds::BakedKind;
use signex_sketch::entity::EntityKind;
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{PlaneId, PlaneKind};
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::FullSolveOutput;

use crate::eval_util::{eval_mm, solved_ctx};
use crate::profile::TraceError;
use crate::traced_loops::TracedLoops;
use crate::warning::BakeWarning;

/// Bake the first closed BodyTop profile into `body_3d`. `Ok(true)` when it
/// set the outline. Otherwise the outline is left alone: the caller clears
/// one the sketch set before ([`BakedKind::BodyOutline`]).
pub fn bake_body3d(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    params_canonical: &HashMap<String, f64>,
    body_3d: &mut Body3D,
    warnings: &mut Vec<BakeWarning>,
) -> Result<bool, SketchError> {
    let body_top_planes: Vec<&signex_sketch::plane::Plane> = sketch
        .planes
        .iter()
        .filter(|p| matches!(p.kind, PlaneKind::BodyTop { .. }))
        .collect();
    if body_top_planes.is_empty() {
        return Ok(false); // no BodyTop plane → nothing to bake
    }
    if body_top_planes.len() > 1 {
        warnings.push(BakeWarning::BodyTopPlanes {
            count: body_top_planes.len(),
        });
    }
    let body_plane = body_top_planes[0];
    let plane_id = body_plane.id;
    let offset_z_expr = match &body_plane.kind {
        PlaneKind::BodyTop { offset_z_expr } => offset_z_expr.clone(),
        _ => unreachable!("filtered to BodyTop above"),
    };

    // Every edge on the plane seeds a trace: the first closed profile bakes,
    // the others warn, and so does each kind of chain that does not close.
    let mut loops = TracedLoops::default();
    let mut outline = None;
    let mut extra = 0;
    let mut errors: Vec<TraceError> = Vec::new();
    for seed in edges_on_plane(sketch, plane_id) {
        if loops.contains("", seed) {
            continue;
        }
        match loops.trace("", sketch, solve, seed) {
            Ok(vertices) if outline.is_none() => outline = Some(vertices),
            Ok(_) => extra += 1,
            Err(error) => {
                let kind = std::mem::discriminant(&error);
                if !errors.iter().any(|e| std::mem::discriminant(e) == kind) {
                    errors.push(error);
                }
            }
        }
    }
    let ignored = |errors: Vec<TraceError>| {
        errors
            .into_iter()
            .map(|error| BakeWarning::BodyChainIgnored { error })
    };
    let Some(vertices) = outline else {
        if sketch.was_baked(BakedKind::BodyOutline) {
            // The caller clears the outline the sketch set, so no warning
            // may say it is kept.
            warnings.extend(ignored(errors));
            return Ok(false);
        }
        match errors.into_iter().next() {
            // BodyTop plane exists but no edges on it.
            None => {}
            Some(TraceError::OpenChain) => warnings.push(BakeWarning::BodyProfileOpen),
            Some(TraceError::Branching) => warnings.push(BakeWarning::BodyProfileBranches),
            Some(error) => warnings.push(BakeWarning::BodyTraceFailed { error }),
        }
        return Ok(false);
    };
    if extra > 0 {
        warnings.push(BakeWarning::BodyProfileExtra { count: extra });
    }
    warnings.extend(ignored(errors));

    body_3d.outline = Some(Polygon::new(vertices));
    // Evaluate offset_z_expr to mm; on failure, leave whatever
    // the caller had set and warn.
    let ctx = solved_ctx(solve, params_canonical);
    match eval_mm(&offset_z_expr, &ctx) {
        Ok(z_mm) => {
            // MD-9: guard against NaN / Inf / overflow before
            // narrowing to f32. A typo like `=1e40mm` would
            // otherwise produce ±Inf with no warning.
            if !z_mm.is_finite() {
                warnings.push(BakeWarning::BodyOffsetNotFinite {
                    expr: offset_z_expr,
                    value: z_mm,
                    kept: body_3d.offset_z_mm,
                });
            } else if z_mm.abs() > f32::MAX as f64 {
                warnings.push(BakeWarning::BodyOffsetOutOfRange {
                    expr: offset_z_expr,
                    value: z_mm,
                    kept: body_3d.offset_z_mm,
                });
            } else {
                body_3d.offset_z_mm = z_mm as f32;
            }
        }
        Err(detail) => warnings.push(BakeWarning::BodyOffsetFailed {
            expr: offset_z_expr,
            detail,
            kept: body_3d.offset_z_mm,
        }),
    }
    Ok(true)
}

/// The baking Lines and Arcs on `plane_id`, in sketch order.
fn edges_on_plane(
    sketch: &SketchData,
    plane_id: PlaneId,
) -> impl Iterator<Item = SketchEntityId> + '_ {
    sketch
        .entities
        .iter()
        .filter(move |e| {
            e.plane == plane_id
                && !e.bake_skipped()
                && matches!(e.kind, EntityKind::Line { .. } | EntityKind::Arc { .. })
        })
        .map(|e| e.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_library::primitive::footprint::Body3D;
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

    fn sketch_with_body_top_rectangle(offset_z_expr: &str) -> SketchData {
        let board = PlaneId::new();
        let body = PlaneId::new();
        let mut data = SketchData::default();
        data.planes.push(Plane {
            id: board,
            kind: PlaneKind::BoardTop,
        });
        data.planes.push(Plane {
            id: body,
            kind: PlaneKind::BodyTop {
                offset_z_expr: offset_z_expr.into(),
            },
        });

        let p1 = SketchEntityId::new();
        let p2 = SketchEntityId::new();
        let p3 = SketchEntityId::new();
        let p4 = SketchEntityId::new();
        data.entities.push(Entity::new(
            p1,
            body,
            EntityKind::Point { x: -1.0, y: -1.0 },
        ));
        data.entities
            .push(Entity::new(p2, body, EntityKind::Point { x: 1.0, y: -1.0 }));
        data.entities
            .push(Entity::new(p3, body, EntityKind::Point { x: 1.0, y: 1.0 }));
        data.entities
            .push(Entity::new(p4, body, EntityKind::Point { x: -1.0, y: 1.0 }));
        data.entities.push(Entity::new(
            SketchEntityId::new(),
            body,
            EntityKind::Line { start: p1, end: p2 },
        ));
        data.entities.push(Entity::new(
            SketchEntityId::new(),
            body,
            EntityKind::Line { start: p2, end: p3 },
        ));
        data.entities.push(Entity::new(
            SketchEntityId::new(),
            body,
            EntityKind::Line { start: p3, end: p4 },
        ));
        data.entities.push(Entity::new(
            SketchEntityId::new(),
            body,
            EntityKind::Line { start: p4, end: p1 },
        ));
        data
    }

    #[test]
    fn bake_body3d_no_body_top_plane_is_noop() {
        let mut data = SketchData::default();
        data.planes.push(Plane {
            id: PlaneId::new(),
            kind: PlaneKind::BoardTop,
        });
        let solved = solve(&data);
        let mut body = Body3D::default();
        let original = body.clone();
        let mut warnings = Vec::new();
        bake_body3d(&data, &solved, &HashMap::new(), &mut body, &mut warnings).unwrap();
        assert_eq!(body, original, "no BodyTop plane → body_3d unchanged");
        assert!(warnings.is_empty());
    }

    #[test]
    fn bake_body3d_rectangle_outline() {
        let data = sketch_with_body_top_rectangle("0.5mm");
        let solved = solve(&data);
        let mut body = Body3D::default();
        let mut warnings = Vec::new();
        bake_body3d(&data, &solved, &HashMap::new(), &mut body, &mut warnings).unwrap();
        let outline = body.outline.as_ref().expect("outline baked");
        assert_eq!(outline.points.len(), 4);
        assert!((body.offset_z_mm - 0.5).abs() < 1e-6);
    }

    #[test]
    fn bake_body3d_offset_z_eval_failure_keeps_prior() {
        // BodyTop with a deliberately broken expression — outline still
        // bakes, offset_z stays at the prior value.
        let data = sketch_with_body_top_rectangle("(((bad");
        let solved = solve(&data);
        let mut body = Body3D {
            offset_z_mm: 7.5, // sentinel
            ..Body3D::default()
        };
        let mut warnings = Vec::new();
        bake_body3d(&data, &solved, &HashMap::new(), &mut body, &mut warnings).unwrap();
        assert!(body.outline.is_some(), "outline should still bake");
        assert_eq!(body.offset_z_mm, 7.5, "offset_z stays put when expr fails");
        assert!(
            warnings.iter().any(|w| matches!(
                w,
                BakeWarning::BodyOffsetFailed { expr, kept, .. }
                    if expr == "(((bad" && *kept == 7.5
            )),
            "expected offset_z parse warning, got {warnings:?}"
        );
    }

    /// A closed square on `plane`, corners `(x0, y0)` and `(x0 + 1, y0 + 1)`.
    fn push_square(data: &mut SketchData, plane: PlaneId, x0: f64, y0: f64) {
        let corners: Vec<SketchEntityId> = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
            .into_iter()
            .map(|(dx, dy)| {
                let id = SketchEntityId::new();
                data.entities.push(Entity::new(
                    id,
                    plane,
                    EntityKind::Point {
                        x: x0 + dx,
                        y: y0 + dy,
                    },
                ));
                id
            })
            .collect();
        for i in 0..4 {
            data.entities.push(Entity::new(
                SketchEntityId::new(),
                plane,
                EntityKind::Line {
                    start: corners[i],
                    end: corners[(i + 1) % 4],
                },
            ));
        }
    }

    #[test]
    fn a_stray_open_edge_first_does_not_hide_the_closed_profile() {
        let mut data = sketch_with_body_top_rectangle("0.5mm");
        let body = data.planes[1].id;
        let (a, b) = (SketchEntityId::new(), SketchEntityId::new());
        data.entities.insert(
            0,
            Entity::new(
                SketchEntityId::new(),
                body,
                EntityKind::Line { start: a, end: b },
            ),
        );
        data.entities.insert(
            0,
            Entity::new(a, body, EntityKind::Point { x: 5.0, y: 5.0 }),
        );
        data.entities.insert(
            0,
            Entity::new(b, body, EntityKind::Point { x: 6.0, y: 5.0 }),
        );
        let solved = solve(&data);
        let mut body3d = Body3D::default();
        let mut warnings = Vec::new();
        bake_body3d(&data, &solved, &HashMap::new(), &mut body3d, &mut warnings).unwrap();
        let outline = body3d.outline.as_ref().expect("the square still bakes");
        assert_eq!(outline.points.len(), 4);
        assert_eq!(
            warnings.len(),
            1,
            "the open edge was dropped without a warning: {warnings:?}"
        );
        assert_eq!(
            warnings,
            vec![BakeWarning::BodyChainIgnored {
                error: TraceError::OpenChain
            }]
        );
    }

    /// A Y of three edges meeting at `(cx, cy)`.
    fn push_y(data: &mut SketchData, plane: PlaneId, cx: f64, cy: f64) {
        let centre = SketchEntityId::new();
        data.entities.push(Entity::new(
            centre,
            plane,
            EntityKind::Point { x: cx, y: cy },
        ));
        for (dx, dy) in [(-1.0, 1.0), (1.0, 1.0), (0.0, -1.0)] {
            let tip = SketchEntityId::new();
            data.entities.push(Entity::new(
                tip,
                plane,
                EntityKind::Point {
                    x: cx + dx,
                    y: cy + dy,
                },
            ));
            data.entities.push(Entity::new(
                SketchEntityId::new(),
                plane,
                EntityKind::Line {
                    start: centre,
                    end: tip,
                },
            ));
        }
    }

    #[test]
    fn a_branching_chain_beside_the_closed_profile_warns() {
        let mut data = sketch_with_body_top_rectangle("0.5mm");
        let body = data.planes[1].id;
        push_y(&mut data, body, 10.0, 10.0);
        let solved = solve(&data);
        let mut body3d = Body3D::default();
        let mut warnings = Vec::new();
        bake_body3d(&data, &solved, &HashMap::new(), &mut body3d, &mut warnings).unwrap();
        assert!(body3d.outline.is_some(), "the square still bakes");
        assert!(
            warnings.contains(&BakeWarning::BodyChainIgnored {
                error: TraceError::Branching
            }),
            "{warnings:?}"
        );
    }

    /// Once the sketch set the outline, a profile that opens clears it (the
    /// caller does), so the warning must not claim the outline is kept.
    #[test]
    fn an_open_profile_after_a_baked_one_does_not_claim_the_outline_is_kept() {
        let mut data = sketch_with_body_top_rectangle("0.5mm");
        let last_edge = data.entities.len() - 1;
        data.entities.remove(last_edge);
        data.record_baked(BakedKind::BodyOutline, true);
        let solved = solve(&data);
        let mut body3d = Body3D::default();
        let mut warnings = Vec::new();
        let baked =
            bake_body3d(&data, &solved, &HashMap::new(), &mut body3d, &mut warnings).unwrap();
        assert!(!baked);
        assert_eq!(
            warnings,
            vec![BakeWarning::BodyChainIgnored {
                error: TraceError::OpenChain
            }]
        );
    }

    #[test]
    fn extra_closed_body_profiles_warn() {
        let mut data = sketch_with_body_top_rectangle("0.5mm");
        let body = data.planes[1].id;
        push_square(&mut data, body, 5.0, 5.0);
        push_square(&mut data, body, 10.0, 5.0);
        let solved = solve(&data);
        let mut body3d = Body3D::default();
        let mut warnings = Vec::new();
        bake_body3d(&data, &solved, &HashMap::new(), &mut body3d, &mut warnings).unwrap();
        let outline = body3d.outline.as_ref().expect("the first profile bakes");
        assert!(
            outline.points.iter().all(|p| p[0].abs() <= 1.0),
            "{outline:?}"
        );
        assert_eq!(warnings, vec![BakeWarning::BodyProfileExtra { count: 2 }]);
    }

    #[test]
    fn bake_body3d_no_edges_on_plane_is_noop() {
        // BodyTop plane exists but has no Lines/Arcs on it.
        let board = PlaneId::new();
        let body = PlaneId::new();
        let mut data = SketchData::default();
        data.planes.push(Plane {
            id: board,
            kind: PlaneKind::BoardTop,
        });
        data.planes.push(Plane {
            id: body,
            kind: PlaneKind::BodyTop {
                offset_z_expr: "0.5mm".into(),
            },
        });
        let solved = solve(&data);
        let mut body3d = Body3D::default();
        let original = body3d.clone();
        let mut warnings = Vec::new();
        bake_body3d(&data, &solved, &HashMap::new(), &mut body3d, &mut warnings).unwrap();
        assert_eq!(body3d, original);
    }
}
