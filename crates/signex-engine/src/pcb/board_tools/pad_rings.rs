//! Remove Unused Pad Shapes and Restore Pad Shapes (#3499): take the ring of
//! a via or plated through-hole pad off the copper layers where nothing of
//! its net connects to it, or put removed rings back. The hole and its
//! plating stay. Whether a ring is used is read on every ring, removed or
//! not ([`pcb_geom::net_graph_all_rings`]): an item of its net touching it,
//! or the outline of a zone of its net over it, filled or not. Each run is
//! one [`BoardCommand::SetRemovedRings`], so one undo step. Both read only
//! the effective rings (in the item's span, on the board's copper); a stale
//! token stays in the list as it is. The live restore is `ring_live`.

use std::collections::{BTreeMap, BTreeSet};

use pcb_geom::{ItemRef, NetGraph, layer_bit, net_graph_all_rings};
use serde::{Deserialize, Serialize};
use signex_types::format::{parse_pcb_layer, pcb_layer_token};
use signex_types::pcb::{Pad, PcbBoard};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_pad_rings::RingSpan;
use signex_types::pcb_stack::board_copper_layers;
use uuid::Uuid;

use super::{ToolEdit, ToolRefusal, ToolReport};
use crate::pcb::command::BoardCommand;
use crate::pcb::primitive_edit::{RingItem, RingSet};

/// Which items a pad shape tool takes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PadShapeKinds {
    Vias,
    Pads,
    #[default]
    Both,
}

/// The vias and plated through-hole pads a pad shape tool acts on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PadShapeScope {
    /// Only the items named: a via, a pad, a free pad, or a footprint for
    /// all its pads. `None`: every item.
    pub ids: Option<BTreeSet<Uuid>>,
    /// Only the items on these nets (0: no net). `None`: every net.
    pub nets: Option<BTreeSet<u32>>,
    pub kinds: PadShapeKinds,
}

/// How many rings a run takes off or puts back on one copper layer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PadShapeCount {
    /// The layer's token (`Inner1Copper`).
    pub layer: String,
    pub vias: usize,
    pub pads: usize,
}

/// One via or pad in scope.
pub(super) struct Candidate {
    pub(super) item: RingItem,
    pub(super) net: u32,
    span: RingSpan,
    /// The whole list as stored, stale tokens included.
    tokens: Vec<String>,
    /// The removed rings that take effect: in the span, on the board.
    pub(super) removed: Vec<CopperLayer>,
    locked: bool,
}

impl Candidate {
    /// `effective` is the item's own effective rings (`Via::effective_rings`
    /// or `Pad::effective_rings`); those the board has take effect.
    fn new(
        item: RingItem,
        net: u32,
        span: RingSpan,
        tokens: &[String],
        effective: Vec<CopperLayer>,
        copper: &[CopperLayer],
    ) -> Self {
        let mut removed = effective;
        removed.retain(|layer| copper.contains(layer));
        Self {
            item,
            net,
            span,
            tokens: tokens.to_vec(),
            removed,
            locked: false,
        }
    }

    fn is_via(&self) -> bool {
        matches!(self.item, RingItem::Via(_))
    }

    fn uuid(&self) -> Uuid {
        match self.item {
            RingItem::Via(id) | RingItem::FreePad(id) => id,
            RingItem::Pad { pad, .. } => pad,
        }
    }

    /// The stored list without the tokens of `layers`; every other token,
    /// stale ones too, stays in its place.
    pub(super) fn tokens_without(&self, layers: &[CopperLayer]) -> Vec<String> {
        let gone = |token: &String| {
            parse_pcb_layer(token)
                .and_then(PcbLayer::copper)
                .is_some_and(|layer| layers.contains(&layer))
        };
        self.tokens.iter().filter(|t| !gone(t)).cloned().collect()
    }
}

pub(super) fn candidates(board: &PcbBoard, scope: &PadShapeScope) -> Vec<Candidate> {
    let copper = board_copper_layers(&board.layers);
    let named = |ids: &[Uuid]| {
        scope
            .ids
            .as_ref()
            .is_none_or(|wanted| ids.iter().any(|id| wanted.contains(id)))
    };
    let on_net = |net: u32| scope.nets.as_ref().is_none_or(|nets| nets.contains(&net));
    let mut out = Vec::new();
    if scope.kinds != PadShapeKinds::Pads {
        for via in (board.vias.iter()).filter(|v| named(&[v.uuid]) && on_net(v.net)) {
            let item = RingItem::Via(via.uuid);
            let mut candidate = Candidate::new(
                item,
                via.net,
                via.ring_span(),
                &via.removed_rings,
                via.effective_rings(),
                &copper,
            );
            candidate.locked = via.locked;
            out.push(candidate);
        }
    }
    if scope.kinds == PadShapeKinds::Vias {
        return out;
    }
    let pad_net = |pad: &Pad| pad.net.as_ref().map_or(0, |n| n.number);
    let pad_candidate = |item: RingItem, pad: &Pad, locked: bool| {
        let mut candidate = Candidate::new(
            item,
            pad_net(pad),
            pad.ring_span(),
            &pad.removed_rings,
            pad.effective_rings(),
            &copper,
        );
        candidate.locked = locked;
        candidate
    };
    for fp in &board.footprints {
        let locked = fp.locked || fp.component.lock_primitives;
        for pad in &fp.pads {
            let item = RingItem::Pad {
                footprint: fp.uuid,
                pad: pad.uuid,
            };
            if named(&[fp.uuid, pad.uuid]) && on_net(pad_net(pad)) {
                out.push(pad_candidate(item, pad, locked));
            }
        }
    }
    for pad in &board.free.pads {
        if named(&[pad.uuid]) && on_net(pad_net(pad)) {
            out.push(pad_candidate(RingItem::FreePad(pad.uuid), pad, false));
        }
    }
    out.retain(|c| c.span != RingSpan::Empty);
    out
}

fn item_ref(item: RingItem) -> ItemRef {
    match item {
        RingItem::Via(id) => ItemRef::Via(id),
        RingItem::Pad { footprint, pad } => ItemRef::Pad { footprint, pad },
        RingItem::FreePad(id) => ItemRef::FreePad(id),
    }
}

/// The [`layer_bit`] mask of the layers on which other copper of its net
/// meets each of `items` (item, net) on every ring. An item missing from the
/// answer could not be read: the graph of its net could not be built, or
/// it has no copper; its rings are left as they are.
pub(super) fn ring_contacts(
    board: &PcbBoard,
    items: &[(RingItem, u32)],
) -> BTreeMap<RingItem, u32> {
    let nets: BTreeSet<u32> = items.iter().map(|(_, net)| *net).collect();
    let mut out = BTreeMap::new();
    if let Some(graph) = net_graph_all_rings(board, &nets) {
        read_contacts(&graph, items, &mut out);
        return out;
    }
    // One net's copper that does not read leaves the others' rings decided.
    for net in nets {
        if let Some(graph) = net_graph_all_rings(board, &BTreeSet::from([net])) {
            let of_net: Vec<(RingItem, u32)> =
                items.iter().copied().filter(|(_, n)| *n == net).collect();
            read_contacts(&graph, &of_net, &mut out);
        }
    }
    out
}

fn read_contacts(graph: &NetGraph, items: &[(RingItem, u32)], out: &mut BTreeMap<RingItem, u32>) {
    for (item, _) in items {
        if let Some(index) = graph.index_of(item_ref(*item)) {
            out.insert(*item, graph.contact_layers(index));
        }
    }
}

/// The layers of `candidate` Remove takes the ring off: on the board, in
/// its span, not removed yet, inner (and outer for a via with
/// `include_outer`), and touched by nothing of its net.
fn unused_layers(
    candidate: &Candidate,
    copper: &[CopperLayer],
    contact: u32,
    include_outer: bool,
) -> Vec<CopperLayer> {
    let outer_ok = include_outer && candidate.is_via();
    copper
        .iter()
        .copied()
        .filter(|layer| candidate.span.contains(*layer))
        .filter(|layer| outer_ok || matches!(layer, CopperLayer::Inner(_)))
        .filter(|layer| !candidate.removed.contains(layer))
        .filter(|layer| contact & (1 << layer_bit(*layer)) == 0)
        .collect()
}

/// What Remove would do: each changed item's new list, the layers it takes
/// off, how many locked items it leaves and how many it could not judge.
struct Plan {
    sets: Vec<RingSet>,
    counts: Counts,
    changed: Vec<Uuid>,
    locked: usize,
    unreadable: usize,
}

#[derive(Default)]
struct Counts(BTreeMap<CopperLayer, (usize, usize)>);

impl Counts {
    fn add(&mut self, layers: &[CopperLayer], via: bool) {
        for layer in layers {
            let entry = self.0.entry(*layer).or_default();
            if via {
                entry.0 += 1;
            } else {
                entry.1 += 1;
            }
        }
    }

    fn rows(self) -> Vec<PadShapeCount> {
        let row = |(layer, (vias, pads)): (CopperLayer, (usize, usize))| PadShapeCount {
            layer: pcb_layer_token(PcbLayer::Copper(layer)),
            vias,
            pads,
        };
        self.0.into_iter().map(row).collect()
    }
}

fn plan_removal(board: &PcbBoard, scope: &PadShapeScope, include_outer: bool) -> Plan {
    let copper = board_copper_layers(&board.layers);
    let (locked, open): (Vec<Candidate>, Vec<Candidate>) =
        candidates(board, scope).into_iter().partition(|c| c.locked);
    let items: Vec<(RingItem, u32)> = open.iter().map(|c| (c.item, c.net)).collect();
    let contacts = ring_contacts(board, &items);
    let mut plan = Plan {
        sets: Vec::new(),
        counts: Counts::default(),
        changed: Vec::new(),
        locked: locked.len(),
        unreadable: 0,
    };
    for candidate in &open {
        let Some(&contact) = contacts.get(&candidate.item) else {
            plan.unreadable += 1;
            continue;
        };
        let unused = unused_layers(candidate, &copper, contact, include_outer);
        if unused.is_empty() {
            continue;
        }
        plan.counts.add(&unused, candidate.is_via());
        // The new tokens go after the stored ones, which keep their place.
        let mut rings = candidate.tokens.clone();
        rings.extend((unused.into_iter()).map(|layer| pcb_layer_token(PcbLayer::Copper(layer))));
        plan.sets.push(RingSet {
            item: candidate.item,
            rings,
        });
        plan.changed.push(candidate.uuid());
    }
    plan
}

/// The rings Remove Unused Pad Shapes would take off, per layer, without
/// building the edit: the dialog's preview.
pub fn unused_pad_shapes_preview(
    board: &PcbBoard,
    scope: &PadShapeScope,
    include_outer: bool,
) -> Vec<PadShapeCount> {
    plan_removal(board, scope, include_outer).counts.rows()
}

/// Take off the rings of the vias and through-hole pads in `scope` on the
/// inner layers (and a via's outer layers with `include_outer`) where
/// nothing of their net connects, as one edit. Locked vias and pads of a
/// locked footprint are left and counted as locked; an item whose net's
/// copper cannot be read is left and counted as unreadable.
pub fn remove_unused_pad_shapes(
    board: &PcbBoard,
    scope: &PadShapeScope,
    include_outer: bool,
) -> Result<ToolEdit, ToolRefusal> {
    let plan = plan_removal(board, scope, include_outer);
    if plan.sets.is_empty() {
        return Err(ToolRefusal::NoUnusedPadShapes);
    }
    Ok(ToolEdit {
        commands: vec![BoardCommand::SetRemovedRings { rings: plan.sets }],
        report: ToolReport {
            changed: plan.changed,
            locked: plan.locked,
            unreadable: plan.unreadable,
            pad_shapes: plan.counts.rows(),
            ..ToolReport::default()
        },
    })
}

/// Put back the effective removed rings of the items in `scope` on `layers`
/// (every one when `None`), as one edit. A stale token stays in the list
/// and is not counted. Locks are not read: a ring put back only adds copper.
pub fn restore_pad_shapes(
    board: &PcbBoard,
    scope: &PadShapeScope,
    layers: Option<&[CopperLayer]>,
) -> Result<ToolEdit, ToolRefusal> {
    let mut counts = Counts::default();
    let mut sets = Vec::new();
    let mut changed = Vec::new();
    for candidate in candidates(board, scope) {
        let back: Vec<CopperLayer> = (candidate.removed.iter().copied())
            .filter(|layer| layers.is_none_or(|chosen| chosen.contains(layer)))
            .collect();
        if back.is_empty() {
            continue;
        }
        counts.add(&back, candidate.is_via());
        sets.push(RingSet {
            item: candidate.item,
            rings: candidate.tokens_without(&back),
        });
        changed.push(candidate.uuid());
    }
    if sets.is_empty() {
        return Err(ToolRefusal::NoRemovedPadShapes);
    }
    Ok(ToolEdit {
        commands: vec![BoardCommand::SetRemovedRings { rings: sets }],
        report: ToolReport {
            changed,
            pad_shapes: counts.rows(),
            ..ToolReport::default()
        },
    })
}
