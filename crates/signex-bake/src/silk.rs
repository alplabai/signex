//! Silkscreen bake — turns SilkAttr-tagged sketch entities into
//! `FpGraphic` Line / Arc / Circle entries on the matching layer
//! (`F.SilkS` / `B.SilkS` typically).
//!
//! Phase B / Stage 3 of the v0.14 sketch-mode plan. Unlike courtyard /
//! mask / pour bakes, silk does NOT require closed-profile tracing —
//! each Line / Arc / Circle entity tagged with [`SilkAttr`] emits one
//! `FpGraphic` directly. Open paths are valid silkscreen geometry
//! (e.g. component outline reference marks).
//!
//! v0.14 scope:
//! - `EntityKind::Line` → `FpGraphicKind::Line { from, to }`
//! - `EntityKind::Arc`  → `FpGraphicKind::Arc { center, radius,
//!     start_deg, end_deg }`
//! - `EntityKind::Circle` → `FpGraphicKind::Circle { center, radius }`
//! - `EntityKind::Point` carrying a SilkAttr emits no graphic and
//!   triggers a warning (a Point is not a renderable silk primitive).
//! - Construction entities are skipped silently.
//! - A pattern whose source is a silk entity (a circle, a line, an arc)
//!   repeats it: one graphic per instance, each marked with the source
//!   entity, as the source bakes alone (mockup row 191, #3244). Rules:
//!   `docs/FOOTPRINT_SKETCH.md`, "What a pattern repeats".
//!
//! Layer routing: SilkAttr.layer is used directly. `TopSilk` →
//! `silk_f`, `BottomSilk` → `silk_b`. Other layers (e.g. someone tags
//! a SilkAttr with TopAssembly) emit a warning and skip — silk
//! semantics only make sense on silk layers.
//!
//! Cleanroom: per-entity translation only; no third-party
//! footprint-generator source consulted.

use signex_library::primitive::footprint::{FpGraphic, FpGraphicKind};
use signex_sketch::SketchError;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::FullSolveOutput;
use signex_sketch::solver::state::point_xy;
use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};

use crate::array::{InstanceBudget, SourcePlace, source_places};
use crate::warning::BakeWarning;

/// Bake every SilkAttr-tagged non-construction entity into an
/// `FpGraphic` on `silk_f` or `silk_b`, marked with the entity it came
/// from (`sketch_entity`). Both Vecs are passed by mut-ref and appended
/// to; merging into a footprint is [`crate::silk_ownership`]'s job.
///
/// Returns `Ok(())` even when individual entities skip — those are
/// reported via the `warnings` Vec instead.
pub fn bake_silk(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    silk_f: &mut Vec<FpGraphic>,
    silk_b: &mut Vec<FpGraphic>,
    warnings: &mut Vec<BakeWarning>,
) -> Result<(), SketchError> {
    let params_ast = crate::params::params_ast(&solve.param_units, &solve.params);
    let budget = InstanceBudget::default();
    for entity in &sketch.entities {
        if entity.bake_skipped() {
            continue;
        }
        let attr = match entity.silk.as_ref() {
            Some(a) => a,
            None => continue,
        };

        let target = match attr.layer {
            PcbLayer::Technical(TechnicalLayer::SilkscreenTop) => &mut *silk_f,
            PcbLayer::Technical(TechnicalLayer::SilkscreenBottom) => &mut *silk_b,
            other => {
                warnings.push(BakeWarning::SilkNotASilkLayer {
                    entity: entity.id,
                    layer: other,
                });
                continue;
            }
        };

        if !entity.bakes_silk_on(attr.layer) {
            warnings.push(BakeWarning::SilkOnAPoint { entity: entity.id });
            continue;
        }

        match entity_to_graphic(entity, sketch, solve) {
            Ok(Some(g)) => {
                let copies = Repeat {
                    sketch,
                    solve,
                    params_ast: &params_ast,
                    budget: &budget,
                };
                target.extend(copies.of(entity, g));
            }
            Ok(None) => {}
            Err(point) => warnings.push(BakeWarning::SilkEndpointMissing {
                entity: entity.id,
                point,
            }),
        }
    }
    Ok(())
}

/// What the instances of a patterned silk entity are read from.
struct Repeat<'a> {
    sketch: &'a SketchData,
    solve: &'a FullSolveOutput,
    params_ast: &'a std::collections::BTreeMap<String, signex_expr::ExprNode>,
    budget: &'a InstanceBudget,
}

impl Repeat<'_> {
    /// `graphic`, baked from `entity`, at every place the patterns whose
    /// source is `entity` put it; `graphic` alone when no pattern repeats it
    /// or its pattern does not expand (the pattern bake warns why, and a
    /// pad source bakes alone then too).
    fn of(&self, entity: &Entity, graphic: FpGraphic) -> Vec<FpGraphic> {
        let shape = defining_points(&graphic.kind);
        match source_places(
            self.sketch,
            self.solve,
            self.params_ast,
            &[entity.id],
            &shape,
            self.budget,
        ) {
            Ok(Some(places)) => places.iter().map(|at| placed(&graphic, at)).collect(),
            Ok(None) | Err(_) => vec![graphic],
        }
    }
}

/// The points that place a silk graphic: a circle's centre, a line's ends,
/// an arc's centre and ends.
fn defining_points(kind: &FpGraphicKind) -> Vec<(f64, f64)> {
    match kind {
        FpGraphicKind::Line { from, to } => vec![(from[0], from[1]), (to[0], to[1])],
        FpGraphicKind::Circle { center, .. } => vec![(center[0], center[1])],
        FpGraphicKind::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        } => {
            let [s, e] = arc_ends(*center, *radius, *start_deg, *end_deg);
            vec![(center[0], center[1]), (s[0], s[1]), (e[0], e[1])]
        }
        FpGraphicKind::Rectangle { .. }
        | FpGraphicKind::Text { .. }
        | FpGraphicKind::Polygon { .. } => Vec::new(),
    }
}

/// The start and end points of an arc.
fn arc_ends(center: [f64; 2], radius: f64, start_deg: f64, end_deg: f64) -> [[f64; 2]; 2] {
    let at = |deg: f64| {
        let (sin, cos) = deg.to_radians().sin_cos();
        [center[0] + radius * cos, center[1] + radius * sin]
    };
    [at(start_deg), at(end_deg)]
}

/// `graphic` at `place`. A reflected arc runs the other way round, so its
/// ends swap to keep the increasing-angle sweep.
fn placed(graphic: &FpGraphic, place: &SourcePlace) -> FpGraphic {
    let at = |p: [f64; 2]| {
        let (x, y) = place.apply((p[0], p[1]));
        [x, y]
    };
    let kind = match &graphic.kind {
        FpGraphicKind::Line { from, to } => FpGraphicKind::Line {
            from: at(*from),
            to: at(*to),
        },
        FpGraphicKind::Circle { center, radius } => FpGraphicKind::Circle {
            center: at(*center),
            radius: *radius,
        },
        FpGraphicKind::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        } => {
            let [s, e] = arc_ends(*center, *radius, *start_deg, *end_deg);
            let c = at(*center);
            let (mut s, mut e) = (at(s), at(e));
            if place.mirrors() {
                std::mem::swap(&mut s, &mut e);
            }
            let deg = |p: [f64; 2]| {
                (p[1] - c[1])
                    .atan2(p[0] - c[0])
                    .to_degrees()
                    .rem_euclid(360.0)
            };
            FpGraphicKind::Arc {
                center: c,
                radius: *radius,
                start_deg: deg(s),
                end_deg: deg(e),
            }
        }
        other => other.clone(),
    };
    FpGraphic {
        kind,
        ..graphic.clone()
    }
}

/// Translate a single edge entity to an `FpGraphic`. Returns
/// `Ok(None)` for non-edge entities (Points), `Err(point)` with the
/// endpoint whose position can't be resolved.
fn entity_to_graphic(
    entity: &Entity,
    sketch: &SketchData,
    solve: &FullSolveOutput,
) -> Result<Option<FpGraphic>, signex_sketch::id::SketchEntityId> {
    match entity.kind {
        EntityKind::Point { .. } => Ok(None),
        EntityKind::Line { start, end } => {
            let from = pos(sketch, solve, start)?;
            let to = pos(sketch, solve, end)?;
            Ok(Some(FpGraphic {
                kind: FpGraphicKind::Line { from, to },
                stroke_width: DEFAULT_SILK_STROKE_MM,
                filled: false,
                sketch_entity: Some(entity.id),
            }))
        }
        EntityKind::Circle { center, radius } => {
            let c = pos(sketch, solve, center)?;
            Ok(Some(FpGraphic {
                kind: FpGraphicKind::Circle { center: c, radius },
                stroke_width: DEFAULT_SILK_STROKE_MM,
                filled: false,
                sketch_entity: Some(entity.id),
            }))
        }
        EntityKind::Arc {
            center,
            start,
            end,
            sweep_ccw,
        } => {
            let c = pos(sketch, solve, center)?;
            let s = pos(sketch, solve, start)?;
            let e = pos(sketch, solve, end)?;
            let radius = ((s[0] - c[0]).powi(2) + (s[1] - c[1]).powi(2)).sqrt();
            let mut start_deg = (s[1] - c[1]).atan2(s[0] - c[0]).to_degrees();
            let mut end_deg = (e[1] - c[1]).atan2(e[0] - c[0]).to_degrees();
            if start_deg < 0.0 {
                start_deg += 360.0;
            }
            if end_deg < 0.0 {
                end_deg += 360.0;
            }
            // `FpGraphicKind::Arc` is always the CCW arc from `start_deg` to
            // `end_deg` (wrapping through 0 when start > end). A clockwise
            // arc from A to B is the CCW arc from B to A, so swap the
            // endpoints whenever the sketch arc is not CCW.
            if !sweep_ccw {
                std::mem::swap(&mut start_deg, &mut end_deg);
            }
            Ok(Some(FpGraphic {
                kind: FpGraphicKind::Arc {
                    center: c,
                    radius,
                    start_deg,
                    end_deg,
                },
                stroke_width: DEFAULT_SILK_STROKE_MM,
                filled: false,
                sketch_entity: Some(entity.id),
            }))
        }
    }
}

/// Default silkscreen stroke width — IPC-7351 says 0.15 mm is the
/// fab-grade lower bound; we use 0.12 mm as the Signex default
/// (matches the v1 fixtures' `stroke_width = 0.12`).
const DEFAULT_SILK_STROKE_MM: f64 = 0.12;

fn pos(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    id: signex_sketch::id::SketchEntityId,
) -> Result<[f64; 2], signex_sketch::id::SketchEntityId> {
    let (x, y) = point_xy(id, &solve.result.state, &solve.result.index, sketch).ok_or(id)?;
    Ok([x, y])
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_sketch::attr::SilkAttr;
    use signex_sketch::entity::Entity;
    use signex_sketch::id::SketchEntityId;
    use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
    use signex_sketch::solver::Solver;
    use signex_sketch::solver::residual::ResolvedParams;
    use signex_types::pcb_layer::CopperLayer;

    fn solve(sketch: &SketchData) -> FullSolveOutput {
        Solver::default()
            .solve(sketch, &ResolvedParams::new())
            .unwrap()
    }

    fn empty_sketch() -> (SketchData, PlaneId) {
        let plane = PlaneId::new();
        let mut data = SketchData::default();
        data.planes.push(Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        });
        (data, plane)
    }

    #[test]
    fn bake_silk_line_to_top_silk() {
        let (mut data, plane) = empty_sketch();
        let p1 = SketchEntityId::new();
        let p2 = SketchEntityId::new();
        data.entities
            .push(Entity::new(p1, plane, EntityKind::Point { x: 0.0, y: 0.0 }));
        data.entities
            .push(Entity::new(p2, plane, EntityKind::Point { x: 5.0, y: 0.0 }));
        let mut line = Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line { start: p1, end: p2 },
        );
        line.silk = Some(SilkAttr {
            layer: PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
        });
        data.entities.push(line);

        let solved = solve(&data);
        let mut silk_f = Vec::new();
        let mut silk_b = Vec::new();
        let mut warnings = Vec::new();
        bake_silk(&data, &solved, &mut silk_f, &mut silk_b, &mut warnings).unwrap();

        assert!(silk_b.is_empty());
        assert_eq!(silk_f.len(), 1);
        assert!(warnings.is_empty());
        match &silk_f[0].kind {
            FpGraphicKind::Line { from, to } => {
                assert_eq!(*from, [0.0, 0.0]);
                assert_eq!(*to, [5.0, 0.0]);
            }
            other => panic!("expected Line graphic, got {other:?}"),
        }
    }

    #[test]
    fn bake_silk_circle_to_bottom_silk() {
        let (mut data, plane) = empty_sketch();
        let pc = SketchEntityId::new();
        data.entities
            .push(Entity::new(pc, plane, EntityKind::Point { x: 1.0, y: 1.0 }));
        let mut circle = Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Circle {
                center: pc,
                radius: 0.5,
            },
        );
        circle.silk = Some(SilkAttr {
            layer: PcbLayer::Technical(TechnicalLayer::SilkscreenBottom),
        });
        data.entities.push(circle);

        let solved = solve(&data);
        let mut silk_f = Vec::new();
        let mut silk_b = Vec::new();
        let mut warnings = Vec::new();
        bake_silk(&data, &solved, &mut silk_f, &mut silk_b, &mut warnings).unwrap();

        assert!(silk_f.is_empty());
        assert_eq!(silk_b.len(), 1);
        assert!(matches!(silk_b[0].kind, FpGraphicKind::Circle { .. }));
    }

    #[test]
    fn bake_silk_construction_skipped() {
        let (mut data, plane) = empty_sketch();
        let p1 = SketchEntityId::new();
        let p2 = SketchEntityId::new();
        data.entities
            .push(Entity::new(p1, plane, EntityKind::Point { x: 0.0, y: 0.0 }));
        data.entities
            .push(Entity::new(p2, plane, EntityKind::Point { x: 1.0, y: 0.0 }));
        let mut line = Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line { start: p1, end: p2 },
        );
        line.silk = Some(SilkAttr {
            layer: PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
        });
        line.construction = true;
        data.entities.push(line);

        let solved = solve(&data);
        let mut silk_f = Vec::new();
        let mut silk_b = Vec::new();
        let mut warnings = Vec::new();
        bake_silk(&data, &solved, &mut silk_f, &mut silk_b, &mut warnings).unwrap();

        assert!(silk_f.is_empty(), "construction entity must not bake");
        assert!(warnings.is_empty(), "construction skip is silent");
    }

    #[test]
    fn bake_silk_wrong_layer_warns() {
        let (mut data, plane) = empty_sketch();
        let p1 = SketchEntityId::new();
        let p2 = SketchEntityId::new();
        data.entities
            .push(Entity::new(p1, plane, EntityKind::Point { x: 0.0, y: 0.0 }));
        data.entities
            .push(Entity::new(p2, plane, EntityKind::Point { x: 1.0, y: 0.0 }));
        let mut line = Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line { start: p1, end: p2 },
        );
        // Wrong: SilkAttr on a copper layer.
        line.silk = Some(SilkAttr {
            layer: PcbLayer::Copper(CopperLayer::Top),
        });
        data.entities.push(line);

        let solved = solve(&data);
        let mut silk_f = Vec::new();
        let mut silk_b = Vec::new();
        let mut warnings = Vec::new();
        bake_silk(&data, &solved, &mut silk_f, &mut silk_b, &mut warnings).unwrap();

        assert!(silk_f.is_empty());
        assert!(silk_b.is_empty());
        assert!(
            warnings.iter().any(|w| matches!(
                w,
                BakeWarning::SilkNotASilkLayer {
                    layer: PcbLayer::Copper(CopperLayer::Top),
                    ..
                }
            )),
            "expected wrong-layer warning, got {warnings:?}"
        );
    }

    fn arc_silk(sweep_ccw: bool, start_deg: f64, end_deg: f64) -> (f64, f64) {
        let (mut data, plane) = empty_sketch();
        let at = |deg: f64| [deg.to_radians().cos(), deg.to_radians().sin()];
        let ids = [(0.0, 0.0), at(start_deg).into(), at(end_deg).into()].map(|(x, y)| {
            let id = SketchEntityId::new();
            data.entities
                .push(Entity::new(id, plane, EntityKind::Point { x, y }));
            id
        });
        let mut arc = Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Arc {
                center: ids[0],
                start: ids[1],
                end: ids[2],
                sweep_ccw,
            },
        );
        arc.silk = Some(SilkAttr {
            layer: PcbLayer::Technical(TechnicalLayer::SilkscreenTop),
        });
        data.entities.push(arc);
        let solved = solve(&data);
        let (mut silk_f, mut silk_b, mut warnings) = (Vec::new(), Vec::new(), Vec::new());
        bake_silk(&data, &solved, &mut silk_f, &mut silk_b, &mut warnings).unwrap();
        match &silk_f[0].kind {
            FpGraphicKind::Arc {
                start_deg, end_deg, ..
            } => (*start_deg, *end_deg),
            other => panic!("expected Arc graphic, got {other:?}"),
        }
    }

    fn assert_deg(actual: (f64, f64), expected: (f64, f64)) {
        assert!(
            (actual.0 - expected.0).abs() < 1e-6 && (actual.1 - expected.1).abs() < 1e-6,
            "got {actual:?}, expected {expected:?}"
        );
    }

    #[test]
    fn bake_silk_cw_arc_is_the_ccw_arc_from_end_to_start() {
        // CW 10 -> 350 degrees crosses 0: the 20 degree arc 350 -> 10 (CCW).
        assert_deg(arc_silk(false, 10.0, 350.0), (350.0, 10.0));
        // CW 350 -> 10 degrees is the long way round: CCW 10 -> 350.
        // (Before the fix start > end was left alone, baking the 20 degree
        // complement.)
        assert_deg(arc_silk(false, 350.0, 10.0), (10.0, 350.0));
        // CCW arcs are unchanged.
        assert_deg(arc_silk(true, 350.0, 10.0), (350.0, 10.0));
    }
}
