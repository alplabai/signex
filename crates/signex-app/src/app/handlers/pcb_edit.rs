//! Board edits, undo and redo as the app runs them (#661 slice 7).
//!
//! This is the board's mutation gateway, as `mutation_gateway.rs` is the
//! sheet's: no handler writes to a `PcbBoard`, every edit is a
//! `BoardCommand` run by the board's engine (`state/pcb_edit.rs`), and this
//! file repaints what showed the old board.

use std::path::Path;

use signex_engine::pcb::{BoardCommand, BoardPatch};
use signex_renderer::pcb::PcbSnapshot;

use crate::app::Signex;
use crate::app::document_lease::step_kind;
use crate::app::state::pcb_edit::{BoardEditError, CheckedStep};
use crate::extension::EditKind;

impl Signex {
    /// Run `commands` on the board at `path` as one undo step, all or
    /// nothing. With `checked`, the step is labelled and refused when the board
    /// moved past the revision it was built from.
    pub fn execute_board_commands(
        &mut self,
        path: &Path,
        commands: Vec<BoardCommand>,
        checked: Option<CheckedStep<'_>>,
    ) -> Result<Vec<BoardPatch>, BoardEditError> {
        execute_board_commands(self, path, commands, checked)
    }

    /// [`Self::execute_board_commands`] as a step of undo group `group`.
    pub(crate) fn execute_board_commands_grouped(
        &mut self,
        path: &Path,
        commands: Vec<BoardCommand>,
        step: CheckedStep<'_>,
        group: signex_engine::UndoGroupId,
    ) -> Result<Vec<BoardPatch>, BoardEditError> {
        execute_board_commands_grouped(self, path, commands, step, group)
    }

    /// One undo (`undo`) or redo of the board at `path`. Whether it moved; a
    /// refusal is logged and reads as not moved. A step of an undo group
    /// moves with the sheet steps of that group (#2366).
    pub(crate) fn step_board_history(&mut self, path: &Path, undo: bool) -> bool {
        step_board_history(self, path, undo)
    }

    /// The undo group the board at `path`'s next step (`undo`, else redo)
    /// moves, when that step is a group's: [`Self::step_board_history`]
    /// steps it, and a command client's undo asks the group's members.
    pub(crate) fn board_step_group(
        &self,
        path: &Path,
        undo: bool,
    ) -> Option<signex_engine::UndoGroupId> {
        board_step_group(self, path, undo)
    }

    /// One undo or redo of the board at `path` alone.
    pub(crate) fn step_board_once(&mut self, path: &Path, undo: bool) -> bool {
        step_board_once(self, path, undo)
    }

    /// Take back every step of `group` on top of the board at `path`, with
    /// nothing left to redo: a command client's revert (#4075) or a grouped run that
    /// failed part-way (#4146). Whether any step was taken back; on an error
    /// the steps already taken back stay so, and the views follow them.
    pub(crate) fn discard_board_group(
        &mut self,
        path: &Path,
        group: signex_engine::UndoGroupId,
    ) -> Result<bool, BoardEditError> {
        discard_board_group(self, path, group)
    }

    /// Take back the plain steps the board at `path` recorded after `mark`,
    /// with nothing left to redo: a command joining an undo group that did
    /// not land (#4166). Whether any step was taken back.
    pub(crate) fn discard_board_steps_after(
        &mut self,
        path: &Path,
        mark: signex_engine::StepMark,
    ) -> Result<bool, BoardEditError> {
        discard_board_steps_after(self, path, mark)
    }

    /// What the person is in the middle of on the board at `path` that an
    /// agent's `restore_revisions` must not cut under, as `person_busy_on`
    /// says for a sheet (#3915): a shape or route being drawn or a placement
    /// paused, text typed into Properties or the Polygons panel and not
    /// entered, or a move armed.
    pub(crate) fn person_busy_on_board(&self, path: &Path) -> Option<&'static str> {
        person_busy_on_board(self, path)
    }

    /// The board at `path` changed: repaint every window that shows it. The
    /// main window's canvas, ratsnest and pick index follow the revision when
    /// it is the active tab; an undocked window keeps its own camera and
    /// repaints its own selection. This repaints only: it does not touch the
    /// tool or the placement in progress.
    fn after_board_change(&mut self, path: &Path) {
        after_board_change(self, path)
    }

    /// Give each undocked window, and the unfocused tile pane (#2249), that
    /// shows the board at `path` its new geometry.
    pub(crate) fn repaint_undocked_boards(&mut self, path: &Path) {
        repaint_undocked_boards(self, path)
    }
}

fn execute_board_commands(
    app: &mut Signex,
    path: &Path,
    commands: Vec<BoardCommand>,
    checked: Option<CheckedStep<'_>>,
) -> Result<Vec<BoardPatch>, BoardEditError> {
    if let Some(line) = app.refuse_if_leased(path, EditKind::Edit) {
        app.ui_state.command_replay.forget_board_marks();
        return Err(BoardEditError::Leased(line));
    }
    let recorded = app.board_edit_to_record(path, &commands);
    let before = engine_revision(app, path);
    let result = app.document_state.execute_board(path, commands, checked);
    repaint_if_moved(app, path, before, after_board_change);
    let patches = match result {
        Ok(patches) => patches,
        Err(error) => {
            app.ui_state.command_replay.forget_board_marks();
            return Err(error);
        }
    };
    if patches.is_empty() {
        app.ui_state.command_replay.forget_board_marks();
    } else if let Some(record) = recorded {
        app.note_board_edit(path, record);
    }
    Ok(patches)
}

fn execute_board_commands_grouped(
    app: &mut Signex,
    path: &Path,
    commands: Vec<BoardCommand>,
    step: CheckedStep<'_>,
    group: signex_engine::UndoGroupId,
) -> Result<Vec<BoardPatch>, BoardEditError> {
    if let Some(line) = app.refuse_if_leased(path, EditKind::Edit) {
        return Err(BoardEditError::Leased(line));
    }
    let before = engine_revision(app, path);
    let result = (app.document_state).execute_board_grouped(path, commands, step, group);
    repaint_if_moved(app, path, before, after_board_change);
    result
}

fn step_board_history(app: &mut Signex, path: &Path, undo: bool) -> bool {
    if let Some(group) = app.board_step_group(path, undo) {
        return app.step_board_undo_group(group, undo);
    }
    app.step_board_once(path, undo)
}

fn board_step_group(app: &Signex, path: &Path, undo: bool) -> Option<signex_engine::UndoGroupId> {
    // #4175: the person's Update PCB that wrote net classes or rules is a
    // step of this board's timeline too, ordered by when it ran.
    if let Some(group) = app.document_state.board_reach_group(path, undo) {
        return Some(group);
    }
    let group = app.document_state.board_engine(path).and_then(|engine| {
        if undo {
            engine.next_undo_group()
        } else {
            engine.next_redo_group()
        }
    });
    group.filter(|g| app.document_state.undo_groups.contains_key(g))
}

fn step_board_once(app: &mut Signex, path: &Path, undo: bool) -> bool {
    if app.refuse_if_leased(path, step_kind(undo)).is_some() {
        return false;
    }
    let before = app.drc_waiver_step_start(path);
    let revision = engine_revision(app, path);
    let result = if undo {
        app.document_state.undo_board(path)
    } else {
        app.document_state.redo_board(path)
    };
    match result {
        Ok(true) => {
            app.carry_drc_over_waiver_step(path, before);
            app.drop_pcb_footprint_draft_of(path);
            app.interaction_state.pcb_primitive.drop_drafts_of(path);
            app.after_board_change(path);
            true
        }
        Ok(false) => false,
        Err(error) => {
            // The DRC results are not carried over a step that failed.
            repaint_if_moved(app, path, revision, after_board_taken_back);
            crate::diagnostics::log_warning(error.to_string());
            false
        }
    }
}

fn discard_board_group(
    app: &mut Signex,
    path: &Path,
    group: signex_engine::UndoGroupId,
) -> Result<bool, BoardEditError> {
    let before = engine_revision(app, path);
    let mut taken = false;
    let mut failure = None;
    while (app.document_state.board_engine(path))
        .is_some_and(|engine| engine.next_undo_group() == Some(group))
    {
        match app.document_state.discard_board_group_top(path, group) {
            Ok(true) => taken = true,
            Ok(false) => break,
            Err(error) => {
                failure = Some(error);
                break;
            }
        }
    }
    repaint_if_moved(app, path, before, after_board_taken_back);
    match failure {
        Some(error) => Err(error),
        None => Ok(taken),
    }
}

fn discard_board_steps_after(
    app: &mut Signex,
    path: &Path,
    mark: signex_engine::StepMark,
) -> Result<bool, BoardEditError> {
    let before = engine_revision(app, path);
    let taken = app.document_state.discard_board_steps_after(path, mark);
    repaint_if_moved(app, path, before, after_board_taken_back);
    taken
}

/// The revision of the engine of the board at `path`, compared around a
/// run by [`repaint_if_moved`].
fn engine_revision(app: &Signex, path: &Path) -> Option<u64> {
    (app.document_state.board_engine(path)).map(|engine| engine.revision())
}

/// Repaint the board at `path` with `repaint` when its engine is no longer
/// at `before`. On an error too (#4170): a rollback the engine could not
/// finish leaves a part-edited board, which the views must show.
fn repaint_if_moved(
    app: &mut Signex,
    path: &Path,
    before: Option<u64>,
    repaint: fn(&mut Signex, &Path),
) {
    if engine_revision(app, path) != before {
        repaint(app, path);
    }
}

/// As after an undo: draft state of the old board goes with it.
fn after_board_taken_back(app: &mut Signex, path: &Path) {
    app.drop_pcb_footprint_draft_of(path);
    app.interaction_state.pcb_primitive.drop_drafts_of(path);
    app.after_board_change(path);
}

fn person_busy_on_board(app: &Signex, path: &Path) -> Option<&'static str> {
    let interaction = &app.interaction_state;
    let tool = interaction.pcb_tool.as_ref().filter(|s| s.path == path);
    if tool.is_some_and(|s| !s.points.is_empty() || s.paused.is_some()) {
        return Some("the person is drawing on this board; try again when the shape is done");
    }
    let primitive = &interaction.pcb_primitive;
    let typed_primitive = !primitive.drafts.is_empty()
        && (primitive.draft_target.as_ref()).is_some_and(|t| t.board == path);
    let typed_footprint =
        (interaction.pcb_footprint_draft.as_ref()).is_some_and(|d| d.board == path);
    let typed_component = (interaction.pcb_component.draft.as_ref())
        .is_some_and(|d| d.board == path && !d.texts.is_empty());
    let polygons = &app.document_view.panel_ctx.pcb_panel.polygons;
    let typed_pour =
        polygons.is_for(path) && !(polygons.drafts.is_empty() && polygons.bulk_drafts.is_empty());
    if typed_primitive || typed_footprint || typed_component || typed_pour {
        return Some("the person is typing into an item of this board; try again when done");
    }
    if (interaction.pcb_carry.as_ref()).is_some_and(|carry| carry.path == path) {
        return Some("the person has a move armed on this board; try again when it is done");
    }
    None
}

fn after_board_change(app: &mut Signex, path: &Path) {
    let polygons = &mut app.document_view.panel_ctx.pcb_panel.polygons;
    polygons.drop_drafts_of(path);
    let active = app.active_tab_path().as_deref() == Some(path);
    if active {
        // Also repaints the undocked windows that show the active tab.
        app.sync_pcb_canvas_from_visible_board();
        let canvas = &mut app.interaction_state.pcb_canvas;
        canvas.clear_bg_cache();
        canvas.clear_content_cache();
        app.sync_panel_ctx_from_visible_document();
        app.refresh_pcb_layers_panel();
        app.document_view.panel_ctx.pcb_nets = app.pcb_nets_summary();
        app.document_view.panel_ctx.layer_stack = app.layer_stack_facts();
        app.refresh_polygon_facts();
        app.document_view.panel_ctx.length_matching = app.length_matching_facts();
    } else {
        app.repaint_undocked_boards(path);
    }
    // The DRC panel says its results are stale as soon as the board
    // changes (#2399).
    app.document_view.panel_ctx.pcb_drc = app.pcb_drc_panel();
    // The undocked windows' selections follow the new geometry too (#2240).
    app.refresh_undocked_pcb_highlights(path);
    // So do the panels of a window showing this board (net table, Layer
    // Stack): each keeps its own context. No-op inside a window's swap,
    // where the branch above already refreshed that window's context.
    app.refresh_window_panel_ctxs(None);
}

fn repaint_undocked_boards(app: &mut Signex, path: &Path) {
    let Some(board) = app.document_state.pcb_board(path) else {
        return;
    };
    let snapshot = app.undocked_pcb_snapshot(path, board);
    let board_grid = Some(signex_engine::pcb::placement::grid_step_mm(board));
    let view = app.pcb_layer_view(path);
    let (origin_marker, flipped) = (view.origin_marker_visible(), view.flipped());
    let marks = crate::pcb_canvas::BoardMarks::of(board).shown_in(&view);
    // Each window dims for its own tool or carry (#2514); the tile pane
    // sits in the main window.
    let ids = app
        .interaction_state
        .pcb_canvases
        .keys()
        .map(|id| Some(*id));
    let focused: std::collections::HashMap<Option<iced::window::Id>, PcbSnapshot> = ids
        .chain([None])
        .map(|window| {
            let nets = app.board_focus_nets(path, window);
            (window, app.with_focus_on(snapshot.clone(), &nets))
        })
        .collect();
    let windows = &app.ui_state.windows;
    // Every unfocused pane on the board (#3251).
    let panes = app.interaction_state.tile_panes.board.all_mut(path);
    let canvases = app
        .interaction_state
        .pcb_canvases
        .iter_mut()
        .filter(|(id, _)| {
            matches!(
                windows.get(id),
                Some(crate::app::state::WindowKind::UndockedTab { path: shown, .. })
                    if shown == path
            )
        })
        .map(|(id, canvas)| (Some(*id), canvas))
        .chain(panes.map(|canvas| (None, canvas)));
    for (window, canvas) in canvases {
        canvas.set_renderer_snapshot(focused.get(&window).cloned());
        canvas.set_board_grid(board_grid);
        canvas.set_board_marks(marks.clone());
        canvas.set_origin_marker_visible(origin_marker);
        canvas.set_view_flipped(flipped);
        canvas.clear_content_cache();
    }
}
