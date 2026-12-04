//! Loop removal (#3498): a route that lands between two pads or vias its
//! net already joins by a plain run of copper takes that old run off, in
//! the same undo step. Rules and limits: `docs/PCB_TOOLS.md`, "Loop
//! removal"; the decisions, `docs/DECISIONS.md` (2026-12-04, #3498).
//!
//! It runs only when a route lands, on the board as it will be, and keeps
//! the old copper whenever anything is unclear: each route net must have
//! exactly two pad or via ends, the route alone must join them, every
//! removed item must be a plain unlocked run between them, and no other
//! copper of the nets may change island ([`pcb_geom::NetGraph`]).

mod chain;

use std::collections::BTreeSet;

use pcb_geom::{ItemRef, end_contacts, net_graph};
use signex_types::pcb::PcbBoard;

use super::RouteDraft;
use crate::pcb::items::BoardItemId;

/// What a landing route may take off (the Interactive Routing settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoopRemoval {
    /// Take off an old run the route duplicates.
    pub remove: bool,
    /// An old run through a via may go too, with its vias.
    pub with_vias: bool,
    /// Dead-ended stubs on the old run go with it.
    pub net_antennas: bool,
}

/// The board items `draft`, landing on `board` for the nets `route_nets`
/// (one net; a pair's or bus's members), makes redundant under `options`:
/// sorted, each once. Empty whenever any check fails; for a pair or bus,
/// unless every member has an old run to take off.
pub fn loop_removal(
    board: &PcbBoard,
    draft: &RouteDraft,
    route_nets: &[u32],
    options: LoopRemoval,
) -> Vec<BoardItemId> {
    loop_removal_counted(board, draft, route_nets, options).0
}

/// How much work one [`loop_removal`] did: the graph's nodes, the pairs
/// its build tested, and the pours the island check filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoopWork {
    pub nodes: usize,
    pub pair_tests: usize,
    pub pours_filled: usize,
}

/// [`loop_removal`] with the work it did, for the tests that hold it near
/// linear in the copper of the route's nets.
pub fn loop_removal_counted(
    board: &PcbBoard,
    draft: &RouteDraft,
    route_nets: &[u32],
    options: LoopRemoval,
) -> (Vec<BoardItemId>, LoopWork) {
    let mut work = LoopWork::default();
    if !options.remove || draft.tracks.is_empty() {
        return (Vec::new(), work);
    }
    let nets: BTreeSet<u32> = route_nets.iter().copied().collect();
    let drafted: BTreeSet<u32> = (draft.tracks.iter().map(|t| t.net))
        .chain(draft.vias.iter().map(|v| v.net))
        .collect();
    if nets.contains(&0) || drafted != nets {
        return (Vec::new(), work);
    }
    let after = board_after(board, draft);
    let items: BTreeSet<ItemRef> = route_items(draft).collect();
    // Two pad or via ends per net, or nothing to do: read before the graph.
    let two_ends = |net: &u32| end_contacts(&after, *net, &items).len() == 2;
    if !nets.iter().all(two_ends) {
        return (Vec::new(), work);
    }
    let Some(graph) = net_graph(&after, &nets) else {
        return (Vec::new(), work);
    };
    work.nodes = graph.nodes.len();
    work.pair_tests = graph.pair_tests;
    let route: BTreeSet<usize> = items.iter().filter_map(|&i| graph.index_of(i)).collect();
    if route.len() != items.len() {
        return (Vec::new(), work);
    }
    let mut removed = BTreeSet::new();
    for &net in &nets {
        let Some(found) = chain::net_removal(&graph, &route, net, options) else {
            return (Vec::new(), work);
        };
        removed.extend(found);
    }
    if removed.is_empty() || graph.touches_foreign(&after, &removed) {
        return (Vec::new(), work);
    }
    let check = graph.keeps_islands(&after, &removed);
    work.pours_filled = check.pours_filled;
    if !check.kept {
        return (Vec::new(), work);
    }
    let ids: BTreeSet<BoardItemId> = (removed.iter())
        .filter_map(|&i| board_id(graph.nodes[i].item))
        .collect();
    if ids.len() != removed.len() {
        return (Vec::new(), work);
    }
    (ids.into_iter().collect(), work)
}

/// `board` with the draft's vias and tracks added and the tracks it pushed
/// at their new place.
fn board_after(board: &PcbBoard, draft: &RouteDraft) -> PcbBoard {
    let mut after = board.clone();
    for moved in &draft.shoved {
        if let Some(held) = after.segments.iter_mut().find(|s| s.uuid == moved.uuid) {
            *held = moved.clone();
        }
    }
    after.vias.extend(draft.vias.iter().cloned());
    after.segments.extend(draft.tracks.iter().cloned());
    after
}

/// The route's own copper: its tracks and vias, and the board tracks it
/// runs along (#2492), which are never taken off.
fn route_items(draft: &RouteDraft) -> impl Iterator<Item = ItemRef> + '_ {
    (draft.tracks.iter().chain(&draft.covers))
        .map(|t| ItemRef::Track(t.uuid))
        .chain(draft.vias.iter().map(|v| ItemRef::Via(v.uuid)))
}

fn board_id(item: ItemRef) -> Option<BoardItemId> {
    match item {
        ItemRef::Track(id) => Some(BoardItemId::Segment(id)),
        ItemRef::Arc(id) => Some(BoardItemId::Arc(id)),
        ItemRef::Via(id) => Some(BoardItemId::Via(id)),
        _ => None,
    }
}
