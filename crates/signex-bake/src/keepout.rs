//! Keepout bake — turns KeepoutAttr-tagged closed profiles into
//! `Footprint::keepouts: Vec<FpKeepout>` records.
//!
//! Phase B / Stage 4 of the v0.14.1 sketch-mode plan. v0.14.1 records
//! the polygon boundary + layer + KeepoutForbid (mapped from the
//! sketch-side KeepoutKinds bitfield). DRC enforcement is a v0.15
//! consumer concern.
//!
//! Mapping `KeepoutKinds` (6 booleans) to `KeepoutForbid` (5
//! variants):
//! - More than one bit set → `KeepoutForbid::All`.
//! - Single bit:
//!   - `no_components` → `Pads`
//!   - `no_routing`    → `Tracks`
//!   - `no_vias`       → `Vias`
//!   - `no_copper`     → `Copper`
//!   - `no_pours`      → `Copper` (closest match in the current enum)
//!   - `no_drilling`   → `All` (no dedicated drill-only variant yet —
//!     the lib enum can grow one)
//! - No bits set → `KeepoutForbid::All` (defensive default — an
//!   untyped keepout zone forbids everything).

use signex_library::primitive::footprint::{FpKeepout, KeepoutForbid, Polygon};
use signex_sketch::SketchError;
use signex_sketch::attr::KeepoutKinds;
use signex_sketch::entity::EntityKind;
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::FullSolveOutput;

use crate::layer_label::layer_id;
use crate::open_ends::warn_open_profiles;
use crate::profile::TraceError;
use crate::traced_loops::TracedLoops;
use crate::warning::{BakeWarning, ProfileAttr};

pub fn bake_keepouts(
    sketch: &SketchData,
    solve: &FullSolveOutput,
    out: &mut Vec<FpKeepout>,
    warnings: &mut Vec<BakeWarning>,
) -> Result<(), SketchError> {
    let mut open = false;
    let mut loops = TracedLoops::default();
    for entity in &sketch.entities {
        if entity.bake_skipped() {
            continue;
        }
        let attr = match entity.keepout.as_ref() {
            Some(a) => a,
            None => continue,
        };
        if !matches!(
            entity.kind,
            EntityKind::Line { .. } | EntityKind::Arc { .. }
        ) {
            warnings.push(BakeWarning::SeedNotAnEdge {
                entity: entity.id,
                attr: ProfileAttr::Keepout,
            });
            continue;
        }
        let attribute = format!("{attr:?}");
        if loops.contains(&attribute, entity.id) {
            continue;
        }

        match loops.trace(&attribute, sketch, solve, entity.id) {
            Ok(vertices) => out.push(FpKeepout {
                boundary: Polygon::new(vertices),
                layer: layer_id(attr.layer),
                forbids: map_kinds(attr.kinds),
            }),
            Err(TraceError::OpenChain) => open = true,
            Err(TraceError::Branching) => warnings.push(BakeWarning::ProfileBranches {
                entity: entity.id,
                attr: ProfileAttr::Keepout,
            }),
            Err(error) => warnings.push(BakeWarning::TraceFailed {
                entity: entity.id,
                attr: ProfileAttr::Keepout,
                error,
            }),
        }
    }
    if open {
        warn_open_profiles(
            sketch,
            solve,
            ProfileAttr::Keepout,
            |e| e.keepout.is_some(),
            warnings,
        );
    }
    Ok(())
}

fn map_kinds(k: KeepoutKinds) -> KeepoutForbid {
    let active_count = [
        k.no_routing,
        k.no_components,
        k.no_copper,
        k.no_vias,
        k.no_drilling,
        k.no_pours,
    ]
    .iter()
    .filter(|b| **b)
    .count();
    if active_count == 0 || active_count > 1 {
        return KeepoutForbid::All;
    }
    if k.no_routing {
        KeepoutForbid::Tracks
    } else if k.no_components {
        KeepoutForbid::Pads
    } else if k.no_vias {
        KeepoutForbid::Vias
    } else if k.no_copper || k.no_pours {
        KeepoutForbid::Copper
    } else {
        KeepoutForbid::All
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_sketch::attr::KeepoutAttr;
    use signex_sketch::entity::Entity;
    use signex_sketch::id::SketchEntityId;
    use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
    use signex_sketch::solver::Solver;
    use signex_sketch::solver::residual::ResolvedParams;
    use signex_types::pcb_layer::{CopperLayer, PcbLayer};

    fn solve(sketch: &SketchData) -> FullSolveOutput {
        Solver::default()
            .solve(sketch, &ResolvedParams::new())
            .unwrap()
    }

    fn rectangle_with_keepout(attr: KeepoutAttr) -> SketchData {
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
            .push(Entity::new(p2, plane, EntityKind::Point { x: 5.0, y: 0.0 }));
        data.entities
            .push(Entity::new(p3, plane, EntityKind::Point { x: 5.0, y: 5.0 }));
        data.entities
            .push(Entity::new(p4, plane, EntityKind::Point { x: 0.0, y: 5.0 }));
        let mut l1 = Entity::new(
            SketchEntityId::new(),
            plane,
            EntityKind::Line { start: p1, end: p2 },
        );
        l1.keepout = Some(attr);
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
    fn bake_keepout_single_kind_routing_maps_to_tracks() {
        let kinds = KeepoutKinds {
            no_routing: true,
            ..KeepoutKinds::default()
        };
        let attr = KeepoutAttr {
            layer: PcbLayer::Copper(CopperLayer::Top),
            kinds,
        };
        let data = rectangle_with_keepout(attr);
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_keepouts(&data, &solved, &mut out, &mut warnings).unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].forbids, KeepoutForbid::Tracks);
        assert_eq!(out[0].layer.as_str(), "Top Layer");
        assert!(warnings.is_empty());
    }

    #[test]
    fn bake_keepout_multiple_kinds_maps_to_all() {
        let kinds = KeepoutKinds {
            no_routing: true,
            no_vias: true,
            ..KeepoutKinds::default()
        };
        let attr = KeepoutAttr {
            layer: PcbLayer::Copper(CopperLayer::Bottom),
            kinds,
        };
        let data = rectangle_with_keepout(attr);
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_keepouts(&data, &solved, &mut out, &mut warnings).unwrap();
        assert_eq!(out[0].forbids, KeepoutForbid::All);
    }

    #[test]
    fn bake_keepout_no_kinds_set_is_all() {
        let attr = KeepoutAttr {
            layer: PcbLayer::Copper(CopperLayer::Top),
            kinds: KeepoutKinds::default(),
        };
        let data = rectangle_with_keepout(attr);
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_keepouts(&data, &solved, &mut out, &mut warnings).unwrap();
        assert_eq!(out[0].forbids, KeepoutForbid::All);
    }

    #[test]
    fn bake_keepout_pours_maps_to_copper() {
        let kinds = KeepoutKinds {
            no_pours: true,
            ..KeepoutKinds::default()
        };
        let attr = KeepoutAttr {
            layer: PcbLayer::Copper(CopperLayer::Top),
            kinds,
        };
        let data = rectangle_with_keepout(attr);
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_keepouts(&data, &solved, &mut out, &mut warnings).unwrap();
        assert_eq!(out[0].forbids, KeepoutForbid::Copper);
    }

    #[test]
    fn tagging_every_edge_bakes_the_loop_once() {
        let attr = KeepoutAttr {
            layer: PcbLayer::Copper(CopperLayer::Top),
            kinds: KeepoutKinds::default(),
        };
        let mut data = rectangle_with_keepout(attr.clone());
        for e in data
            .entities
            .iter_mut()
            .filter(|e| matches!(e.kind, EntityKind::Line { .. }))
        {
            e.keepout = Some(attr.clone());
        }
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_keepouts(&data, &solved, &mut out, &mut warnings).unwrap();
        assert_eq!(out.len(), 1);
        assert!(warnings.is_empty(), "{warnings:?}");
    }

    #[test]
    fn one_loop_tagged_with_two_layers_bakes_once_per_layer() {
        let top = KeepoutAttr {
            layer: PcbLayer::Copper(CopperLayer::Top),
            kinds: KeepoutKinds::default(),
        };
        let bottom = KeepoutAttr {
            layer: PcbLayer::Copper(CopperLayer::Bottom),
            kinds: KeepoutKinds::default(),
        };
        let mut data = rectangle_with_keepout(top);
        let third = data
            .entities
            .iter_mut()
            .filter(|e| matches!(e.kind, EntityKind::Line { .. }))
            .nth(2)
            .unwrap();
        third.keepout = Some(bottom);
        let solved = solve(&data);
        let mut out = Vec::new();
        let mut warnings = Vec::new();
        bake_keepouts(&data, &solved, &mut out, &mut warnings).unwrap();
        let mut layers: Vec<&str> = out.iter().map(|o| o.layer.as_str()).collect();
        layers.sort();
        assert_eq!(layers, vec!["Bottom Layer", "Top Layer"]);
    }
}
