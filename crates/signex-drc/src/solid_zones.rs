//! Solid zones against other copper (#4155): a Fill or a Solid Region (a
//! copper zone that is neither a pour nor a rule area) is copper of its
//! net, written whole to the Gerbers. It is checked for `Short` and
//! `Clearance` as tracks and pads are: against other nets' copper at the
//! clearance the rules ask between the two nets, copper of its own net
//! left alone, and two pieces of no net never a pair (#2515). Against a
//! pour's fill it is held to the pour's clearance, the gap the fill keeps
//! from it. See `docs/architecture/pcb-drc.md`, "Zones".

use std::collections::BTreeSet;

use pcb_geom::{
    CopperItem, FillIndex, ItemRef, PickKind, Polygon, ZoneFill, layer_mask, zone_area,
};
use signex_types::pcb::PcbBoard;

use crate::check::Findings;
use crate::pours::{Pour, finding, pours};
use crate::{DrcRules, Violation};

/// One solid zone: its identity, net, copper layers and area.
struct Solid {
    item: ItemRef,
    net: u32,
    layers: u32,
    area: Polygon,
}

/// The board's solid zones and the pours' fills on their layers, indexed
/// together: the solid zones first, then the fills.
struct Areas<'a> {
    solids: Vec<Solid>,
    pours: Vec<Pour<'a>>,
    index: FillIndex,
    /// How far a pair is looked for.
    reach: i64,
}

/// The shorts and clearance violations of the board's solid zones against
/// the netted copper `items`, the copper of no net `no_net`, each other and
/// the pours' `fills`. A board with no solid zone costs one pass over its
/// zones: no index is built and nothing is allocated.
pub(crate) fn violations<'a>(
    board: &PcbBoard,
    rules: &DrcRules,
    fills: impl IntoIterator<Item = &'a ZoneFill>,
    items: &[CopperItem],
    no_net: &[CopperItem],
) -> Vec<Violation> {
    let solids = solids(board);
    if solids.is_empty() {
        return Vec::new();
    }
    let on = solids.iter().fold(0, |mask, s| mask | s.layers);
    let pours: Vec<Pour<'_>> = pours(board, fills)
        .into_iter()
        .filter(|p| p.fill.layers & on != 0)
        .collect();
    let index = FillIndex::new(
        (solids.iter())
            .map(|s| (s.layers, std::slice::from_ref(&s.area)))
            .chain(
                pours
                    .iter()
                    .map(|p| (p.fill.layers, p.fill.pieces.as_slice())),
            ),
    );
    let reach = reach(rules, &solids, items, &pours);
    let areas = Areas {
        solids,
        pours,
        index,
        reach,
    };
    let mut found = Findings::default();
    against_copper(&areas, rules, items.iter().chain(no_net), &mut found);
    against_areas(&areas, rules, &mut found);
    found.found
}

/// Each piece of `copper` against the solid zones of other nets.
fn against_copper<'c>(
    areas: &Areas<'_>,
    rules: &DrcRules,
    copper: impl Iterator<Item = &'c CopperItem>,
    found: &mut Findings,
) {
    let solids = &areas.solids;
    for copper in copper {
        let gaps = areas
            .index
            .near_shape(&copper.shape, copper.layers, areas.reach, |i| {
                i < solids.len() && solids[i].net != copper.net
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
/// check's.
fn against_areas(areas: &Areas<'_>, rules: &DrcRules, found: &mut Findings) {
    let (solids, pours) = (&areas.solids, &areas.pours);
    let count = solids.len();
    let pairs = areas.index.near_pairs(areas.reach, |a, b| {
        a < count
            && match b.checked_sub(count) {
                None => solids[a].net != solids[b].net,
                Some(p) => pours[p].clears(solids[a].net),
            }
    });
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

/// The board's solid zones on a copper layer whose area converts, in board
/// order. A Fill or Region whose outline does not convert is listed among
/// the items not checked by the board index.
fn solids(board: &PcbBoard) -> Vec<Solid> {
    (board.zones.iter())
        .filter(|zone| !zone.is_pour() && !zone.is_rule_area())
        .filter_map(|zone| {
            let layers = layer_mask(std::iter::once(zone.layer.as_str()));
            if layers == 0 {
                return None;
            }
            let area = zone_area(zone).filter(|a| a.outer.len() >= 3)?;
            let kind = PickKind::of_zone(zone).unwrap_or(PickKind::Regions);
            Some(Solid {
                item: ItemRef::Zone {
                    zone: zone.uuid,
                    kind,
                },
                net: zone.net,
                layers,
                area,
            })
        })
        .collect()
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
