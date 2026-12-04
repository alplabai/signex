//! Loop removal when a route lands (#3498): the commands a landing route
//! runs, with the old run it makes redundant taken off in the same step
//! (`signex_engine::pcb::route::loop_removal`). Clicks of Interactive
//! Routing, Quick Route, Differential Pair Routing and Multi-Route read the
//! person's switches at the moment the route lands; their operand forms
//! read only their own operands, off unless given; Track never removes a
//! loop (Caner, 2026-12-04). Rules: `docs/PCB_TOOLS.md`, "Loop removal".

use std::path::Path;

use signex_engine::pcb::route::{LoopRemoval, RouteDraft, loop_removal};
use signex_engine::pcb::{BoardCommand, BoardItemId};
use signex_i18n::{ids, t};
use signex_types::pcb::PcbBoard;

use crate::app::Signex;
use crate::app::pcb_tools::BoardPlaceTool;

/// Whether `tool` removes loops when its route lands (D1: not Track).
pub(super) fn removes_loops(tool: BoardPlaceTool) -> bool {
    matches!(
        tool,
        BoardPlaceTool::InteractiveRouting
            | BoardPlaceTool::QuickRoute
            | BoardPlaceTool::DiffPairRouting
            | BoardPlaceTool::MultiRoute
    )
}

/// The commands that land `draft` on `board` for the nets `nets`, with the
/// old runs `loops` takes off; and those runs' items.
pub(super) fn route_commands(
    board: &PcbBoard,
    draft: &RouteDraft,
    nets: &[u32],
    loops: LoopRemoval,
) -> (Vec<BoardCommand>, Vec<BoardItemId>) {
    let mut commands = draft.commands();
    let removed = loop_removal(board, draft, nets, loops);
    if !removed.is_empty() {
        commands.push(BoardCommand::DeleteItems {
            items: removed.clone(),
        });
    }
    (commands, removed)
}

impl Signex {
    /// The switches a clicked route of `tool` lands with: the person's, read
    /// now (a switch turned off mid-route counts), or none for Track.
    pub(super) fn landing_loop_removal(&self, tool: BoardPlaceTool) -> LoopRemoval {
        if !removes_loops(tool) {
            return LoopRemoval::default();
        }
        self.interaction_state.route_page.toggles.loop_removal()
    }

    /// Messages: the board at `path` lost `count` items of an old run.
    pub(super) fn say_loops_removed(&self, path: &Path, count: usize) {
        if count == 0 {
            return;
        }
        let board = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let line = t!(
            self.ui_state.i18n,
            ids::ROUTE_PAGE_LOOPS_REMOVED,
            "board" => board,
            "count" => count
        );
        crate::diagnostics::log_info(line.into_string());
    }
}
