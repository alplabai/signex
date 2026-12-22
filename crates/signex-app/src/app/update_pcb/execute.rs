//! Validate, Execute, Report... and the fix links of the Update PCB dialog,
//! plus what the board and the list let Execute do.

use std::path::PathBuf;

use iced::Task;
use signex_engine::pcb::eco::{EcoChange, EcoKey, check, lower, report_text};
use signex_i18n::{ids, t};
use signex_net::cross_probe::PartOccurrence;

use super::UpdatePcbMsg;
use super::headless::UpdatePcbSlot;
use super::state::{BoardStatus, Phase, file_name};
use crate::app::state::cross_select::{CrossSelection, PendingProbe};
use crate::app::{AnnotateMsg, CheckedStep, Message, Signex};

/// The file name Report... suggests.
const REPORT_FILE: &str = "update-pcb-report.txt";

fn board_missing_text(i18n: &signex_i18n::I18n, board: &str) -> String {
    t!(i18n, ids::UPDATE_PCB_BOARD_MISSING, "board" => board).into_string()
}

impl Signex {
    /// What the dialog's board lets Execute do; `None` with no board loaded.
    pub(crate) fn update_pcb_board_status(&self) -> Option<BoardStatus> {
        update_pcb_board_status(self)
    }

    /// What `board` lets a change list do; `None` while it is not loaded.
    /// Update PCB and Compare Board with Schematic share it.
    pub(crate) fn board_status(&self, board: &std::path::Path) -> Option<BoardStatus> {
        board_status(self, board)
    }

    /// The list no longer describes the board or the design: the board moved
    /// past its revision, or a sheet it read was edited, closed or opened
    /// since (revisions are unique, so a reopened sheet reads as changed).
    /// The dialog's list; [`Self::update_pcb_stale_in`] for a run's.
    pub fn update_pcb_stale(&self) -> bool {
        update_pcb_stale(self)
    }

    /// [`Self::update_pcb_stale`] for the list of `slot`.
    pub(super) fn update_pcb_stale_in(&self, slot: UpdatePcbSlot) -> bool {
        update_pcb_stale_in(self, slot)
    }

    /// What Execute changes for the open dialog: the ticked board rows, the
    /// pending rules and the net classes from the schematic. The button is
    /// on only when this is above zero.
    pub(crate) fn update_pcb_execute_count(&self, state: &super::UpdatePcbState) -> usize {
        update_pcb_execute_count(self, state)
    }

    /// Why the dialog's Execute is off, when the list is ready but cannot
    /// run.
    pub fn update_pcb_execute_block(&self) -> Option<String> {
        update_pcb_execute_block(self)
    }

    /// Why Execute of `slot` is off, in a given language (Messages takes
    /// en-US).
    pub(super) fn update_pcb_execute_block_in(
        &self,
        slot: UpdatePcbSlot,
        i18n: &signex_i18n::I18n,
    ) -> Option<String> {
        update_pcb_execute_block_in(self, slot, i18n)
    }

    /// Why an apply of `slot` waits for the person's typed net-class draft
    /// (#4180): a run from operands whose apply writes net classes, while
    /// the person has typed into that project's net classes. Execute
    /// refuses with it and a dry run reports it. `None` for the dialog.
    pub(super) fn update_pcb_draft_refusal(&self, slot: UpdatePcbSlot) -> Option<String> {
        update_pcb_draft_refusal(self, slot)
    }

    /// Why `board` cannot take a change list's step, in `i18n`: parked,
    /// read-only or not loaded. `None` when it is editable.
    pub(crate) fn board_block_in(
        &self,
        board: &std::path::Path,
        i18n: &signex_i18n::I18n,
    ) -> Option<String> {
        board_block_in(self, board, i18n)
    }

    /// Validate: would the ticked rows apply to the board as one step? Runs
    /// them on a copy. A stale list fails it, as Execute would.
    pub(super) fn validate_update_pcb(&mut self) {
        validate_update_pcb(self)
    }

    /// Execute: the ticked rows as one labelled undo step at the list's
    /// revision, for the list of `slot`. On success the state ends; a
    /// dialog's board comes forward.
    pub(super) fn execute_update_pcb(&mut self, slot: UpdatePcbSlot) -> Task<Message> {
        execute_update_pcb(self, slot)
    }

    /// The rows of `list` that apply, run on `board` as one undo step
    /// labelled `label` at the list's revision: refused, with nothing
    /// changed, once the board moved past it. Update PCB's Execute and
    /// Compare Board with Schematic's Apply share it.
    pub(crate) fn execute_eco_list(
        &mut self,
        board: &std::path::Path,
        list: &signex_engine::pcb::eco::EcoChangeList,
        label: &str,
    ) -> Result<(), String> {
        execute_eco_list(self, board, list, label, None)
    }

    /// [`Self::execute_eco_list`] as a step of undo group `group`, for a run
    /// that steps the board and its sheets as one (#4146).
    pub(crate) fn execute_eco_list_in_group(
        &mut self,
        board: &std::path::Path,
        list: &signex_engine::pcb::eco::EcoChangeList,
        label: &str,
        group: signex_engine::UndoGroupId,
    ) -> Result<(), String> {
        execute_eco_list_in_group(self, board, list, label, group)
    }

    /// Execute with no board row ticked: both halves are checked before
    /// either is stored, so a refused class half stores no rules. A class
    /// half that still fails after the rules landed takes them back, and
    /// Execute ends as not run.
    fn execute_rules_and_classes(
        &mut self,
        slot: UpdatePcbSlot,
        project: crate::app::state::ProjectId,
        rule_rows: &[super::rules_from_schematic::SchematicRuleRow],
        board: &std::path::Path,
        snapshot: Option<&super::DesignSnapshot>,
    ) -> Task<Message> {
        execute_rules_and_classes(self, slot, project, rule_rows, board, snapshot)
    }

    /// Execute of `slot` did not run: Validate's line says why (a headless
    /// run ends).
    fn refuse_execute(&mut self, slot: UpdatePcbSlot, why: String) {
        refuse_execute(self, slot, why)
    }

    /// [`Self::refuse_execute`] when Messages (en-US) and the dialog (UI
    /// language) word the reason differently.
    fn refuse_execute_as(&mut self, slot: UpdatePcbSlot, logged: &str, why: String) {
        refuse_execute_as(self, slot, logged, why)
    }

    /// Report...: ask where to save the list as text. Only a ready list:
    /// while the net rows are recomputed they are out of date.
    pub(super) fn pick_update_pcb_report(&mut self) -> Task<Message> {
        pick_update_pcb_report(self)
    }

    /// The user picked where the report goes: write it there, off the update
    /// thread. The report is the list as it stands, ticks included.
    pub(super) fn write_update_pcb_report(&mut self, path: Option<PathBuf>) -> Task<Message> {
        write_update_pcb_report(self, path)
    }

    pub(super) fn update_pcb_report_written(&mut self, result: Result<PathBuf, String>) {
        update_pcb_report_written(self, result)
    }

    /// Annotate...: the dialog closes and Annotate opens on the project's
    /// root sheet, brought forward when it is open.
    pub(super) fn annotate_from_update_pcb(&mut self) -> Task<Message> {
        annotate_from_update_pcb(self)
    }

    /// Cross Probe: the dialog closes and the part of an Add row is shown on
    /// its sheet, through the pending probe the pass after the update runs.
    pub(super) fn cross_probe_from_update_pcb(&mut self, key: &EcoKey) {
        cross_probe_from_update_pcb(self, key)
    }

    /// Reopen: the parked board gets its tab back, edits and history kept.
    pub(super) fn reopen_update_pcb_board(&mut self) -> Task<Message> {
        reopen_update_pcb_board(self)
    }
}

fn update_pcb_board_status(app: &Signex) -> Option<BoardStatus> {
    let board = app
        .update_pcb_core(UpdatePcbSlot::Dialog)?
        .board
        .as_deref()?;
    app.board_status(board)
}

fn board_status(app: &Signex, board: &std::path::Path) -> Option<BoardStatus> {
    let engine = app.document_state.board_engine(board)?;
    Some(if !app.document_state.has_pcb_tab(board) {
        BoardStatus::Parked
    } else if engine.board().unknown.newer_minor_source.is_some() {
        BoardStatus::ReadOnly
    } else {
        BoardStatus::Editable
    })
}

fn update_pcb_stale(app: &Signex) -> bool {
    app.update_pcb_stale_in(UpdatePcbSlot::Dialog)
}

fn update_pcb_stale_in(app: &Signex, slot: UpdatePcbSlot) -> bool {
    let Some(state) = app.update_pcb_core(slot) else {
        return false;
    };
    let (Some(list), Some(snapshot), Some(board)) = (
        state.list.as_ref(),
        state.snapshot.as_ref(),
        state.board.as_deref(),
    ) else {
        return false;
    };
    let board_moved = app
        .document_state
        .board_engine(board)
        .is_some_and(|engine| engine.revision() != list.revision);
    let sheet_edited = snapshot.sheet_revisions.iter().any(|(path, read)| {
        let now = app.document_state.engines.get(path).map(|e| e.revision());
        now != *read
    });
    board_moved || sheet_edited
}

fn update_pcb_execute_count(app: &Signex, state: &super::UpdatePcbState) -> usize {
    state.execute_count()
        + super::rules_from_schematic::pending(&app.update_pcb_rule_rows(state))
        + app.update_pcb_class_count(state)
}

fn update_pcb_execute_block(app: &Signex) -> Option<String> {
    app.update_pcb_execute_block_in(UpdatePcbSlot::Dialog, &app.ui_state.i18n)
}

fn update_pcb_execute_block_in(
    app: &Signex,
    slot: UpdatePcbSlot,
    i18n: &signex_i18n::I18n,
) -> Option<String> {
    let state = app.update_pcb_core(slot)?;
    if let Some(why) = app.board_block_in(state.board.as_deref()?, i18n) {
        return Some(why);
    }
    app.update_pcb_stale_in(slot)
        .then(|| t!(i18n, ids::UPDATE_PCB_STALE).into_string())
}

fn update_pcb_draft_refusal(app: &Signex, slot: UpdatePcbSlot) -> Option<String> {
    // The person's own Execute in the dialog is not held.
    if slot != UpdatePcbSlot::Run {
        return None;
    }
    let state = app.update_pcb_core(slot)?;
    let board = state.board.as_deref()?;
    app.update_pcb_class_edit(board, state.snapshot.as_deref()?)?;
    app.board_net_class_draft_refusal(board)
}

fn board_block_in(
    app: &Signex,
    board: &std::path::Path,
    i18n: &signex_i18n::I18n,
) -> Option<String> {
    let name = file_name(board);
    match app.board_status(board) {
        Some(BoardStatus::Parked) => {
            Some(t!(i18n, ids::UPDATE_PCB_PARKED, "board" => name).into_string())
        }
        Some(BoardStatus::ReadOnly) => {
            Some(t!(i18n, ids::UPDATE_PCB_READ_ONLY, "board" => name).into_string())
        }
        Some(BoardStatus::Editable) => None,
        None => Some(board_missing_text(i18n, &name)),
    }
}

fn validate_update_pcb(app: &mut Signex) {
    let Some(state) = app.ui_state.update_pcb.as_ref() else {
        return;
    };
    let (Some(list), Some(board)) = (state.ready_list(), state.board.as_deref()) else {
        return;
    };
    let verdict = match app.document_state.board_engine(board) {
        _ if app.update_pcb_stale() => {
            Err(t!(app.ui_state.i18n, ids::UPDATE_PCB_STALE).into_string())
        }
        Some(engine) => check(list, engine)
            .map_err(|e| e.to_string())
            .and_then(|()| {
                let rows = app.update_pcb_rule_rows(state);
                app.prepare_update_pcb_rules(state.project, &rows)
                    .map(|_| ())
            }),
        None => Err(board_missing_text(&app.ui_state.i18n, &file_name(board))),
    };
    if let Some(state) = app.ui_state.update_pcb.as_mut() {
        state.validation = Some(verdict);
    }
}

fn execute_update_pcb(app: &mut Signex, slot: UpdatePcbSlot) -> Task<Message> {
    let Some(state) = app.update_pcb_core(slot) else {
        return Task::none();
    };
    let (Some(list), Some(board)) = (state.ready_list().cloned(), state.board.clone()) else {
        return Task::none();
    };
    // #1489: the rules the schematic asks for go with the board's rows.
    let project = state.project;
    // A run from operands never moves the person's tab.
    let from_operands = slot == UpdatePcbSlot::Run;
    let rule_rows = app.update_pcb_rule_rows(state);
    let rules_pending = super::rules_from_schematic::pending(&rule_rows);
    // Exit criterion 3: the directive classes go with them.
    let snapshot = state.snapshot.clone();
    let classes_pending =
        (snapshot.as_deref()).is_some_and(|s| app.update_pcb_class_edit(&board, s).is_some());
    let ticked = state.execute_count();
    let changes_something = ticked > 0 || rules_pending > 0 || classes_pending;
    // The dialog's Execute is off with nothing ticked; Enter is too.
    if !state.apply && !changes_something {
        return Task::none();
    }
    // A stale list or a board that cannot take the step refuses the
    // rules and classes too, from the button, Enter or operands alike.
    if changes_something
        && let Some(why) = app.update_pcb_execute_block_in(slot, &app.ui_state.i18n)
    {
        let logged = app
            .update_pcb_execute_block_in(slot, &signex_i18n::I18n::en_us())
            .unwrap_or_else(|| why.clone());
        app.refuse_execute_as(slot, &logged, why);
        return Task::none();
    }
    // #4180: a run from operands that writes net classes would reload what
    // the person typed into them and has not committed; it waits, before
    // anything moves. The person's own Execute in the dialog is not held.
    if let Some(why) = app.update_pcb_draft_refusal(slot) {
        app.refuse_execute(slot, why);
        return Task::none();
    }
    // #4175: the person's Execute (the dialog's, or a Replay's apply=true)
    // that writes net classes or rules is one undo group with its board
    // step; a command client's run is grouped by its request instead.
    let persons = app.update_pcb_is_persons(slot);
    let mark = signex_engine::step_mark();
    if ticked == 0 {
        let task =
            app.execute_rules_and_classes(slot, project, &rule_rows, &board, snapshot.as_deref());
        group_persons_execute(app, persons, mark, &board);
        return task;
    }
    if app.document_state.board_engine(&board).is_none() {
        return Task::none();
    }
    // #2734: a rule half that cannot land refuses before the board moves.
    let prepared = match app.prepare_update_pcb_rules(project, &rule_rows) {
        Ok(prepared) => prepared,
        Err(why) => {
            app.refuse_execute(slot, why);
            return Task::none();
        }
    };
    let count = list.rows.iter().filter(|r| list.applies(r)).count();
    let locks = list.applied_pad_locks().count();
    let label = app.update_pcb_text(ids::UPDATE_PCB_TITLE);
    match app.execute_eco_list(&board, &list, &label) {
        Ok(()) => {
            if let Err(why) = app.commit_update_pcb_rules(project, prepared) {
                // The board step landed; say why the rules did not.
                crate::diagnostics::log_warning(why);
            }
            if let Some(snapshot) = snapshot.as_deref()
                && let Err(why) = app.apply_update_pcb_classes(&board, snapshot)
            {
                crate::diagnostics::log_warning(why);
            }
            group_persons_execute(app, persons, mark, &board);
            app.end_update_pcb_for(slot);
            crate::diagnostics::log_info(
                t!(
                    app.ui_state.i18n,
                    ids::UPDATE_PCB_DONE,
                    "count" => count,
                    "board" => file_name(&board)
                )
                .into_string(),
            );
            if locks > 0 {
                crate::diagnostics::log_info(
                    t!(app.ui_state.i18n, ids::UPDATE_PCB_PADS_LOCKED, "count" => locks)
                        .into_string(),
                );
            }
            if !from_operands {
                app.activate_tab_for_path(&board);
            }
        }
        Err(why) => app.refuse_execute(slot, why),
    }
    Task::none()
}

/// The steps the person's Execute made after `mark` go into one group the
/// board's Undo reaches, when one of them is a net-class or rules step
/// (`DocumentState::group_update_pcb_steps`). Nothing was stepped after a
/// refusal or a rolled-back failure, so nothing is grouped.
fn group_persons_execute(
    app: &mut Signex,
    persons: bool,
    mark: signex_engine::StepMark,
    board: &std::path::Path,
) {
    if persons {
        app.document_state.group_update_pcb_steps(mark, board);
    }
}

fn execute_eco_list_in_group(
    app: &mut Signex,
    board: &std::path::Path,
    list: &signex_engine::pcb::eco::EcoChangeList,
    label: &str,
    group: signex_engine::UndoGroupId,
) -> Result<(), String> {
    execute_eco_list(app, board, list, label, Some(group))
}

fn execute_eco_list(
    app: &mut Signex,
    board: &std::path::Path,
    list: &signex_engine::pcb::eco::EcoChangeList,
    label: &str,
    group: Option<signex_engine::UndoGroupId>,
) -> Result<(), String> {
    let Some(engine) = app.document_state.board_engine(board) else {
        return Err(board_missing_text(&app.ui_state.i18n, &file_name(board)));
    };
    let commands = lower(list, engine.board());
    let step = CheckedStep {
        label,
        expected_revision: list.revision,
    };
    match group {
        Some(group) => execute_grouped_recorded(app, board, commands, step, group),
        None => app
            .execute_board_commands(board, commands, Some(step))
            .map(|_| ()),
    }
    .map_err(|error| error.to_string())?;
    // #3133: each footprint the list placed or replaced.
    for row in list.rows.iter().filter(|row| list.applies(row)) {
        match &row.change {
            EcoChange::AddFootprint { footprint } => {
                app.report_unlisted_layers(board, &footprint.reference, footprint);
            }
            EcoChange::ChangeFootprint {
                reference, with, ..
            } => app.report_unlisted_layers(board, reference, with),
            _ => {}
        }
    }
    Ok(())
}

/// A grouped step, recorded for the command log as the ungrouped gateway
/// records it: the grouped gateway leaves that to its caller.
fn execute_grouped_recorded(
    app: &mut Signex,
    board: &std::path::Path,
    commands: Vec<signex_engine::pcb::BoardCommand>,
    step: CheckedStep<'_>,
    group: signex_engine::UndoGroupId,
) -> Result<(), crate::app::BoardEditError> {
    let recorded = app.board_edit_to_record(board, &commands);
    match app.execute_board_commands_grouped(board, commands, step, group) {
        Ok(patches) if !patches.is_empty() => {
            if let Some(record) = recorded {
                app.note_board_edit(board, record);
            }
            Ok(())
        }
        Ok(_) => {
            app.ui_state.command_replay.forget_board_marks();
            Ok(())
        }
        Err(error) => {
            app.ui_state.command_replay.forget_board_marks();
            Err(error)
        }
    }
}

fn execute_rules_and_classes(
    app: &mut Signex,
    slot: UpdatePcbSlot,
    project: crate::app::state::ProjectId,
    rule_rows: &[super::rules_from_schematic::SchematicRuleRow],
    board: &std::path::Path,
    snapshot: Option<&super::DesignSnapshot>,
) -> Task<Message> {
    let checked = app
        .prepare_update_pcb_rules(project, rule_rows)
        .and_then(|prepared| match snapshot {
            Some(snapshot) => app
                .check_update_pcb_classes(board, snapshot)
                .map(|()| prepared),
            None => Ok(prepared),
        });
    let prepared = match checked {
        Ok(prepared) => prepared,
        Err(why) => {
            app.refuse_execute(slot, why);
            return Task::none();
        }
    };
    let rules_before = app.rule_state_of(project);
    if let Err(why) = app.commit_update_pcb_rules(project, prepared) {
        app.refuse_execute(slot, why);
        return Task::none();
    }
    if let Some(snapshot) = snapshot
        && let Err(why) = app.apply_update_pcb_classes(board, snapshot)
    {
        if let Some(before) = rules_before {
            app.roll_back_update_pcb_rules(project, before);
        }
        app.refuse_execute(slot, why);
        return Task::none();
    }
    app.end_update_pcb_for(slot);
    Task::none()
}

fn refuse_execute(app: &mut Signex, slot: UpdatePcbSlot, why: String) {
    let logged = why.clone();
    app.refuse_execute_as(slot, &logged, why);
}

fn refuse_execute_as(app: &mut Signex, slot: UpdatePcbSlot, logged: &str, why: String) {
    app.log_update_pcb_refused(logged);
    // A run from operands answers why, in en-US (`headless.rs`).
    if slot == UpdatePcbSlot::Run {
        if let Some(run) = app.agent.update_pcb_run.as_mut() {
            run.core.phase = Phase::Failed(logged.to_string());
        }
        return;
    }
    let Some(state) = app.ui_state.update_pcb.as_mut() else {
        return;
    };
    if state.apply {
        app.ui_state.update_pcb = None;
    } else {
        state.validation = Some(Err(why));
    }
}

fn pick_update_pcb_report(app: &mut Signex) -> Task<Message> {
    let Some(state) = app.ui_state.update_pcb.as_ref() else {
        return Task::none();
    };
    if state.ready_list().is_none() {
        return Task::none();
    }
    let dir = state
        .board
        .as_deref()
        .and_then(std::path::Path::parent)
        .map(std::path::Path::to_path_buf);
    let i18n = &app.ui_state.i18n;
    let base = app
        .ui_state
        .io
        .picker
        .dialog()
        .title_in(i18n, ids::UPDATE_PCB_TITLE)
        .filter_in(i18n, ids::FILE_FILTER_TEXT, &["txt"]);
    Task::perform(
        async move {
            let mut dialog = base.set_file_name(REPORT_FILE);
            if let Some(dir) = dir {
                dialog = dialog.set_directory(dir);
            }
            dialog.save_file().await
        },
        |path| Message::from(UpdatePcbMsg::ReportPathPicked(path)),
    )
}

fn write_update_pcb_report(app: &mut Signex, path: Option<PathBuf>) -> Task<Message> {
    let (Some(path), Some(list)) = (
        path,
        app.ui_state
            .update_pcb
            .as_ref()
            .and_then(|s| s.list.as_ref()),
    ) else {
        return Task::none();
    };
    let text = report_text(list);
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                signex_types::atomic_io::atomic_write(&path, text.as_bytes())
                    .map(|()| path)
                    .map_err(|e| e.to_string())
            })
            .await
            .unwrap_or_else(|e| Err(format!("the worker stopped: {e}")))
        },
        |result| Message::from(UpdatePcbMsg::ReportWritten(result)),
    )
}

fn update_pcb_report_written(app: &mut Signex, result: Result<PathBuf, String>) {
    let i18n = &app.ui_state.i18n;
    match result {
        Ok(path) => crate::diagnostics::log_info(
            t!(i18n, ids::UPDATE_PCB_REPORT_SAVED, "path" => path.display().to_string())
                .into_string(),
        ),
        Err(why) => crate::diagnostics::log_warning(
            t!(i18n, ids::UPDATE_PCB_REPORT_FAILED, "why" => why).into_string(),
        ),
    }
}

fn annotate_from_update_pcb(app: &mut Signex) -> Task<Message> {
    let Some(state) = app.ui_state.update_pcb.take() else {
        return Task::none();
    };
    let root = app
        .document_state
        .project_by_id(state.project)
        .and_then(crate::app::project_sheets::project_root_sheet_path);
    if let Some(root) = root {
        app.activate_tab_for_path(&root);
    }
    app.update(Message::Annotate(AnnotateMsg::OpenDialog))
}

fn cross_probe_from_update_pcb(app: &mut Signex, key: &EcoKey) {
    let EcoKey::AddFootprint { sheet, part } = key else {
        return;
    };
    let Some(state) = app.ui_state.update_pcb.take() else {
        return;
    };
    let Some(from) = state.core.board.or_else(|| app.update_pcb_source()) else {
        return;
    };
    app.interaction_state.cross_select.pending = Some(PendingProbe {
        what: CrossSelection {
            parts: vec![PartOccurrence {
                sheet: sheet.clone(),
                symbol: *part,
            }],
            nets: Vec::new(),
        },
        to_board: false,
        from,
        opening: None,
    });
}

fn reopen_update_pcb_board(app: &mut Signex) -> Task<Message> {
    let Some(board) = app
        .ui_state
        .update_pcb
        .as_ref()
        .and_then(|s| s.board.clone())
    else {
        return Task::none();
    };
    match app.open_path_reported(board) {
        Ok(task) => task,
        Err(why) => {
            if let Some(state) = app.ui_state.update_pcb.as_mut() {
                state.core.phase = Phase::Failed(why);
            }
            Task::none()
        }
    }
}
