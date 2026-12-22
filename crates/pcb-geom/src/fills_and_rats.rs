//! A board's pour fills, ratsnest and connection counts in one pass (#3971):
//! the work the app's board job runs off the update loop. The pours are
//! refilled from a base board when one is given (#3957), else filled whole;
//! the lines run through those fills and the counts read the lines and
//! which pours failed to fill.

use signex_types::pcb::PcbBoard;

use crate::{ConnectionCounts, RatLine, ZoneFills};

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
    let fills = match base {
        Some((before, before_fills)) => crate::zone_fills_after(before, before_fills, board),
        None => crate::zone_fills(board),
    };
    let lines = crate::ratsnest_with_fills(board, &fills);
    let counts = crate::connection_counts(board, &fills, &lines);
    FillsAndRats {
        fills,
        lines,
        counts,
    }
}
