//! The fills of a board computed from the fills of an earlier version of it
//! (#3957): the pours `zones_affected_by` names fill again, in fill order,
//! and every other pour keeps its fill. The result is the same as
//! [`zone_fills`] of the new board.

use std::collections::BTreeSet;

use signex_types::pcb::PcbBoard;

use super::affected::zones_affected_by;
use super::plan::Before;
use super::{
    EdgeGaps, FillPlan, MissingFills, ZoneFills, pour_fill_order, zone_fills_keeping_edges,
};
use crate::workers::{OneWorker, Workers};

/// The fills of every pour of `after`, as [`super::zone_fills`] gives them,
/// from `before_fills`, which must be [`super::zone_fills`] of `before`: only
/// the pours the change from `before` can reach fill again. A change every
/// pour reads (an outline, a pour, a rule, a part's cutout: `changes`) fills
/// them all. The fills keep no edge gap (#4299, [`EdgeGaps`]).
pub fn zone_fills_after(
    before: &PcbBoard,
    before_fills: &ZoneFills,
    after: &PcbBoard,
) -> ZoneFills {
    zone_fills_after_keeping_edges(before, before_fills, after, &EdgeGaps::none())
}

/// [`zone_fills_after`] with each pour kept the edge gap `gaps` gives it
/// (#4299). `before_fills` must have been made with the same gaps; when the
/// gaps change, fill every pour again instead.
pub fn zone_fills_after_keeping_edges(
    before: &PcbBoard,
    before_fills: &ZoneFills,
    after: &PcbBoard,
    gaps: &EdgeGaps,
) -> ZoneFills {
    zone_fills_after_keeping_edges_on(before, before_fills, after, gaps, &OneWorker)
        .and_then(Result::ok)
        .unwrap_or_else(|| zone_fills_keeping_edges(after, gaps))
}

/// [`zone_fills_after`] with the layers filled on `workers`; `None` when
/// every pour must fill again, which is left to the caller (#4139).
///
/// # Errors
///
/// [`MissingFills`] when `workers` did not run every part.
pub fn zone_fills_after_on(
    before: &PcbBoard,
    before_fills: &ZoneFills,
    after: &PcbBoard,
    workers: &dyn Workers,
) -> Option<Result<ZoneFills, MissingFills>> {
    zone_fills_after_keeping_edges_on(before, before_fills, after, &EdgeGaps::none(), workers)
}

/// [`zone_fills_after_on`] with the edge gaps of
/// [`zone_fills_after_keeping_edges`].
///
/// # Errors
///
/// [`MissingFills`] when `workers` did not run every part.
pub fn zone_fills_after_keeping_edges_on(
    before: &PcbBoard,
    before_fills: &ZoneFills,
    after: &PcbBoard,
    gaps: &EdgeGaps,
    workers: &dyn Workers,
) -> Option<Result<ZoneFills, MissingFills>> {
    let affected = zones_affected_by(before, after)?;
    refill_on(before, before_fills, after, &affected, gaps, workers)
}

/// The fills of `after` with the pours in `affected` filled again, from
/// their fills of `before`, and every other pour taken from `before_fills`;
/// `None` when `before_fills` holds no result for one of those (they are not
/// the fills of this board's pours).
fn refill_on(
    before: &PcbBoard,
    before_fills: &ZoneFills,
    after: &PcbBoard,
    affected: &BTreeSet<usize>,
    gaps: &EdgeGaps,
    workers: &dyn Workers,
) -> Option<Result<ZoneFills, MissingFills>> {
    let order = pour_fill_order(after);
    let kept = |index: usize| {
        if affected.contains(&index) {
            return None;
        }
        let uuid = after.zones[index].uuid;
        if let Some(fill) = before_fills.of(index) {
            return (fill.zone == uuid).then_some(Ok(fill));
        }
        (before_fills.unfilled.iter())
            .find(|(at, id, _)| *at == index && *id == uuid)
            .map(|(_, _, why)| Err(*why))
    };
    let complete = order
        .iter()
        .all(|&index| affected.contains(&index) || kept(index).is_some());
    complete.then(|| {
        let plan = FillPlan::of(after, order, true).with_edge_gaps(gaps.clone());
        let before = Before {
            board: before,
            fills: before_fills,
        };
        plan.fill_keeping_on(
            workers,
            |index| kept(index).map(|r| r.cloned()),
            Some(before),
        )
    })
}

#[cfg(test)]
#[path = "refill_tests.rs"]
mod tests;
