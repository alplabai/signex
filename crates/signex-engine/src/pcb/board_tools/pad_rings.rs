//! Remove Unused Pad Shapes and Restore Pad Shapes (#3499): take the ring of
//! a via or plated through-hole pad off the copper layers where nothing of
//! its net connects to it, or put removed rings back. The hole and its
//! plating stay. Whether a ring is used is read on every ring, removed or
//! not ([`pcb_geom::net_graph_all_rings`]): an item of its net touching it,
//! or the outline of a zone of its net over it, filled or not. Each run is
//! one [`BoardCommand::SetRemovedRings`], so one undo step.

use std::collections::{BTreeMap, BTreeSet};

use pcb_geom::{ItemRef, NetGraph, copper_layers, layer_bit, net_graph_all_rings};
use serde::{Deserialize, Serialize};
use signex_types::format::pcb_layer_token;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_pad_rings::{RingSpan, ring_layers, ring_tokens};
use signex_types::pcb_stack::board_copper_layers;
use uuid::Uuid;

use super::{ToolEdit, ToolRefusal, ToolReport};
use crate::pcb::command::{BoardCommand, BoardPatch};
use crate::pcb::dimension_refit::follow_up;
use crate::pcb::error::BoardCommandError;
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
struct Candidate {
    item: RingItem,
    net: u32,
    span: RingSpan,
    removed: Vec<CopperLayer>,
    locked: bool,
}

impl Candidate {
    fn is_via(&self) -> bool {
        matches!(self.item, RingItem::Via(_))
    }

    fn uuid(&self) -> Uuid {
        match self.item {
            RingItem::Via(id) | RingItem::FreePad(id) => id,
            RingItem::Pad { pad, .. } => pad,
        }
    }
}

fn candidates(board: &PcbBoard, scope: &PadShapeScope) -> Vec<Candidate> {
    let named = |ids: &[Uuid]| {
        scope
            .ids
            .as_ref()
            .is_none_or(|wanted| ids.iter().any(|id| wanted.contains(id)))
    };
    let on_net = |net: u32| scope.nets.as_ref().is_none_or(|nets| nets.contains(&net));
    let mut out = Vec::new();
    if scope.kinds != PadShapeKinds::Pads {
        for via in board
            .vias
            .iter()
            .filter(|v| named(&[v.uuid]) && on_net(v.net))
        {
            out.push(Candidate {
                item: RingItem::Via(via.uuid),
                net: via.net,
                span: via.ring_span(),
                removed: ring_layers(&via.removed_rings),
                locked: via.locked,
            });
        }
    }
    if scope.kinds == PadShapeKinds::Vias {
        return out;
    }
    let pad_net = |pad: &signex_types::pcb::Pad| pad.net.as_ref().map_or(0, |n| n.number);
    for fp in &board.footprints {
        let locked = fp.locked || fp.component.lock_primitives;
        for pad in &fp.pads {
            let item = RingItem::Pad {
                footprint: fp.uuid,
                pad: pad.uuid,
            };
            if named(&[fp.uuid, pad.uuid]) && on_net(pad_net(pad)) {
                out.push(pad_candidate(item, pad, pad_net(pad), locked));
            }
        }
    }
    for pad in &board.free.pads {
        if named(&[pad.uuid]) && on_net(pad_net(pad)) {
            let item = RingItem::FreePad(pad.uuid);
            out.push(pad_candidate(item, pad, pad_net(pad), false));
        }
    }
    out.retain(|c| c.span != RingSpan::Empty);
    out
}

fn pad_candidate(
    item: RingItem,
    pad: &signex_types::pcb::Pad,
    net: u32,
    locked: bool,
) -> Candidate {
    Candidate {
        item,
        net,
        span: pad.ring_span(),
        removed: ring_layers(&pad.removed_rings),
        locked,
    }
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
fn ring_contacts(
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
/// off, and how many locked items it leaves.
struct Plan {
    sets: Vec<RingSet>,
    counts: Counts,
    changed: Vec<Uuid>,
    skipped: usize,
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
        skipped: locked.len(),
    };
    for candidate in &open {
        let Some(&contact) = contacts.get(&candidate.item) else {
            plan.skipped += 1;
            continue;
        };
        let unused = unused_layers(candidate, &copper, contact, include_outer);
        if unused.is_empty() {
            continue;
        }
        plan.counts.add(&unused, candidate.is_via());
        let rings = ring_tokens(candidate.removed.iter().copied().chain(unused));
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
/// locked footprint are left and counted as skipped.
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
            skipped: plan.skipped,
            pad_shapes: plan.counts.rows(),
            ..ToolReport::default()
        },
    })
}

/// Put back the removed rings of the items in `scope` on `layers` (every
/// removed ring when `None`), as one edit. Locks are not read: a ring put
/// back only adds copper.
pub fn restore_pad_shapes(
    board: &PcbBoard,
    scope: &PadShapeScope,
    layers: Option<&[CopperLayer]>,
) -> Result<ToolEdit, ToolRefusal> {
    let mut counts = Counts::default();
    let mut sets = Vec::new();
    let mut changed = Vec::new();
    for candidate in candidates(board, scope) {
        let (back, kept): (Vec<CopperLayer>, Vec<CopperLayer>) = (candidate.removed.iter())
            .copied()
            .partition(|layer| layers.is_none_or(|chosen| chosen.contains(layer)));
        if back.is_empty() {
            continue;
        }
        counts.add(&back, candidate.is_via());
        sets.push(RingSet {
            item: candidate.item,
            rings: ring_tokens(kept),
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

/// The live restore (#3499), run by the board engine after every new edit:
/// the inverses and patches of the run, with [`touched_rings_command`]
/// applied after it when it owes one, in the same undo step.
pub(crate) fn restore_touched_rings(
    board: &mut PcbBoard,
    inverses: Vec<BoardCommand>,
    patches: Vec<BoardPatch>,
) -> Result<(Vec<BoardCommand>, Vec<BoardPatch>), BoardCommandError> {
    match touched_rings_command(board) {
        Some(restore) => follow_up(board, inverses, patches, restore),
        None => Ok((inverses, patches)),
    }
}

/// The command that puts back each removed ring that copper of its item's
/// net now touches, on every via and pad, locked or not (it only adds
/// copper); `None` when there is none. A pass-by that does not touch the
/// ring brings nothing back. Cheap on a board with no removed ring.
fn touched_rings_command(board: &PcbBoard) -> Option<BoardCommand> {
    if !signex_types::pcb_pad_rings::board_has_removed_rings(board) {
        return None;
    }
    let scope = PadShapeScope::default();
    let removed: Vec<Candidate> = candidates(board, &scope)
        .into_iter()
        .filter(|c| !c.removed.is_empty())
        .collect();
    let items: Vec<(RingItem, u32)> = removed.iter().map(|c| (c.item, c.net)).collect();
    let contacts = ring_contacts(board, &items);
    let sets: Vec<RingSet> = removed
        .iter()
        .filter_map(|candidate| {
            let contact = *contacts.get(&candidate.item)?;
            let touched = copper_layers(contact);
            let kept: Vec<CopperLayer> = (candidate.removed.iter().copied())
                .filter(|layer| !touched.contains(layer))
                .collect();
            (kept.len() < candidate.removed.len()).then(|| RingSet {
                item: candidate.item,
                rings: ring_tokens(kept),
            })
        })
        .collect();
    (!sets.is_empty()).then_some(BoardCommand::SetRemovedRings { rings: sets })
}
