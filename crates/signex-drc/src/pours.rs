//! Pour fills against other copper (#3616): each pour's fill is copper of
//! the pour's net, checked for `Short` and `Clearance` against the copper of
//! other nets on its layer (copper of no net included, every net for a
//! pour of no net) and against the fills of other pours, at the pour's own
//! clearance (`Zone::pour_clearance_mm`, the gap the fill keeps). See
//! `docs/architecture/pcb-drc.md`, "Zones".

use pcb_geom::{
    CopperItem, FillGap, FillIndex, ItemRef, PickKind, Workers, ZoneFill, mm_to_nm,
    pour_fill_order, results_on,
};
use signex_types::pcb::PcbBoard;

use crate::check::Findings;
use crate::{Violation, ViolationKind};

/// How many pieces of copper one job looks at: a small board is one job.
const COPPER_PER_JOB: usize = 256;

/// One fill and what the check holds it to.
struct Pour<'a> {
    fill: &'a ZoneFill,
    item: ItemRef,
    /// The gap its fill keeps from other nets' copper, nm.
    clearance: i64,
    /// Its place in the fill order.
    rank: usize,
}

impl Pour<'_> {
    /// Whether the fill keeps clear of copper of `net`: any net but its
    /// own, and every net for a pour of no net.
    fn clears(&self, net: u32) -> bool {
        self.fill.net == 0 || net != self.fill.net
    }
}

/// The shorts and clearance violations of the pours' `fills` against the
/// netted copper `items`, the copper of no net `no_net`, and each other; the
/// copper is looked at in groups on `workers` (#4138).
pub(crate) fn pour_violations<'a>(
    board: &PcbBoard,
    fills: impl IntoIterator<Item = &'a ZoneFill>,
    items: &[CopperItem],
    no_net: &[CopperItem],
    workers: &dyn Workers,
) -> Vec<Violation> {
    let pours = pours(board, fills);
    if pours.is_empty() {
        return Vec::new();
    }
    let index = FillIndex::new(
        pours
            .iter()
            .map(|p| (p.fill.layers, p.fill.pieces.as_slice())),
    );
    let reach = pours.iter().map(|p| p.clearance).max().unwrap_or(0);
    let mut found = Findings::default();
    let copper: Vec<&CopperItem> = items.iter().chain(no_net).collect();
    let groups: Vec<&[&CopperItem]> = copper.chunks(COPPER_PER_JOB).collect();
    let by_group = results_on(workers, groups.len(), |at| {
        (groups[at].iter())
            .flat_map(|copper| copper_findings(copper, &pours, &index, reach))
            .collect::<Vec<Violation>>()
    });
    // Kept in the copper's order: of two equally bad findings of a pair the
    // first stays.
    for violation in by_group.into_iter().flatten() {
        found.keep(Some(violation));
    }
    // Of two pours, the one that fills second keeps its clearance from the
    // first (a pour of no net from every other).
    let later = |a: usize, b: usize| {
        if pours[a].rank > pours[b].rank {
            (a, b)
        } else {
            (b, a)
        }
    };
    let pairs = index.near_pairs(reach, |a, b| {
        let (second, first) = later(a, b);
        pours[second].clears(pours[first].fill.net)
    });
    for (a, gap) in pairs {
        let (second, _) = later(a, gap.fill);
        let (one, other) = (&pours[a], &pours[gap.fill]);
        let layers = one.fill.layers & other.fill.layers;
        let side = (one.item, one.fill.net);
        found.keep(finding(side, other, layers, pours[second].clearance, &gap));
    }
    found.found
}

/// The findings of one piece of `copper` against the `pours` within `reach`.
fn copper_findings(
    copper: &CopperItem,
    pours: &[Pour<'_>],
    index: &FillIndex,
    reach: i64,
) -> Vec<Violation> {
    let gaps = index.near_shape(&copper.shape, copper.layers, reach, |i| {
        pours[i].clears(copper.net)
    });
    gaps.iter()
        .filter_map(|gap| {
            let pour = &pours[gap.fill];
            let side = (copper.item, copper.net);
            let layers = copper.layers & pour.fill.layers;
            finding(side, pour, layers, pour.clearance, gap)
        })
        .collect()
}

/// The fills of `fills` with the pour each belongs to, in the list's order.
/// `Zone::pour_clearance_mm` is always a positive length (a negative, 0 or
/// NaN value falls through to the next in its chain). A fill is not
/// measured when the board has no such pour, or the clearance is beyond
/// what the geometry holds (over 1 km); `zone_fills` gives such a pour no
/// fill (`Unfilled::Clearance`, which Properties shows), so a run of the
/// board never meets one.
fn pours<'a>(board: &PcbBoard, fills: impl IntoIterator<Item = &'a ZoneFill>) -> Vec<Pour<'a>> {
    let order = pour_fill_order(board);
    fills
        .into_iter()
        .filter_map(|fill| {
            let index = board.zones.iter().position(|z| z.uuid == fill.zone)?;
            let zone = &board.zones[index];
            let clearance = mm_to_nm(zone.pour_clearance_mm(board), "zone.clearance").ok()?;
            Some(Pour {
                fill,
                item: ItemRef::Zone {
                    zone: fill.zone,
                    kind: PickKind::of_zone(zone).unwrap_or(PickKind::Polygons),
                },
                clearance,
                rank: order.iter().position(|&i| i == index).unwrap_or(usize::MAX),
            })
        })
        .collect()
}

/// The finding between `side` (an item and its net) and `pour`'s fill, at
/// the gap `gap`, when it touches or is closer than `required`.
fn finding(
    (item, net): (ItemRef, u32),
    pour: &Pour<'_>,
    layers: u32,
    required: i64,
    gap: &FillGap,
) -> Option<Violation> {
    let (kind, measured, at) = if gap.touches {
        (ViolationKind::Short, 0, gap.at)
    } else {
        let separation = gap.separation.filter(|s| s.is_under(required))?;
        // Rounding down can only land under the rule here, never on it.
        let measured = separation.distance_nm().min(required - 1);
        (ViolationKind::Clearance, measured, separation.midpoint())
    };
    let (items, nets) = if item <= pour.item {
        (vec![item, pour.item], (net, pour.fill.net))
    } else {
        (vec![pour.item, item], (pour.fill.net, net))
    };
    Some(Violation {
        kind,
        items,
        nets,
        layers,
        at,
        measured_nm: measured,
        required_nm: required,
        keepout: None,
        rule: None,
    })
}
