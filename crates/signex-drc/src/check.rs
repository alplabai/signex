//! The copper checks. Candidate pairs come from the board index, one
//! bounding-box query per item, so the cost follows what is near each item,
//! not the square of the item count.

use std::collections::{HashMap, HashSet};

use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use pcb_geom::{
    BoardIndex, CheckedCopper, CopperItem, FillPlan, IndexedItem, ItemRef, MissingFills, OneWorker,
    PointNm, Rejected, Workers, ZoneFills, checked_copper, ratsnest_with_copper, zone_fills,
};

use super::near::{midpoint, overlap_centre};
use super::{DrcReport, DrcRules, Violation, ViolationKind};

/// Check `board` against `rules`, each part's 3D body taken from its stored
/// height alone (no library model).
pub fn run(board: &PcbBoard, rules: &DrcRules) -> DrcReport {
    run_with_bodies(board, rules, &crate::BodyModels::new())
}

/// Check `board` against `rules`, the parts' 3D bodies read from `models`
/// (the library models of the footprints they came from, #2939). The
/// pours are filled once (#3616): their fills are the pours' copper and
/// the ratsnest's.
pub fn run_with_bodies(
    board: &PcbBoard,
    rules: &DrcRules,
    models: &crate::BodyModels,
) -> DrcReport {
    check_filled(board, rules, models, &zone_fills(board), &OneWorker)
}

/// [`run_with_bodies`], its independent parts run on `workers` (#4138): the
/// same report whatever their number.
///
/// # Errors
///
/// [`MissingFills`] when `workers` lost a part of the fills, so the board is
/// not checked. A lost part of a later stage is run here instead.
pub fn run_on(
    board: &PcbBoard,
    rules: &DrcRules,
    models: &crate::BodyModels,
    workers: &dyn Workers,
) -> Result<DrcReport, MissingFills> {
    let fills = FillPlan::new(board).fill_on(workers)?;
    Ok(check_filled(board, rules, models, &fills, workers))
}

/// The check of `board` whose pours are filled as `fills`, on `workers`.
fn check_filled(
    board: &PcbBoard,
    rules: &DrcRules,
    models: &crate::BodyModels,
    fills: &ZoneFills,
    workers: &dyn Workers,
) -> DrcReport {
    // A pad or via is one item per piece of its copper: its size on each
    // layer (#2401), and the bare barrel where its ring was removed (#3499).
    let CheckedCopper {
        netted: items,
        no_net,
        rejected: unconverted,
    } = checked_copper(board);
    let index = BoardIndex::build(board);
    let ties = net_tie_footprints(board);
    let mut violations = copper_pairs(&items, &no_net, &index, rules, &ties);
    let pours = super::pours::pour_violations(board, fills.iter(), &items, &no_net, workers);
    violations.extend(pours);
    violations.extend(unconnected(board, &items, &index, fills, workers));
    let keepouts = super::keepout::check(board);
    violations.extend(keepouts.violations);
    violations.extend(super::limits::violations(board, rules));
    let (hole_findings, unread_holes) = super::holes::violations(board, rules);
    violations.extend(hole_findings);
    let edge_unchecked = match super::edge::violations(board, rules, &items, &no_net) {
        Ok(found) => {
            violations.extend(found);
            None
        }
        Err(error) => Some(error),
    };
    violations.extend(super::silk::violations(board, rules));
    violations.extend(super::mask::violations(board, rules));
    violations.extend(super::courtyard::violations(board, rules));
    violations.extend(super::pockets::violations(board));
    let (outside_rooms, unmeasured) = super::rooms::violations(board);
    violations.extend(outside_rooms);
    let (outside_board, off_unmeasured) = super::outside_board::violations(board);
    violations.extend(outside_board);
    let bodies = super::bodies::violations(board, rules, models);
    violations.extend(bodies.violations);
    violations.sort_unstable();
    let mut skipped = index.rejected().to_vec();
    skipped.extend(keepouts.bodies);
    // A body the keepout check could not convert either is listed once.
    list_once(&mut skipped, unmeasured);
    list_once(&mut skipped, off_unmeasured);
    // So is a part whose 3D body did not convert (#2939), and a pad or via
    // whose copper pieces or hole did not (#3764).
    list_once(&mut skipped, bodies.rejected);
    list_once(&mut skipped, unconverted);
    list_once(&mut skipped, unread_holes);
    DrcReport {
        rules: rules.clone(),
        violations,
        skipped,
        skipped_keepouts: keepouts.keepouts,
        skipped_drawings: super::drawings::skipped_drawings(board),
        edge_unchecked,
        failed_fills: fills.failed_fills(),
    }
}

/// Adds each of `more` to `skipped` unless its item is listed already.
fn list_once(skipped: &mut Vec<Rejected>, more: impl IntoIterator<Item = Rejected>) {
    for rejected in more {
        if !skipped.iter().any(|s| s.item == rejected.item) {
            skipped.push(rejected);
        }
    }
}

/// The footprints whose pads may short each other: net ties (#1277).
fn net_tie_footprints(board: &PcbBoard) -> HashSet<Uuid> {
    board
        .footprints
        .iter()
        .filter(|f| f.component.component_type.is_net_tie())
        .map(|f| f.uuid)
        .collect()
}

/// Whether `a` and `b` are two pieces of one net tie's own copper, its pads
/// and its copper drawings (#2912): the copper bridge the tie is, an
/// intended short, never a short or a clearance finding (#1277). A tie's
/// copper against any other copper is checked as every pad is.
fn is_tie_bridge(a: ItemRef, b: ItemRef, ties: &HashSet<Uuid>) -> bool {
    match (a.owner_footprint(), b.owner_footprint()) {
        (Some(fa), Some(fb)) => fa == fb && ties.contains(&fa),
        _ => false,
    }
}

/// Shorts and clearance violations between copper of different nets:
/// between the netted `items`, and between each piece of `no_net` copper
/// (pads, tracks, arcs and vias of net 0, drawings and strings on copper,
/// footprint copper drawings that touch no pad of a net; #2883, #2515,
/// #2912) and the netted items. Two pieces of no net are never a pair, and
/// neither are two pieces of one net tie's own copper in `ties`.
fn copper_pairs(
    items: &[CopperItem],
    no_net: &[CopperItem],
    index: &BoardIndex,
    rules: &DrcRules,
    ties: &HashSet<Uuid>,
) -> Vec<Violation> {
    // Every copy of an identity, in list order: an arc's chords share one
    // (#2373), and the index holds each of them.
    let mut slots: HashMap<ItemRef, Vec<usize>> = HashMap::new();
    for (i, c) in items.iter().enumerate() {
        slots.entry(c.item).or_default().push(i);
    }
    let mut seen: HashSet<(usize, usize)> = HashSet::new();
    let mut found = Findings::default();
    for (i, a) in items.iter().enumerate() {
        let near = a.shape.aabb().inflate(rules.reach_of(a.net));
        // Every copy of what is hit: two vias' bare barrels (#3499) are
        // both copies after the first, and still a pair.
        let hits = index.bounds_meeting(&near);
        for j in hits.flat_map(|hit| copies_of(&slots, items, hit)) {
            // A pair is looked at once, from whichever side finds it first.
            if j == i
                || !seen.insert((i.min(j), i.max(j)))
                || is_tie_bridge(a.item, items[j].item, ties)
            {
                continue;
            }
            found.keep(check_pair(a, &items[j], rules));
        }
    }
    // Each piece of no net looks for the netted copper as far as any net's
    // rule reaches, and takes every per-layer copy of what it finds; index
    // hits on copper of no net have no slot and are passed over.
    let reach = items
        .iter()
        .map(|c| c.net)
        .chain([0])
        .collect::<HashSet<u32>>()
        .into_iter()
        .map(|net| rules.reach_of(net))
        .max()
        .unwrap_or(0);
    for a in no_net {
        let near = a.shape.aabb().inflate(reach);
        for hit in index.bounds_meeting(&near) {
            for j in copies_of(&slots, items, hit) {
                if !is_tie_bridge(a.item, items[j].item, ties) {
                    found.keep(check_pair(a, &items[j], rules));
                }
            }
        }
    }
    found.found
}

/// One finding per pair of items, the worst of their parts' findings.
#[derive(Default)]
pub(crate) struct Findings {
    pub(crate) found: Vec<Violation>,
    by_items: HashMap<Vec<ItemRef>, usize>,
}

impl Findings {
    pub(crate) fn keep(&mut self, v: Option<Violation>) {
        let Some(v) = v else {
            return;
        };
        match self.by_items.get(&v.items) {
            Some(&k) if is_worse(&v, &self.found[k]) => self.found[k] = v,
            Some(_) => {}
            None => {
                self.by_items.insert(v.items.clone(), self.found.len());
                self.found.push(v);
            }
        }
    }
}

/// Every copper list entry the index entry `hit` stands for: for an item
/// held as several parts, the part of its shape; else every per-layer copy.
fn copies_of<'a>(
    slots: &'a HashMap<ItemRef, Vec<usize>>,
    items: &'a [CopperItem],
    hit: &'a IndexedItem,
) -> impl Iterator<Item = usize> + 'a {
    let parts = hit.item.is_multi_part();
    slots
        .get(&hit.item)
        .into_iter()
        .flatten()
        .copied()
        .filter(move |&j| !parts || items[j].shape == hit.shape)
}

/// Whether `new` says more than `old` about one pair of items: a short over
/// a clearance finding, else the smaller gap.
fn is_worse(new: &Violation, old: &Violation) -> bool {
    let short = |v: &Violation| matches!(v.kind, ViolationKind::Short);
    match (short(new), short(old)) {
        (true, false) => true,
        (false, true) => false,
        _ => new.measured_nm < old.measured_nm,
    }
}

fn check_pair(a: &CopperItem, b: &CopperItem, rules: &DrcRules) -> Option<Violation> {
    let shared = a.layers & b.layers;
    if a.net == b.net || shared == 0 {
        return None;
    }
    let (required, rule) = rules.required_between(a, b, shared);
    let ((first, second), nets) = if a.item <= b.item {
        ((a, b), (a.net, b.net))
    } else {
        ((b, a), (b.net, a.net))
    };
    let items = vec![first.item, second.item];
    if a.shape.overlaps(&b.shape) {
        return Some(Violation {
            kind: ViolationKind::Short,
            items,
            nets,
            layers: shared,
            at: shared_point(a, b),
            measured_nm: 0,
            required_nm: required,
            keepout: None,
            rule: None,
        });
    }
    let gap = a.shape.separation(&b.shape);
    gap.is_under(required).then(|| Violation {
        kind: ViolationKind::Clearance,
        items,
        nets,
        layers: shared,
        at: gap.midpoint(),
        // Rounding down can only land under the rule here, never on it.
        measured_nm: gap.distance_nm().min(required - 1),
        required_nm: required,
        keepout: None,
        rule,
    })
}

/// A point on both coppers where they meet: the first of a few candidates
/// (the centre of where the bounding boxes meet, then each shape's own
/// centre) that lies on both. A diagonal track across a pad corner can have
/// the first fall on neither; with none on both, the first is used.
fn shared_point(a: &CopperItem, b: &CopperItem) -> PointNm {
    let (ra, rb) = (a.shape.aabb(), b.shape.aabb());
    let meet = overlap_centre(&ra, &rb);
    [meet, midpoint(ra.min, ra.max), midpoint(rb.min, rb.max)]
        .into_iter()
        .find(|&p| a.shape.contains(p, 0) && b.shape.contains(p, 0))
        .unwrap_or(meet)
}

/// One violation per link the ratsnest of the netted `items` and the
/// board's `index` still draws, through `fills`, the board's own
/// [`zone_fills`].
fn unconnected(
    board: &PcbBoard,
    items: &[CopperItem],
    index: &BoardIndex,
    fills: &ZoneFills,
    workers: &dyn Workers,
) -> Vec<Violation> {
    let mut pads: HashMap<(u32, PointNm), ItemRef> = HashMap::new();
    for pad in items.iter().filter(|c| c.pad_center.is_some()) {
        if let Some(center) = pad.pad_center {
            pads.entry((pad.net, center))
                .and_modify(|held| *held = (*held).min(pad.item))
                .or_insert(pad.item);
        }
    }
    ratsnest_with_copper(board, fills, items, index, workers)
        .into_iter()
        .map(|line| {
            let mut items: Vec<ItemRef> = [line.from, line.to]
                .iter()
                .filter_map(|&end| pads.get(&(line.net, end)).copied())
                .collect();
            items.sort_unstable();
            items.dedup();
            let length = (line.from.distance_sq(line.to) as f64).sqrt().floor() as i64;
            Violation {
                kind: ViolationKind::Unconnected,
                items,
                nets: (line.net, line.net),
                layers: 0,
                at: midpoint(line.from, line.to),
                measured_nm: length,
                required_nm: 0,
                keepout: None,
                rule: None,
            }
        })
        .collect()
}
