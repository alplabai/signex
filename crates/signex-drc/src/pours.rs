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
pub(crate) struct Pour<'a> {
    pub(crate) fill: &'a ZoneFill,
    pub(crate) item: ItemRef,
    /// The gap its fill keeps from other nets' copper, nm.
    pub(crate) clearance: i64,
    /// Its own board-edge clearance (#4380), nm, in place of the edge
    /// rule; 0 when it keeps none or the value does not convert, as the
    /// fill reads it.
    pub(crate) edge_clearance: Option<i64>,
    /// Its place in the fill order.
    rank: usize,
}

impl Pour<'_> {
    /// Whether the fill keeps clear of copper of `net`: any net but its
    /// own, and every net for a pour of no net.
    pub(crate) fn clears(&self, net: u32) -> bool {
        self.fill.net == 0 || net != self.fill.net
    }
}

/// The pours' fills and the index their edges are looked up in, built once
/// for the pour check and the board-edge check (#4257).
pub(crate) struct PourCopper<'a> {
    pub(crate) pours: Vec<Pour<'a>>,
    pub(crate) index: FillIndex,
}

impl<'a> PourCopper<'a> {
    pub(crate) fn new(
        board: &PcbBoard,
        fills: impl IntoIterator<Item = &'a ZoneFill>,
        workers: &dyn Workers,
    ) -> Self {
        let pours = pours(board, fills);
        let index = FillIndex::new(
            pours
                .iter()
                .map(|p| (p.fill.layers, p.fill.pieces.as_slice())),
            workers,
        );
        PourCopper { pours, index }
    }
}

/// The shorts and clearance violations of the pours' fills against the
/// netted copper `items`, the copper of no net `no_net`, and each other; the
/// copper is looked at in groups on `workers` (#4138).
pub(crate) fn pour_violations(
    PourCopper { pours, index }: &PourCopper<'_>,
    items: &[CopperItem],
    no_net: &[CopperItem],
    workers: &dyn Workers,
) -> Vec<Violation> {
    if pours.is_empty() {
        return Vec::new();
    }
    let reach = pours.iter().map(|p| p.clearance).max().unwrap_or(0);
    let mut found = Findings::default();
    let copper: Vec<&CopperItem> = items.iter().chain(no_net).collect();
    let groups: Vec<&[&CopperItem]> = copper.chunks(COPPER_PER_JOB).collect();
    let by_group = results_on(workers, groups.len(), |at| {
        (groups[at].iter())
            .flat_map(|copper| copper_findings(copper, pours, index, reach))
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
    let pairs = index.near_pairs(
        reach,
        |a, b| {
            let (second, first) = later(a, b);
            pours[second].clears(pours[first].fill.net)
        },
        workers,
    );
    for (a, gap) in pairs {
        let (second, _) = later(a, gap.fill);
        let (one, other) = (&pours[a], &pours[gap.fill]);
        let layers = one.fill.layers & other.fill.layers;
        let (side, area) = ((one.item, one.fill.net), (other.item, other.fill.net));
        let required = (pours[second].clearance, None);
        found.keep(finding(side, area, layers, required, &gap));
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
            let area = (pour.item, pour.fill.net);
            finding(side, area, layers, (pour.clearance, None), gap)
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
pub(crate) fn pours<'a>(
    board: &PcbBoard,
    fills: impl IntoIterator<Item = &'a ZoneFill>,
) -> Vec<Pour<'a>> {
    let order = pour_fill_order(board);
    fills
        .into_iter()
        .filter_map(|fill| {
            let index = board.zones.iter().position(|z| z.uuid == fill.zone)?;
            let zone = &board.zones[index];
            let clearance = mm_to_nm(zone.pour_clearance_mm(board), "zone.clearance").ok()?;
            let edge_clearance = (zone.pour_edge_clearance_mm())
                .map(|mm| mm_to_nm(mm, "zone.edge_clearance").unwrap_or(0));
            Some(Pour {
                edge_clearance,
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

/// The finding between `side` and `area` (each an item and its net), at
/// the gap `gap` to the area's copper (a fill, or a solid zone, #4155),
/// when they touch or are closer than `required`; a clearance finding
/// names `rule`, the written rule that set `required`.
pub(crate) fn finding(
    (item, net): (ItemRef, u32),
    (area, area_net): (ItemRef, u32),
    layers: u32,
    (required, rule): (i64, Option<String>),
    gap: &FillGap,
) -> Option<Violation> {
    let (kind, measured, at, rule) = if gap.touches {
        (ViolationKind::Short, 0, gap.at, None)
    } else {
        let separation = gap.separation.filter(|s| s.is_under(required))?;
        // Rounding down can only land under the rule here, never on it.
        let measured = separation.distance_nm().min(required - 1);
        let at = separation.midpoint();
        (ViolationKind::Clearance, measured, at, rule)
    };
    let (items, nets) = if item <= area {
        (vec![item, area], (net, area_net))
    } else {
        (vec![area, item], (area_net, net))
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
        rule,
        length_group: None,
        courtyard: None,
    })
}
