//! The tools a route command routes with, and what sets them apart when a
//! route is planned. The toolbar's tools map to these
//! (`BoardPlaceTool::route_tool`).

use signex_i18n_ids::{MessageId, ids};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RouteTool {
    Track,
    /// Straight to the target, other nets not avoided.
    QuickRoute,
    /// Interactive Routing: around other nets' copper, or pushing it.
    Interactive,
    DiffPair,
    MultiRoute,
}

impl RouteTool {
    #[cfg(test)]
    pub(crate) const ALL: [Self; 5] = [
        Self::Track,
        Self::QuickRoute,
        Self::Interactive,
        Self::DiffPair,
        Self::MultiRoute,
    ];

    /// The tool's name: its undo step's, and the start of its refusals.
    pub(crate) fn name(self) -> MessageId {
        match self {
            Self::Track => ids::PCB_TOOL_TRACK,
            Self::QuickRoute => ids::PCB_TOOL_QUICK_ROUTE,
            Self::Interactive => ids::PCB_TOOL_ROUTE,
            Self::DiffPair => ids::PCB_TOOL_DIFF_PAIR,
            Self::MultiRoute => ids::PCB_TOOL_MULTI_ROUTE,
        }
    }

    /// Whether it glosses its route (not Track, not a pair or bus).
    pub(crate) fn glosses(self) -> bool {
        matches!(self, Self::Interactive | Self::QuickRoute)
    }

    /// Whether it removes loops when its route lands (D1: not Track).
    pub(crate) fn removes_loops(self) -> bool {
        self != Self::Track
    }
}
