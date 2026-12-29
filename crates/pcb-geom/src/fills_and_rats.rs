//! A board's pour fills, ratsnest and connection counts in one pass (#3971):
//! the work the app's board job runs off the update loop. The pours are
//! refilled from a base board when one is given (#3957), else filled whole;
//! the lines run through those fills and the counts read the lines and
//! which pours failed to fill.

use signex_types::pcb::PcbBoard;

use crate::{
    ConnectionCounts, EdgeGaps, FillPlan, OneWorker, PieceIndex, RatLine, Workers, ZoneFills,
    collect_copper,
};

/// What one pass over a board found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FillsAndRats {
    pub fills: ZoneFills,
    pub lines: Vec<RatLine>,
    pub counts: ConnectionCounts,
}

/// The fills, lines and counts of `board`. With `base` (an earlier board
/// and its fills) only the pours the changes can reach are filled again
/// ([`crate::zone_fills_after`]); without, every pour is.
pub fn fills_and_rats(board: &PcbBoard, base: Option<(&PcbBoard, &ZoneFills)>) -> FillsAndRats {
    fills_and_rats_on(board, base, &OneWorker)
}

/// [`fills_and_rats`] with its independent parts run on `workers` (#4139):
/// the same result whatever their number.
pub fn fills_and_rats_on(
    board: &PcbBoard,
    base: Option<(&PcbBoard, &ZoneFills)>,
    workers: &dyn Workers,
) -> FillsAndRats {
    fills_and_rats_keeping_edges_on(board, base, &EdgeGaps::none(), workers)
}

/// [`fills_and_rats_on`] with each pour kept the edge gap `gaps` gives it
/// (#4299); the fills of `base` must have been made with the same gaps.
pub fn fills_and_rats_keeping_edges_on(
    board: &PcbBoard,
    base: Option<(&PcbBoard, &ZoneFills)>,
    gaps: &EdgeGaps,
    workers: &dyn Workers,
) -> FillsAndRats {
    let refill = |(before, fills): (&PcbBoard, &ZoneFills)| {
        crate::zone_fills_after_keeping_edges_on(before, fills, board, gaps, workers)
    };
    let fills = base
        .and_then(refill)
        .unwrap_or_else(|| (FillPlan::new(board).with_edge_gaps(gaps.clone())).fill_on(workers))
        // `workers` lost a part of the fills.
        .unwrap_or_else(|_| crate::zone_fills_keeping_edges(board, gaps));
    let copper = collect_copper(board);
    let lines =
        crate::ratsnest_with_copper(board, &fills, &copper, &PieceIndex::new(&copper), workers);
    let counts = crate::connection_counts(board, &fills, &lines);
    FillsAndRats {
        fills,
        lines,
        counts,
    }
}
