//! Per-bake record of which edges already belong to a traced closed profile.
//!
//! A user normally tags every edge of a loop (a rectangle's four sides) with
//! the same attribute. Tracing from each tagged edge would bake the same loop
//! once per edge; a bake pass keeps one [`TracedLoops`] and skips seeds whose
//! loop it already emitted. A trace that fails records the seed's whole
//! connected chain, so a broken profile is reported once, not once per edge.

use std::collections::{HashMap, HashSet};

use signex_sketch::id::SketchEntityId;
use signex_sketch::sketch::SketchData;
use signex_sketch::solver::FullSolveOutput;

use crate::profile::{
    TraceResult, connected_edges, profile_polygon, trace_closed_profile_entities,
};

/// Edge ids of every profile traced so far in one bake pass, per attribute.
/// A loop is baked once for each distinct attribute (layer, ...) tagged on
/// its edges, so the same loop tagged `Top` on one edge and `Bottom` on
/// another bakes twice, while two edges tagged identically bake once.
#[derive(Debug, Default)]
pub struct TracedLoops {
    edges: HashMap<String, HashSet<SketchEntityId>>,
}

impl TracedLoops {
    /// Whether `edge` belongs to a profile already traced for `attribute`, a
    /// stable text form of the attribute value the edge is tagged with.
    pub fn contains(&self, attribute: &str, edge: SketchEntityId) -> bool {
        self.edges
            .get(attribute)
            .is_some_and(|edges| edges.contains(&edge))
    }

    /// Trace the closed profile through `seed`, walking it once. On success
    /// every edge of the loop is recorded for `attribute`; on failure every
    /// edge connected to `seed` is, so [`Self::contains`] is true for all of
    /// them either way.
    pub fn trace(
        &mut self,
        attribute: &str,
        sketch: &SketchData,
        solve: &FullSolveOutput,
        seed: SketchEntityId,
    ) -> TraceResult {
        let traced = trace_closed_profile_entities(sketch, seed);
        let recorded = self.edges.entry(attribute.to_owned()).or_default();
        match &traced {
            Ok(profile) => recorded.extend(profile.edges.iter().map(|edge| edge.id)),
            Err(_) => recorded.extend(connected_edges(sketch, seed)),
        }
        profile_polygon(sketch, solve, &traced?)
    }
}
