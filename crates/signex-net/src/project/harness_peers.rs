//! What each Global harness port of a project meets by its name (#4374), for
//! ERC's entry check: read from the stitcher's own carry chains, so ERC and
//! the netlist agree on which ports are joined.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use uuid::Uuid;

use super::stitch_graph::StitchGraph;
use super::{ProjectGraph, SheetKey, walk_graph};

/// The leaf paths, as entry names (`["UART", "TX"]`), each Global harness
/// port of `graph` meets by its name, keyed by the port's sheet and label:
/// those of every other harness its name joins, directly or through sheets
/// that only pass the harness on. The port's own harness, in any placement
/// of its sheet, is not counted. Compile Masks are applied, as for the
/// netlist.
pub fn global_harness_peer_paths(
    graph: &ProjectGraph,
) -> BTreeMap<(SheetKey, Uuid), BTreeSet<Vec<String>>> {
    let masked = crate::directives::masked_sheets(graph.sheets);
    let walked = StitchGraph::new(graph, masked.as_ref());
    let (occs, edges) = walk_graph(&walked, &mut Vec::new());
    // Paths only: no net is merged, so each leaf keeps its own point.
    let nets: Vec<_> = occs
        .iter()
        .map(|o| crate::harness::sample(o.sheet, &mut HashMap::new()))
        .collect();
    crate::harness::global_peer_paths(&edges, nets.len(), &|occ| &nets[occ], |occ| {
        occs[occ].key.clone()
    })
}
