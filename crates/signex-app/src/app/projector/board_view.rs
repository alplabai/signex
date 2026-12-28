//! The visible board, drawn into the PCB canvases.

use std::path::Path;

use signex_i18n::{ids, t};
use signex_renderer::pcb::PcbSnapshot;
use signex_types::pcb::PcbBoard;

use crate::app::Signex;
use crate::app::state::PcbRatsnest;

impl Signex {
    /// Draw the board in view. Its fills and ratsnest come from the board
    /// job (#3971); this computes nothing but where the work runs inline
    /// or the board has no revision.
    pub(crate) fn sync_pcb_canvas_from_visible_board(&mut self) {
        self.sync_pcb_canvas(false);
    }

    /// [`Self::sync_pcb_canvas_from_visible_board`] for copper the board
    /// job landed for the board as it is: a drag preview in progress keeps
    /// the board under the carry and shows the new copper when it ends.
    pub(crate) fn sync_pcb_canvas_keeping_drag(&mut self) {
        self.sync_pcb_canvas(true);
    }

    fn sync_pcb_canvas(&mut self, keep_drag: bool) {
        // Read only with a board tab in view, where it is that board's key.
        let ratsnest_key = self.active_board_work_key();
        let board_path = self.active_tab_path().unwrap_or_default();
        // Inline, a rule edit refills the board as a job does (#4389).
        let gaps_now = match &ratsnest_key {
            Some(key) if self.interaction_state.pcb_ratsnest.runs_inline() => {
                self.follow_edge_gaps(key)
            }
            _ => None,
        };
        let mut ratsnest = std::mem::take(&mut self.interaction_state.pcb_ratsnest);
        let ratsnest_drawn = self.pcb_layer_view(&board_path).ratsnest_drawn();
        let unkeyed = ratsnest_key.is_none();
        let renderer_snapshot = self.active_pcb().map(|board| {
            if ratsnest.runs_inline() || unkeyed {
                // Recomputed only when the board's revision moved, each pour
                // kept its board-edge clearance (#4299).
                let gaps = || match &gaps_now {
                    Some(gaps) => (**gaps).clone(),
                    None => self.board_pour_edge_gaps(&board_path, board),
                };
                ratsnest.refresh_keeping_edges(ratsnest_key.clone(), board, gaps);
            }
            let snapshot = self.pcb_snapshot_for(&board_path, board);
            let lines = ratsnest_drawn && (unkeyed || ratsnest.holds(&board_path));
            with_held_copper(&ratsnest, &board_path, board, unkeyed, lines, snapshot)
        });
        // #3206: a pocket the stack cannot place is said once per board.
        for id in ratsnest.untold_pockets() {
            let i18n = &self.ui_state.i18n;
            let line = t!(i18n, ids::PCB_POCKET_DEPTH_UNPLACED, "id" => id.to_string());
            crate::diagnostics::log_warning(line.into_string());
        }
        self.interaction_state.pcb_ratsnest = ratsnest;
        let board_grid = self
            .active_pcb()
            .map(signex_engine::pcb::placement::grid_step_mm);
        let view = self.pcb_layer_view(&board_path);
        let (origin_marker, flipped) = (view.origin_marker_visible(), view.flipped());
        let marks = self
            .active_pcb()
            .map(|board| crate::pcb_canvas::BoardMarks::of(board).shown_in(&view))
            .unwrap_or_default();

        // An undocked window showing the same tab draws the same board
        // (#494). Its camera stays its own, and it dims for its own tool or
        // carry (#2514).
        let shows_board = |id: &iced::window::Id| {
            matches!(
                self.ui_state.windows.get(id),
                Some(crate::app::state::WindowKind::UndockedTab { path, .. })
                    if *path == board_path
            )
        };
        let window_snapshots: std::collections::HashMap<iced::window::Id, _> =
            (self.interaction_state.pcb_canvases.keys())
                .filter(|id| shows_board(id))
                .map(|&id| {
                    let nets = self.board_focus_nets(&board_path, Some(id));
                    let snapshot = (renderer_snapshot.clone())
                        .map(|snapshot| self.with_focus_on(snapshot, &nets));
                    (id, snapshot)
                })
                .collect();
        let active_path = self
            .document_state
            .tabs
            .get(self.document_state.active_tab)
            .map(|tab| tab.path.as_path());
        for (id, canvas) in &mut self.interaction_state.pcb_canvases {
            let shows_active = matches!(
                self.ui_state.windows.get(id),
                Some(crate::app::state::WindowKind::UndockedTab { path, .. })
                    if Some(path.as_path()) == active_path
            );
            if shows_active {
                let snapshot = window_snapshots.get(id).cloned().flatten();
                if keep_drag {
                    canvas.set_snapshot_under_drag(snapshot);
                } else {
                    canvas.set_renderer_snapshot(snapshot);
                }
                canvas.set_board_grid(board_grid);
                canvas.set_board_marks(marks.clone());
                canvas.set_origin_marker_visible(origin_marker);
                canvas.set_view_flipped(flipped);
                canvas.clear_content_cache();
            }
        }
        let main = &mut self.interaction_state.pcb_canvas;
        if keep_drag {
            main.set_snapshot_under_drag(renderer_snapshot);
        } else {
            main.set_renderer_snapshot(renderer_snapshot);
        }
        main.set_board_grid(board_grid);
        main.set_board_marks(marks);
        main.set_origin_marker_visible(origin_marker);
        main.set_view_flipped(flipped);
        self.sync_board_sketch_origin();
        self.note_pcb_board_changed();
    }
}

/// `snapshot` with the copper the ratsnest holds for the board at `path`
/// (`board`): this revision's, or while its job runs an earlier one's laid
/// on this board; never another board's, so a board just opened shows its
/// pour outlines alone until its job lands. `unkeyed`: a board with no
/// revision, whose fills were just computed. The lines when `lines`.
fn with_held_copper(
    ratsnest: &PcbRatsnest,
    path: &Path,
    board: &PcbBoard,
    unkeyed: bool,
    lines: bool,
    snapshot: PcbSnapshot,
) -> PcbSnapshot {
    let fills = if unkeyed {
        Some(ratsnest.zone_fills())
    } else {
        ratsnest.fills_of(path)
    };
    let snapshot = match fills {
        Some(fills) => snapshot.with_zone_fills(&fills.laid_on(board)),
        None => snapshot,
    };
    if lines {
        ratsnest.apply(path, snapshot)
    } else {
        snapshot
    }
}
