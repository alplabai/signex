//! Solid zones against other copper (#4155): a Fill, a Solid Region or a
//! teardrop (a copper zone that is neither a pour nor a rule area) is
//! copper of its net, written whole to the Gerbers. It is checked for
//! `Short` and `Clearance` as tracks and pads are: against other nets'
//! copper at the clearance the rules ask between the two nets, copper of
//! its own net left alone, and two pieces of no net never a pair (#2515).
//! Against a pour's fill it is held to the pour's clearance, the gap the
//! fill keeps from it. See `docs/architecture/pcb-drc.md`, "Zones".

use std::collections::BTreeSet;

use pcb_geom::{
    CopperItem, FillIndex, GeomError, ItemRef, PickKind, PointNm, Polygon, Rejected, Workers,
    ZoneFill, layer_mask, normalised, zone_area,
};
use signex_types::pcb::{PcbBoard, Zone};

use crate::check::Findings;
use crate::pours::{Pour, finding, pours};
use crate::{DrcRules, Violation};

/// What the solid zone check found, the solid zones it read and those it
/// could not check.
pub(crate) struct Checked {
    pub(crate) violations: Vec<Violation>,
    pub(crate) solids: Vec<Solid>,
    pub(crate) skipped: Vec<Rejected>,
}

/// One solid zone: its identity, net, copper layers and the pieces of its
/// area under the non-zero rule, the copper the Gerbers write.
pub(crate) struct Solid {
    pub(crate) item: ItemRef,
    pub(crate) net: u32,
    pub(crate) layers: u32,
    pub(crate) pieces: Vec<Polygon>,
}

/// The board's solid zones and the pours' fills on their layers.
struct Areas<'a> {
    solids: Vec<Solid>,
    pours: Vec<Pour<'a>>,
    /// How far a pair is looked for.
    reach: i64,
}

/// The shorts and clearance violations of the board's solid zones against
/// the netted copper `items`, the copper of no net `no_net`, each other and
/// the pours' `fills`. A board with no solid zone builds no index: its cost
/// is one pass over the zones, the rule-area test lowercasing the fill type
/// and layer name of each zone that is not a pour.
pub(crate) fn violations<'a>(
    board: &PcbBoard,
    rules: &DrcRules,
    fills: impl IntoIterator<Item = &'a ZoneFill>,
    items: &[CopperItem],
    no_net: &[CopperItem],
    workers: &dyn Workers,
) -> Checked {
    let (solids, skipped) = solids(board);
    if solids.is_empty() {
        return Checked {
            violations: Vec::new(),
            solids,
            skipped,
        };
    }
    let on = solids.iter().fold(0, |mask, s| mask | s.layers);
    let pours: Vec<Pour<'_>> = pours(board, fills)
        .into_iter()
        .filter(|p| p.fill.layers & on != 0)
        .collect();
    let reach = reach(rules, &solids, items, &pours);
    let areas = Areas {
        solids,
        pours,
        reach,
    };
    let mut found = Findings::default();
    against_copper(
        &areas,
        rules,
        items.iter().chain(no_net),
        &mut found,
        workers,
    );
    against_areas(&areas, rules, &mut found, workers);
    Checked {
        violations: found.found,
        solids: areas.solids,
        skipped,
    }
}

/// Each piece of `copper` against the solid zones of other nets, over an
/// index of the solid zones alone.
fn against_copper<'c>(
    areas: &Areas<'_>,
    rules: &DrcRules,
    copper: impl Iterator<Item = &'c CopperItem>,
    found: &mut Findings,
    workers: &dyn Workers,
) {
    let solids = &areas.solids;
    let index = FillIndex::new(
        solids.iter().map(|s| (s.layers, s.pieces.as_slice())),
        workers,
    );
    for copper in copper {
        let gaps = index.near_shape(&copper.shape, copper.layers, areas.reach, |i| {
            solids[i].net != copper.net
        });
        for gap in gaps {
            let solid = &solids[gap.fill];
            let layers = copper.layers & solid.layers;
            let (side, area) = ((copper.item, copper.net), (solid.item, solid.net));
            let required = rules.required_between_sides(side, area, layers);
            found.keep(finding(side, area, layers, required, &gap));
        }
    }
}

/// Each solid zone against the solid zones of other nets, and against the
/// fills of the pours that keep clear of it; two fills are the pour
/// check's. The index holds the solid zones first, then the fills.
fn against_areas(areas: &Areas<'_>, rules: &DrcRules, found: &mut Findings, workers: &dyn Workers) {
    let (solids, pours) = (&areas.solids, &areas.pours);
    let count = solids.len();
    if count < 2 && pours.is_empty() {
        return;
    }
    let index = FillIndex::new(
        (solids.iter())
            .map(|s| (s.layers, s.pieces.as_slice()))
            .chain(
                pours
                    .iter()
                    .map(|p| (p.fill.layers, p.fill.pieces.as_slice())),
            ),
        workers,
    );
    let pairs = index.near_pairs(
        areas.reach,
        |a, b| {
            a < count
                && match b.checked_sub(count) {
                    None => solids[a].net != solids[b].net,
                    Some(p) => pours[p].clears(solids[a].net),
                }
        },
        workers,
    );
    for (a, gap) in pairs {
        let solid = &solids[a];
        let side = (solid.item, solid.net);
        let (area, layers, required) = match gap.fill.checked_sub(count) {
            None => {
                let other = &solids[gap.fill];
                let (area, layers) = ((other.item, other.net), solid.layers & other.layers);
                let required = rules.required_between_sides(side, area, layers);
                (area, layers, required)
            }
            Some(p) => {
                let pour = &pours[p];
                let layers = solid.layers & pour.fill.layers;
                ((pour.item, pour.fill.net), layers, (pour.clearance, None))
            }
        };
        found.keep(finding(side, area, layers, required, &gap));
    }
}

/// The board's solid zones on a copper layer, in board order, and those
/// whose outline or a usable hole does not convert, to be listed among the
/// items not checked. A Fill or a Solid Region is named by its pick kind; a
/// teardrop, which the selection index does not hold, as `Other`, as the
/// board extent names it. A zone of fewer than three corners has no area
/// and is left out, as the board index leaves it out. The area is taken
/// under the non-zero rule, as the Gerbers write it, so a self-crossing
/// outline holds all it encloses; an area that holds no copper (corners on
/// one line) converts but is left out, not listed: there is nothing to check.
pub(crate) fn solids(board: &PcbBoard) -> (Vec<Solid>, Vec<Rejected>) {
    let (mut solids, mut skipped) = (Vec::new(), Vec::new());
    let zones = (board.zones.iter()).filter(|zone| !zone.is_pour() && !zone.is_rule_area());
    for zone in zones {
        let layers = layer_mask(std::iter::once(zone.layer.as_str()));
        if layers == 0 || zone.outline.len() < 3 {
            continue;
        }
        let item = ItemRef::Zone {
            zone: zone.uuid,
            kind: PickKind::of_zone(zone).unwrap_or(PickKind::Other),
        };
        match zone_area(zone) {
            Some(area) => {
                let pieces = normalised(vec![area]);
                if !pieces.is_empty() {
                    solids.push(Solid {
                        item,
                        net: zone.net,
                        layers,
                        pieces,
                    });
                }
            }
            None => skipped.push(Rejected {
                item,
                error: unconverted(zone),
            }),
        }
    }
    (solids, skipped)
}

/// Why `zone`'s area does not convert: the first corner of its outline the
/// geometry cannot hold, else one of a hole's.
fn unconverted(zone: &Zone) -> GeomError {
    let mut outline = zone.outline.iter();
    let error = outline.find_map(|&p| PointNm::from_mm(p, "zone.outline").err());
    error.unwrap_or(GeomError::Unrepresentable("zone.hole"))
}

/// How far a solid zone's pairs are looked for: the widest clearance the
/// rules ask for any net of the solid zones and the copper, no net
/// included, and the widest pour clearance.
fn reach(rules: &DrcRules, solids: &[Solid], items: &[CopperItem], pours: &[Pour<'_>]) -> i64 {
    let nets: BTreeSet<u32> = (solids.iter().map(|s| s.net))
        .chain(items.iter().map(|c| c.net))
        .chain([0])
        .collect();
    let widest = nets.into_iter().map(|net| rules.reach_of(net)).max();
    pours
        .iter()
        .map(|p| p.clearance)
        .fold(widest.unwrap_or(0), i64::max)
}
