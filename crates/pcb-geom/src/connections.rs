//! How much of a board is routed (#2460): the connections its nets need,
//! how many are still ratsnest lines, and which pads each unrouted net
//! still has to join.
//!
//! A net needs one connection less than it has pad islands, counting only
//! pads: pads whose copper overlaps on a shared layer are one island. The
//! unrouted connections are the ratsnest lines, which already join copper
//! through tracks, vias and pour fills, so `routed = total - unrouted` never
//! goes below zero. A connection a same-net pour will make once it reaches
//! the pads is still unrouted; the net says so with `pour_will_connect`. A
//! same-net pour whose fill failed (#4012) predicts nothing: the net names
//! it in `failed_pours`, as the lines' coverage is incomplete.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use crate::copper::collect_copper;
use crate::index::{BoardIndex, ItemRef, RectSelect};
use crate::ratsnest::RatLine;
use crate::union_find::UnionFind;
use crate::units::PointNm;
use crate::zone_fill::{FailedFill, ZoneFills};

/// A pad as a person names it: its part's designator and its number. A pad
/// with no part has an empty designator.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct PadName {
    pub designator: String,
    pub pad: String,
}

/// What one net still lacks.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NetUnrouted {
    /// Its ratsnest lines, in ratsnest order.
    pub lines: Vec<RatLine>,
    /// The pads each line joins, in the same order.
    pub pads: Vec<(PadName, PadName)>,
    /// A pour of the same net whose fill computed is on the board: once it
    /// reaches these pads it makes the connection.
    pub pour_will_connect: bool,
    /// The pours of the same net whose fill could not be computed, in
    /// board order: their copper is unknown, so they connect nothing, and
    /// these lines may include connections such a pour would make once it
    /// fills.
    pub failed_pours: Vec<FailedFill>,
}

impl NetUnrouted {
    /// Its lines with the pads each joins, the shortest first, lines of one
    /// length in ratsnest order: the order `route_net` routes them in
    /// (#4118). The lines are a spanning tree of the net's islands, so each
    /// joins two islands the lines before it have not joined.
    pub fn shortest_first(&self) -> Vec<(RatLine, (PadName, PadName))> {
        let mut lines: Vec<(RatLine, (PadName, PadName))> = (self.lines.iter().copied())
            .zip(self.pads.iter().cloned())
            .collect();
        lines.sort_by_key(|(line, _)| line.from.distance_sq(line.to));
        lines
    }
}

/// The connections of a board: how many its nets need, how many are still
/// unrouted, and the unrouted ones by net number.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConnectionCounts {
    pub total: usize,
    pub unrouted: usize,
    /// Only the nets with an unrouted connection.
    pub per_net: BTreeMap<u32, NetUnrouted>,
    /// Every net's pours whose fill failed, in board order, whether the
    /// net has an unrouted connection or not: its coverage is incomplete.
    pub failed_pours: BTreeMap<u32, Vec<FailedFill>>,
    /// The connections each net needs, by net number (#4118); a net of one
    /// pad island needs none and is left out. They sum to `total`.
    pub net_totals: BTreeMap<u32, usize>,
}

impl ConnectionCounts {
    /// The connections already made.
    pub fn routed(&self) -> usize {
        self.total.saturating_sub(self.unrouted)
    }

    /// The connections net `net` needs and those of them still unrouted
    /// (#4118).
    pub fn of_net(&self, net: u32) -> (usize, usize) {
        let total = self.net_totals.get(&net).copied().unwrap_or(0);
        let unrouted = self.per_net.get(&net).map_or(0, |n| n.lines.len());
        (total, unrouted)
    }

    /// The nets with an unrouted connection, the most unrouted first, then
    /// by net number.
    pub fn nets_by_unrouted(&self) -> Vec<u32> {
        let mut nets: Vec<(usize, u32)> = self
            .per_net
            .iter()
            .map(|(net, unrouted)| (unrouted.lines.len(), *net))
            .collect();
        nets.sort_by_key(|&(lines, net)| (std::cmp::Reverse(lines), net));
        nets.into_iter().map(|(_, net)| net).collect()
    }
}

/// The connection counts of `board`, whose pour fills are `fills` and whose
/// ratsnest is `lines` (from [`crate::ratsnest_with_fills`] of this board
/// and these fills).
pub fn connection_counts(
    board: &PcbBoard,
    fills: &ZoneFills,
    lines: &[RatLine],
) -> ConnectionCounts {
    let names = pad_names(board);
    // Every piece of every pad (its size on each layer, a removed ring's
    // barrel), joined as one copper, as the ratsnest joins them (#3499);
    // the piece holding the pad centre stands for the pad.
    let copper = collect_copper(board);
    let is_pad: BTreeSet<ItemRef> = copper
        .iter()
        .filter(|n| n.pad_center.is_some())
        .map(|n| n.item)
        .collect();
    let pads: Vec<_> = copper
        .into_iter()
        .filter(|n| is_pad.contains(&n.item))
        .collect();
    let mut slots: HashMap<ItemRef, Vec<usize>> = HashMap::new();
    for (i, n) in pads.iter().enumerate() {
        slots.entry(n.item).or_default().push(i);
    }
    let index = BoardIndex::build(board);
    let mut islands = UnionFind::new(pads.len());
    for parts in slots.values() {
        for pair in parts.windows(2) {
            islands.union(pair[0], pair[1]);
        }
    }
    for (i, node) in pads.iter().enumerate() {
        for hit in index.hit_rect(&node.shape.aabb(), RectSelect::Touching) {
            for &j in slots.get(&hit).into_iter().flatten() {
                let other = &pads[j];
                if other.net == node.net
                    && other.layers & node.layers != 0
                    && node.shape.overlaps(&other.shape)
                {
                    islands.union(i, j);
                }
            }
        }
    }
    let mut roots: BTreeMap<u32, BTreeSet<usize>> = BTreeMap::new();
    for (i, pad) in pads.iter().enumerate() {
        if pad.pad_center.is_some() {
            roots.entry(pad.net).or_default().insert(islands.find(i));
        }
    }
    let net_totals: BTreeMap<u32, usize> = (roots.iter())
        .map(|(net, r)| (*net, r.len().saturating_sub(1)))
        .filter(|(_, needs)| *needs > 0)
        .collect();
    let total = net_totals.values().sum();
    // A pad centre names the pad a ratsnest line ends on.
    let at: HashMap<(u32, PointNm), &PadName> = pads
        .iter()
        .filter_map(|n| {
            let name = names.get(&pad_id(n.item)?)?;
            Some(((n.net, n.pad_center?), name))
        })
        .collect();
    let name_at = |net: u32, p: PointNm| {
        at.get(&(net, p))
            .map(|name| (*name).clone())
            .unwrap_or_default()
    };
    let mut per_net: BTreeMap<u32, NetUnrouted> = BTreeMap::new();
    for line in lines {
        let net = per_net.entry(line.net).or_default();
        net.lines.push(*line);
        net.pads
            .push((name_at(line.net, line.from), name_at(line.net, line.to)));
    }
    // A shelved or unfilled pour holds no copper, so it will connect
    // nothing; nor will one whose fill failed, which its net names, routed
    // or not. A pour with no net joins no pads, as in the ratsnest.
    let failed: HashMap<Uuid, FailedFill> = (fills.failed_fills().into_iter())
        .map(|f| (f.zone, f))
        .collect();
    let mut failed_pours: BTreeMap<u32, Vec<FailedFill>> = BTreeMap::new();
    for zone in board
        .zones
        .iter()
        .filter(|z| z.is_filling_pour() && z.net != 0)
    {
        match failed.get(&zone.uuid) {
            Some(fill) => failed_pours.entry(zone.net).or_default().push(*fill),
            None => {
                if let Some(net) = per_net.get_mut(&zone.net) {
                    net.pour_will_connect = true;
                }
            }
        }
    }
    for (number, fills) in &failed_pours {
        if let Some(net) = per_net.get_mut(number) {
            net.failed_pours.clone_from(fills);
        }
    }
    ConnectionCounts {
        total,
        unrouted: lines.len(),
        per_net,
        failed_pours,
        net_totals,
    }
}

/// The pad an item is, if it is one.
fn pad_id(item: ItemRef) -> Option<Uuid> {
    match item {
        ItemRef::Pad { pad, .. } | ItemRef::FreePad(pad) => Some(pad),
        _ => None,
    }
}

/// Every pad of `board` by its id, with the name a person reads.
fn pad_names(board: &PcbBoard) -> HashMap<Uuid, PadName> {
    let parts = board.footprints.iter().flat_map(|fp| {
        fp.pads.iter().map(|pad| {
            let name = PadName {
                designator: fp.reference.clone(),
                pad: pad.number.clone(),
            };
            (pad.uuid, name)
        })
    });
    let free = board.free.pads.iter().map(|pad| {
        let name = PadName {
            designator: String::new(),
            pad: pad.number.clone(),
        };
        (pad.uuid, name)
    });
    parts.chain(free).collect()
}

#[cfg(test)]
#[path = "connections_tests.rs"]
mod tests;
