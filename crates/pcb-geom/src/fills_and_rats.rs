//! A board's pour fills, ratsnest and connection counts in one pass (#3971):
//! the work the app's board job runs off the update loop. The pours are
//! refilled from a base board when one is given (#3957), else filled whole;
//! the lines run through those fills and the counts read the lines and
//! which pours failed to fill.

use signex_types::pcb::PcbBoard;

use crate::{
    ConnectionCounts, FillPlan, OneWorker, PieceIndex, RatLine, Workers, ZoneFills, collect_copper,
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
    let fills = base
        .and_then(|(before, fills)| crate::zone_fills_after_on(before, fills, board, workers))
        .unwrap_or_else(|| FillPlan::new(board).fill_on(workers))
        // `workers` lost a part of the fills.
        .unwrap_or_else(|_| crate::zone_fills(board));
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
