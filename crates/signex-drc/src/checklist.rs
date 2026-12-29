//! The rules as a live checklist (#2398): what the last run found per
//! written rule, and the board objects a rule applies to (its scope
//! preview).

use std::collections::BTreeMap;

use signex_types::pcb::PcbBoard;

use pcb_geom::{ItemRef, PickKind, collect_copper, layer_mask, no_net_copper};

use crate::solid_zones::solids;
use crate::user_rules::{CopperObject, LimitKind};
use crate::{DrcReport, DrcRules};

/// What one run found for one written rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RuleResult {
    pub violations: usize,
    /// The furthest past its limit: `(measured, required)` in nm.
    pub worst: Option<(i64, i64)>,
}

impl RuleResult {
    /// How far the worst finding is past its limit, negative; `None` with
    /// no finding.
    pub fn margin_nm(&self) -> Option<i64> {
        self.worst
            .map(|(measured, required)| -(measured - required).abs())
    }
}

impl DrcReport {
    /// The findings of each written rule, by rule id (`user::<name>`).
    pub fn rule_results(&self) -> BTreeMap<String, RuleResult> {
        let mut out: BTreeMap<String, RuleResult> = BTreeMap::new();
        for v in &self.violations {
            let Some(rule) = &v.rule else {
                continue;
            };
            let entry = out.entry(rule.clone()).or_default();
            entry.violations += 1;
            let past = (v.measured_nm - v.required_nm).abs();
            if entry.worst.is_none_or(|(m, r)| past > (m - r).abs()) {
                entry.worst = Some((v.measured_nm, v.required_nm));
            }
        }
        out
    }
}

impl DrcRules {
    /// The first net of `board` written rule `name` takes in: the net a
    /// "Why this value?" sample is shown for.
    pub fn first_net_of(&self, board: &PcbBoard, name: &str) -> Option<u32> {
        let scoped = self.user.iter().find(|s| s.rule.name == name)?;
        board
            .nets
            .iter()
            .map(|n| n.number)
            .find(|&net| scoped.covers_net(net))
    }

    /// [`Self::first_net_of`], and for a class-pair rule (#2398) the first
    /// net across from it, so "Why this value?" resolves the pair.
    pub fn first_pair_of(&self, board: &PcbBoard, name: &str) -> Option<(u32, Option<u32>)> {
        let scoped = self.user.iter().find(|s| s.rule.name == name)?;
        let nets = || board.nets.iter().map(|n| n.number);
        if !scoped.is_pair_scope() {
            return nets()
                .find(|&net| scoped.covers_net(net))
                .map(|net| (net, None));
        }
        nets().find_map(|net| {
            nets()
                .find(|&other| scoped.covers_partner(net, Some(other)))
                .map(|other| (net, Some(other)))
        })
    }

    /// The copper items written rule `name` applies to on `board`: tracks
    /// for a width rule, vias for a via rule, pads and vias for a hole rule,
    /// all copper for an edge rule (zones, drawings, strings and copper of
    /// no net among it, #4314), and for a clearance rule what the check
    /// holds to it (#4325): without an object pair the tracks, pads, vias,
    /// copper drawings, solid zones and copper of no net (drawings and
    /// strings among it),
    /// with one only the items of the kinds it names (a zone is none), on
    /// its nets and layers; a pour is held to its own clearance and is not
    /// listed. For a board-wide silkscreen, mask, paste or
    /// courtyard rule, the items that rule measures. `None` when no rule has
    /// that name.
    pub fn scope_items(&self, board: &PcbBoard, name: &str) -> Option<Vec<ItemRef>> {
        let scoped = self.user.iter().find(|s| s.rule.name == name)?;
        let rule = &scoped.rule;
        let sets = |kinds: &[LimitKind]| kinds.iter().any(|&k| rule.limit(k).is_some());
        let clearance = rule.limit(LimitKind::MinClearance).is_some();
        let wants = |object: CopperObject| {
            let clearance = clearance && scoped.may_pair(Some(object));
            let width = object == CopperObject::Track
                && sets(&[LimitKind::MinTrackWidth, LimitKind::MaxTrackWidth]);
            let via = object == CopperObject::Via
                && sets(&[
                    LimitKind::MinViaDiameter,
                    LimitKind::MinViaDrill,
                    LimitKind::MinViaPadGap,
                ]);
            let hole = object != CopperObject::Track
                && sets(&[
                    LimitKind::MinHoleSize,
                    LimitKind::MaxHoleSize,
                    LimitKind::MinAnnularRing,
                    LimitKind::MinHoleToHole,
                ]);
            clearance || width || via || hole
        };
        let edge = sets(&[LimitKind::MinEdgeClearance]);
        let covers = |net, layers| scoped.covers(net, self.on_board(layers));
        let mut items: Vec<ItemRef> = collect_copper(board)
            .into_iter()
            // An item of no object kind (a footprint's copper drawing on a
            // net, #2912) falls under a clearance rule with no pair.
            .filter(|c| {
                edge || CopperObject::of(&c.item).map_or(clearance && scoped.may_pair(None), wants)
            })
            .filter(|c| covers(c.net, c.layers))
            .map(|c| c.item)
            .collect();
        if edge || clearance {
            // A clearance rule measures copper of no net and solid zones
            // too (#2515, #4155), by the same object matching (#4325); a
            // pour is held to its own clearance, so only an edge rule lists
            // it.
            let more = beyond_netted_copper(board, edge).into_iter();
            items.extend(
                more.filter(|(item, ..)| edge || scoped.may_pair(CopperObject::of(item)))
                    .filter(|&(_, net, layers)| covers(net, layers))
                    .map(|(item, ..)| item),
            );
        }
        items.extend(off_copper_items(board, &sets));
        items.sort_unstable();
        items.dedup();
        Some(items)
    }
}

/// The copper the edge and clearance checks measure besides the netted
/// items (#4314, #4325), each with its net and layers: copper of no net and
/// solid zones, and with `pours` the filling pours (the edge check's only).
/// A pour is listed without computing its fill, which is too slow for a
/// preview, so one whose fill comes out empty is listed too. A pour with its
/// own edge clearance is held to that, not to the rule (#4380), so it is out.
fn beyond_netted_copper(board: &PcbBoard, pours: bool) -> Vec<(ItemRef, u32, u32)> {
    let no_net = no_net_copper(board).into_iter();
    let solids = solids(board).0.into_iter();
    let pours = (board.zones.iter()).filter(|zone| {
        pours && zone.is_filling_pour() && zone.pour_edge_clearance_mm().is_none()
    });
    no_net
        .map(|c| (c.item, c.net, c.layers))
        .chain(solids.map(|s| (s.item, s.net, s.layers)))
        .chain(pours.filter_map(|zone| {
            let layers = layer_mask(std::iter::once(zone.layer.as_str()));
            let item = ItemRef::Zone {
                zone: zone.uuid,
                kind: PickKind::Polygons,
            };
            (layers != 0).then_some((item, zone.net, layers))
        }))
        .collect()
}

/// What a board-wide silkscreen, mask, paste or courtyard rule applies to:
/// the owners of the silkscreen, the mask openings, the tracks with a
/// manual paste expansion, the parts with a courtyard, the parts that may
/// have a 3D body.
fn off_copper_items(board: &PcbBoard, sets: &dyn Fn(&[LimitKind]) -> bool) -> Vec<ItemRef> {
    let mut out = Vec::new();
    if sets(&[LimitKind::MinSilkToPad, LimitKind::MinSilkToSilk]) {
        out.extend(crate::silk::silk_pieces(board).into_iter().map(|p| p.owner));
    }
    let mask = [
        LimitKind::MinMaskSliver,
        LimitKind::MinMaskExpansion,
        LimitKind::MaxMaskExpansion,
    ];
    if sets(&mask) {
        let grown = crate::grown::GrownOpenings::of(board);
        out.extend(
            crate::mask::openings(board, &grown)
                .into_iter()
                .map(|p| p.owner),
        );
    }
    if sets(&[LimitKind::MinPasteExpansion, LimitKind::MaxPasteExpansion]) {
        let manual =
            |s: &&signex_types::pcb::Segment| s.attributes.paste_mask.manual_mm().is_some();
        out.extend(
            board
                .segments
                .iter()
                .filter(manual)
                .map(|s| ItemRef::Track(s.uuid)),
        );
    }
    if sets(&[LimitKind::MinCourtyardGap]) {
        out.extend(crate::courtyard::parts(board).map(ItemRef::Footprint));
    }
    if sets(&[LimitKind::MaxComponentHeight, LimitKind::MinBodyClearance]) {
        out.extend(crate::bodies::parts(board).map(ItemRef::Footprint));
    }
    out
}
