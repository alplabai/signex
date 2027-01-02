//! The check of a board, in full or from the check of the board before an
//! edit (#4139), and how two pieces of copper are measured.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use pcb_geom::{
    BoardIndex, CheckedCopper, CopperItem, EdgeGaps, FillPlan, GeomError, ItemRef, MissingFills,
    OneWorker, PieceIndex, PointNm, RatLine, Rejected, Workers, ZoneFills, both_on, checked_copper,
    ratsnest_with_copper, zone_fills_after_keeping_edges_on, zone_fills_keeping_edges,
    zones_affected_by,
};

use super::edge::Zones;
use super::near::{midpoint, overlap_centre};
use super::pours::{PourCopper, pour_violations};
use super::{DrcReport, DrcRules, Violation, ViolationKind, copper_pairs};

/// What a check leaves for the check of the board after the next edit
/// (#4139).
#[derive(Debug, Clone)]
pub struct CheckParts {
    fills: ZoneFills,
    /// The shorts and clearance findings between pieces of copper.
    pairs: Vec<Violation>,
}

/// A check of the board before an edit: what it checked and what it left.
#[derive(Debug, Clone, Copy)]
pub struct Earlier<'a> {
    pub board: &'a PcbBoard,
    pub rules: &'a DrcRules,
    pub parts: &'a CheckParts,
}

/// The pour fills and the ratsnest of the very board to check, made already
/// for its view: [`zone_fills_keeping_edges`] of it with `gaps` and
/// [`pcb_geom::ratsnest_with_fills`] through them. A check takes them only
/// when `gaps` are the ones its rules give (#4299,
/// [`DrcRules::pour_edge_gaps`]); else it fills the pours itself.
#[derive(Debug, Clone, Copy)]
pub struct Drawn<'a> {
    pub fills: &'a ZoneFills,
    pub lines: &'a [RatLine],
    pub gaps: &'a EdgeGaps,
}

/// What a check can take instead of making it (#4139).
#[derive(Debug, Clone, Copy, Default)]
pub struct Known<'a> {
    pub earlier: Option<Earlier<'a>>,
    pub drawn: Option<Drawn<'a>>,
}

/// How much of a check [`run_after`] ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckScope {
    /// Pours and pairs of copper only where the edit can change them.
    Local,
    /// Everything, and why.
    Full(FullCheck),
}

/// Why nothing of an earlier check could be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullCheck {
    NoEarlier,
    /// The rules are not the same.
    Rules,
    /// A footprint became a net tie or is one no longer.
    NetTies,
    /// More than copper changed, or the items cannot be compared.
    Board,
}

/// Why a check gave no report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// The workers lost a part of the fills, so the board is not checked.
    MissingFills(MissingFills),
    /// The workers said stop (`Workers::stopped`, #4300) before the check
    /// ended: what it found so far is not a report.
    Stopped,
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingFills(missing) => missing.fmt(f),
            Self::Stopped => f.write_str("the check was stopped before it ended"),
        }
    }
}

impl std::error::Error for RunError {}

impl From<MissingFills> for RunError {
    fn from(missing: MissingFills) -> Self {
        Self::MissingFills(missing)
    }
}

/// `Err(Stopped)` once `workers` say stop: the check gives up between its
/// steps (#4300).
fn go_on(workers: &dyn Workers) -> Result<(), RunError> {
    if workers.stopped() {
        Err(RunError::Stopped)
    } else {
        Ok(())
    }
}

/// A report, and what the next check can start from.
#[derive(Debug, Clone)]
pub struct Checked {
    pub report: DrcReport,
    pub parts: CheckParts,
    pub scope: CheckScope,
}

/// Check `board` against `rules`, each part's 3D body taken from its stored
/// height alone (no library model).
pub fn run(board: &PcbBoard, rules: &DrcRules) -> DrcReport {
    run_with_bodies(board, rules, &crate::BodyModels::new())
}

/// Check `board` against `rules`, the parts' 3D bodies read from `models`
/// (the library models of the footprints they came from, #2939). The
/// pours are filled once (#3616): their fills are the pours' copper and
/// the ratsnest's, each kept the board-edge clearance of its rule (#4299).
pub fn run_with_bodies(
    board: &PcbBoard,
    rules: &DrcRules,
    models: &crate::BodyModels,
) -> DrcReport {
    let copper = checked_copper(board);
    let parts = CheckParts {
        fills: zone_fills_keeping_edges(board, &rules.pour_edge_gaps(board)),
        pairs: copper_pairs::all(&copper, rules, &net_tie_footprints(board)),
    };
    let Ok(report) = check_parts(board, rules, models, copper, &parts, None, &OneWorker) else {
        unreachable!("one worker is never stopped");
    };
    report
}

/// [`run_with_bodies`], its independent parts run on `workers` (#4138): the
/// same report whatever their number.
///
/// # Errors
///
/// [`RunError::MissingFills`] when `workers` lost a part of the fills, so the
/// board is not checked; a lost part of a later stage is run here instead.
/// [`RunError::Stopped`] when `workers` said stop before the check ended
/// (#4300).
pub fn run_on(
    board: &PcbBoard,
    rules: &DrcRules,
    models: &crate::BodyModels,
    workers: &dyn Workers,
) -> Result<DrcReport, RunError> {
    run_after(None, board, rules, models, workers).map(|checked| checked.report)
}

/// [`run_on`], starting from the check of the board before an edit when that
/// is sound (#4139): the same report as a check in full, up to the rounding
/// `docs/architecture/pcb-drc.md` names under "Checking an edit".
///
/// # Errors
///
/// As [`run_on`].
pub fn run_after(
    earlier: Option<Earlier<'_>>,
    board: &PcbBoard,
    rules: &DrcRules,
    models: &crate::BodyModels,
    workers: &dyn Workers,
) -> Result<Checked, RunError> {
    let known = Known {
        earlier,
        drawn: None,
    };
    run_known(known, board, rules, models, workers)
}

/// [`run_after`], which also takes the fills and the ratsnest the board's
/// view made already.
///
/// # Errors
///
/// As [`run_on`].
pub fn run_known(
    known: Known<'_>,
    board: &PcbBoard,
    rules: &DrcRules,
    models: &crate::BodyModels,
    workers: &dyn Workers,
) -> Result<Checked, RunError> {
    let copper = checked_copper(board);
    let ties = net_tie_footprints(board);
    let from = (known.earlier.ok_or(FullCheck::NoEarlier))
        .and_then(|earlier| comparable(earlier, board, rules, &ties));
    // The earlier check's rules are these (`comparable`), so its fills kept
    // the same gaps.
    let gaps = rules.pour_edge_gaps(board);
    let refilled = |earlier: &Earlier<'_>| {
        zone_fills_after_keeping_edges_on(
            earlier.board,
            &earlier.parts.fills,
            board,
            &gaps,
            workers,
        )
    };
    let whole = || {
        FillPlan::new(board)
            .with_edge_gaps(gaps.clone())
            .fill_on(workers)
    };
    let drawn = known.drawn.filter(|drawn| *drawn.gaps == gaps);
    let fills = match (drawn, &from) {
        (Some(drawn), _) => drawn.fills.clone(),
        (None, Ok(earlier)) => refilled(earlier).unwrap_or_else(whole)?,
        (None, Err(_)) => whole()?,
    };
    go_on(workers)?;
    let (pairs, scope) = match from {
        Ok(earlier) => {
            let (before, found) = (checked_copper(earlier.board), &earlier.parts.pairs);
            let pairs = copper_pairs::after(&before, found, &copper, rules, &ties);
            (pairs, CheckScope::Local)
        }
        Err(why) => {
            let pairs = copper_pairs::all(&copper, rules, &ties);
            (pairs, CheckScope::Full(why))
        }
    };
    go_on(workers)?;
    let parts = CheckParts { fills, pairs };
    let lines = drawn.map(|drawn| drawn.lines);
    Ok(Checked {
        report: check_parts(board, rules, models, copper, &parts, lines, workers)?,
        parts,
        scope,
    })
}

/// `earlier` when the check of `board` can start from it, or why not.
fn comparable<'a>(
    earlier: Earlier<'a>,
    board: &PcbBoard,
    rules: &DrcRules,
    ties: &HashSet<Uuid>,
) -> Result<Earlier<'a>, FullCheck> {
    if earlier.rules != rules {
        return Err(FullCheck::Rules);
    }
    if net_tie_footprints(earlier.board) != *ties {
        return Err(FullCheck::NetTies);
    }
    // Also `None` for items equal in every field but in another order: of
    // equally near places `copper_pairs::after` names the first in order.
    zones_affected_by(earlier.board, board)
        .map(|_| earlier)
        .ok_or(FullCheck::Board)
}

/// The check of `board` with its copper and its parts made already, and its
/// ratsnest `lines` when they are too; the rest of it on `workers`, which
/// may say stop between its rule groups (#4300).
fn check_parts(
    board: &PcbBoard,
    rules: &DrcRules,
    models: &crate::BodyModels,
    copper: CheckedCopper,
    parts: &CheckParts,
    lines: Option<&[RatLine]>,
    workers: &dyn Workers,
) -> Result<DrcReport, RunError> {
    // A pad or via is one item per piece of its copper: its size on each
    // layer (#2401), and the bare barrel where its ring was removed (#3499).
    let CheckedCopper {
        netted: items,
        no_net,
        rejected: unconverted,
    } = copper;
    let fills = &parts.fills;
    let mut violations = parts.pairs.clone();
    // The keepout check is one job, so it runs beside the two that split.
    let ((of_copper, pours), keepouts) = both_on(
        workers,
        || {
            let pours = PourCopper::new(board, fills.iter(), workers);
            let mut found = pour_violations(&pours, &items, &no_net, workers);
            let lines = lines.map_or_else(
                || {
                    let index = PieceIndex::new(&items);
                    ratsnest_with_copper(board, fills, &items, &index, workers).into()
                },
                Cow::Borrowed,
            );
            found.extend(unconnected(&items, &lines));
            (found, pours)
        },
        || super::keepout::check(board, fills),
    );
    violations.extend(of_copper);
    // Stored source fills against the unplated holes (#4575).
    let marked = fills.source_fills();
    violations.extend(super::stored_fills::hole_violations(board, &pours, marked));
    go_on(workers)?;
    // Solid zones (#4155), in full also after an edit: nothing is built on a
    // board without one.
    let solids =
        super::solid_zones::violations(board, rules, fills.iter(), &items, &no_net, workers);
    violations.extend(solids.violations);
    go_on(workers)?;
    violations.extend(keepouts.violations);
    violations.extend(super::limits::violations(board, rules));
    let (hole_findings, unread_holes) = super::holes::violations(board, rules);
    violations.extend(hole_findings);
    let zones = Zones {
        solids: &solids.solids,
        pours: &pours,
    };
    let edges = super::edge::violations(board, rules, &items, &no_net, &zones, workers);
    let edge_unchecked = match edges {
        Ok(found) => {
            violations.extend(found);
            None
        }
        Err(error) => Some(error),
    };
    go_on(workers)?;
    // The pads' grown mask and paste openings, swept once for the mask
    // checks and both opening lists below (#4335).
    let grown = super::grown::GrownOpenings::of(board);
    violations.extend(super::silk::violations(board, rules));
    violations.extend(super::mask::violations(board, rules, &grown));
    violations.extend(super::courtyard::violations(board, rules));
    violations.extend(super::pockets::violations(board));
    let (outside_rooms, unmeasured) = super::rooms::violations(board);
    violations.extend(outside_rooms);
    let (outside_board, off_unmeasured) = super::outside_board::violations(board);
    violations.extend(outside_board);
    go_on(workers)?;
    let bodies = super::bodies::violations(board, rules, models);
    violations.extend(bodies.violations);
    violations.extend(super::length_groups::violations(board, rules));
    violations.sort_unstable();
    let mut skipped = BoardIndex::build(board).rejected().to_vec();
    skipped.extend(keepouts.bodies);
    // A body the keepout check could not convert either is listed once.
    list_once(&mut skipped, unmeasured);
    list_once(&mut skipped, off_unmeasured);
    // So is a part whose 3D body did not convert (#2939), and a pad or via
    // whose copper pieces or hole did not (#3764).
    list_once(&mut skipped, bodies.rejected);
    list_once(&mut skipped, unconverted);
    list_once(&mut skipped, unread_holes);
    // A solid zone the board index refused is listed once; a teardrop the
    // index does not hold is listed by the solid zone check (#4155).
    list_once(&mut skipped, solids.skipped);
    // A pad whose shape cannot be built is named once, by its fault
    // (#4288), not also as an item that did not convert.
    let unbuildable_pads = super::unbuildable_pads(board);
    // A solder mask opening the mask and silkscreen checks could not build
    // is named, not skipped (#4335); one the fabrication outputs refuse is
    // named once, as that opening.
    let unbuildable_openings = super::unbuildable_openings::unbuildable_openings_in(&grown);
    list_once(&mut skipped, super::silk::unmeasured_mask_openings(&grown));
    skipped.retain(|rejected| {
        !names_unbuildable_pad(rejected, &unbuildable_pads)
            && !names_unbuildable_opening(rejected, &unbuildable_openings)
    });
    Ok(DrcReport {
        rules: rules.clone(),
        violations,
        skipped,
        skipped_keepouts: keepouts.keepouts,
        skipped_drawings: super::drawings::skipped_drawings(board),
        edge_unchecked,
        failed_fills: fills.failed_fills(),
        unbuildable_pads,
        unbuildable_openings,
        unmeasured_lengths: super::length_groups::unmeasured_members(board),
        pending_strings: super::pending_strings::count(board),
        mask_strings: super::mask_strings::unchecked(board),
        stale_stock_lands: super::stale_stock_lands(board),
        source_fills: fills.source_fills().to_vec(),
        unknown_layers: super::unknown_layer_items(board),
    })
}

/// Whether `rejected` is a pad whose solder mask opening `openings` lists
/// as one that cannot be built.
fn names_unbuildable_opening(rejected: &Rejected, openings: &[super::UnbuildableOpening]) -> bool {
    let (ItemRef::Pad { pad, .. } | ItemRef::FreePad(pad)) = rejected.item else {
        return false;
    };
    matches!(rejected.error, GeomError::PadShape(_))
        && openings
            .iter()
            .any(|o| o.pad == pad && o.kind == signex_types::pcb_pad_mask::MaskKind::Solder)
}

/// Whether `rejected` is a pad refused for its shape that `pads` lists.
fn names_unbuildable_pad(rejected: &Rejected, pads: &[super::UnbuildablePad]) -> bool {
    let (ItemRef::Pad { pad, .. } | ItemRef::FreePad(pad)) = rejected.item else {
        return false;
    };
    matches!(rejected.error, GeomError::PadShape(_)) && pads.iter().any(|p| p.pad == pad)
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
pub(crate) fn is_tie_bridge(a: ItemRef, b: ItemRef, ties: &HashSet<Uuid>) -> bool {
    match (a.owner_footprint(), b.owner_footprint()) {
        (Some(fa), Some(fb)) => fa == fb && ties.contains(&fa),
        _ => false,
    }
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

pub(crate) fn check_pair(a: &CopperItem, b: &CopperItem, rules: &DrcRules) -> Option<Violation> {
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
            length_group: None,
            courtyard: None,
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
        length_group: None,
        courtyard: None,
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

/// One violation per link of the ratsnest `lines` of the netted `items`.
fn unconnected(items: &[CopperItem], lines: &[RatLine]) -> Vec<Violation> {
    let mut pads: HashMap<(u32, PointNm), ItemRef> = HashMap::new();
    for pad in items.iter().filter(|c| c.pad_center.is_some()) {
        if let Some(center) = pad.pad_center {
            pads.entry((pad.net, center))
                .and_modify(|held| *held = (*held).min(pad.item))
                .or_insert(pad.item);
        }
    }
    lines
        .iter()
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
                length_group: None,
                courtyard: None,
            }
        })
        .collect()
}
