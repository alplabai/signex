//! Apply: the confirmation when a chosen row deletes from the board or from
//! the schematic, then the PCB side as one labelled board step through Update
//! PCB's Execute path (refused, with nothing applied, once the board moved
//! since the read), then the schematic side (Back Annotate's edits and the
//! chosen takes of #2691) as one undo group across its sheets, then the board
//! links of parts added under a new uuid (#3509) as a board step of their own,
//! so a refused schematic side leaves every link as it was. All of these
//! steps carry one undo group: one Undo takes the Apply back, and a side
//! refused part-way takes back what already landed (#4146). A closed sheet
//! the schematic side reaches is stated again off the update thread first,
//! so nothing is applied when it changed on disk.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::app::engine_ids::app_ids;
use iced::Task;
use signex_engine::pcb::eco::{
    CompareReport, EcoChangeList, TakeRow, sheet_commands, take_commands,
};
use signex_i18n::{ids, t};

use super::CompareBoardMsg;
use super::read::CompareRead;
use super::state::PendingApply;
use crate::app::back_annotate::FileEdits;
use crate::app::sheet_write::{SheetWrite, disk_changed};
use crate::app::state::ProjectId;
use crate::app::update_pcb::file_name;
use crate::app::{Message, Signex, UndoGroupKind};
use crate::library::closed_sheets::FileStamp;
use signex_engine::UndoGroupId;

/// The log label of the schematic side's grouped write.
const LABEL: &str = "Compare Board with Schematic";

/// A closed sheet an Apply reaches, with the stamp it was read at.
pub(crate) type SheetStamp = (PathBuf, Option<FileStamp>);

/// What an Apply changed: the rows taken to the board and to the
/// schematic, and the sheets the schematic side wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AppliedCompare {
    pub(crate) to_pcb: usize,
    pub(crate) to_schematic: usize,
    pub(crate) sheets: usize,
}

/// What the schematic side writes to one sheet file.
#[derive(Debug, Default)]
struct SheetSide {
    edits: Option<FileEdits>,
    takes: Vec<TakeRow>,
}

impl Signex {
    /// The report no longer describes the board or the design: the board
    /// moved past its revision, or a sheet either read used was edited,
    /// closed or opened since.
    pub fn compare_board_stale(&self) -> bool {
        compare_board_stale(self)
    }

    /// Why Apply cannot run now: the board is parked, read-only or gone, or
    /// the report is stale.
    pub fn compare_board_apply_block(&self) -> Option<String> {
        compare_board_apply_block(self)
    }

    /// Apply: with a chosen row that deletes from the board or from the
    /// schematic, the confirmation listing the deletions opens first.
    pub(super) fn request_compare_apply(&mut self) -> Task<Message> {
        request_compare_apply(self)
    }

    /// Plan an Apply of `report`, read as `read` for project `project`: both
    /// lists ticked as its directions say, the Back Annotate edits and the
    /// chosen takes by sheet file, and the closed sheets they reach with the
    /// stamp each was read at. The dialog and
    /// `apply_board_schematic_differences` both plan here.
    pub(crate) fn plan_compare_apply(
        &self,
        project: ProjectId,
        report: &CompareReport,
        read: &CompareRead,
    ) -> Result<(PendingApply, Vec<SheetStamp>), String> {
        plan_compare_apply(self, project, report, read)
    }

    /// Plan both sides from the directions now, state the closed sheets the
    /// schematic side reaches, then apply exactly that plan.
    pub(super) fn start_compare_apply(&mut self) -> Task<Message> {
        start_compare_apply(self)
    }

    /// The closed sheets were stated again: apply the plan, or refuse when
    /// one of them changed on disk since the read.
    pub(super) fn compare_disk_checked(
        &mut self,
        job: u64,
        result: Result<Vec<PathBuf>, String>,
    ) -> Task<Message> {
        compare_disk_checked(self, job, result)
    }

    /// Apply `pending`: the PCB side, then the schematic side, as one undo
    /// group (#4146). A refusal of either side applies nothing. On success
    /// the dialog closes.
    fn finish_compare_apply(&mut self, pending: PendingApply) -> Task<Message> {
        finish_compare_apply(self, pending)
    }

    /// The PCB side of `pending` as one labelled board step, then its
    /// schematic side as one undo group, then the board links of the parts
    /// it added under a new uuid as a board step of their own, and the line
    /// in Messages: the dialog's Apply and
    /// `apply_board_schematic_differences` both end here, as one undo
    /// group (#4146). A refused PCB side applies nothing; a refused
    /// schematic side or links step takes the board step back and says so.
    pub(crate) fn apply_compare_plan(
        &mut self,
        board: &Path,
        read: &CompareRead,
        pending: PendingApply,
    ) -> Result<AppliedCompare, String> {
        apply_compare_plan(self, board, read, pending)
    }

    /// Write the Back Annotate `edits` and the `takes` into their sheets as
    /// ONE undo group. A sheet no engine holds is loaded from the copy the
    /// read took; one not in `checked` (stated again since the read) refuses
    /// the whole write. The number of sheets changed, or why nothing was.
    fn write_compare_schematic(
        &mut self,
        read: &CompareRead,
        group: UndoGroupId,
        edits: BTreeMap<PathBuf, FileEdits>,
        takes: BTreeMap<PathBuf, Vec<TakeRow>>,
        checked: &BTreeSet<PathBuf>,
    ) -> Result<usize, String> {
        write_compare_schematic(self, read, group, edits, takes, checked)
    }

    /// An Apply refused part-way (#4146): every step of `group` already on
    /// the board and the sheets is taken back, with nothing left to redo,
    /// and a sheet the write loaded goes again. Whether the board holds no
    /// step of `group` after it: a lease can refuse the take-back.
    fn take_back_compare_apply(&mut self, board: &Path, group: UndoGroupId) -> bool {
        take_back_compare_apply(self, board, group)
    }

    /// The board at `board` holds steps of `group`: record it with the
    /// group's sheets, so Undo and Redo move them all as one (#4146).
    fn record_compare_board_steps(&mut self, board: &Path, group: UndoGroupId) {
        record_compare_board_steps(self, board, group)
    }

    /// Keep the dialog open with `why` shown; Messages gets it too, whole:
    /// most reasons follow a full sheet path (#3489).
    pub(super) fn refuse_compare_apply(&mut self, why: String) -> Task<Message> {
        refuse_compare_apply(self, why)
    }
}

fn compare_board_stale(app: &Signex) -> bool {
    let Some(state) = app.ui_state.compare_board.as_ref() else {
        return false;
    };
    let (Some(report), Some(read)) = (state.report.as_ref(), state.read.as_ref()) else {
        return false;
    };
    app.compare_read_stale(&state.board, report, read)
}

fn compare_board_apply_block(app: &Signex) -> Option<String> {
    let state = app.ui_state.compare_board.as_ref()?;
    if let Some(why) = app.board_block_in(&state.board, &app.ui_state.i18n) {
        return Some(why);
    }
    app.compare_board_stale()
        .then(|| t!(app.ui_state.i18n, ids::COMPARE_BOARD_STALE).into_string())
}

fn request_compare_apply(app: &mut Signex) -> Task<Message> {
    let Some(state) = app.ui_state.compare_board.as_mut() else {
        return Task::none();
    };
    let Some(report) = state.ready_report() else {
        return Task::none();
    };
    if report.counts().applied() == 0 {
        return Task::none();
    }
    if !report.board_deletions().is_empty() || !report.schematic_deletions().is_empty() {
        state.confirming = true;
        return Task::none();
    }
    app.start_compare_apply()
}

fn plan_compare_apply(
    app: &Signex,
    project: ProjectId,
    report: &CompareReport,
    read: &CompareRead,
) -> Result<(PendingApply, Vec<SheetStamp>), String> {
    let (eco, links, back) = report.apply_lists();
    let edits = app.back_annotate_edits(project, &back, &read.back)?;
    let mut takes: BTreeMap<PathBuf, Vec<TakeRow>> = BTreeMap::new();
    for take in report.chosen_takes() {
        let Some(files) = read.take_files.get(&take.key).filter(|f| !f.is_empty()) else {
            return Err(t!(app.ui_state.i18n, ids::BACK_ANNOTATE_NO_FILE).into_string());
        };
        // A Remove from schematic goes to every file holding one of the
        // part's units, all in the one group write below.
        for file in files {
            takes.entry(file.clone()).or_default().push(take.clone());
        }
    }
    let files: BTreeSet<&PathBuf> = edits.keys().chain(takes.keys()).collect();
    let to_check: Vec<(PathBuf, Option<FileStamp>)> = files
        .into_iter()
        .filter(|file| !app.document_state.engines.contains_key(*file))
        .map(|file| (file.clone(), read.back.stamps.get(file).copied().flatten()))
        .collect();
    let pending = PendingApply {
        eco,
        links,
        back,
        edits,
        takes,
        checked: to_check.iter().map(|(file, _)| file.clone()).collect(),
    };
    Ok((pending, to_check))
}

fn start_compare_apply(app: &mut Signex) -> Task<Message> {
    if let Some(why) = app.compare_board_apply_block() {
        return app.refuse_compare_apply(why);
    }
    let Some(state) = app.ui_state.compare_board.as_ref() else {
        return Task::none();
    };
    let (Some(report), Some(read)) = (state.ready_report(), state.read.clone()) else {
        return Task::none();
    };
    let (pending, to_check) = match app.plan_compare_apply(state.project, report, &read) {
        Ok(plan) => plan,
        Err(why) => return app.refuse_compare_apply(why),
    };
    if to_check.is_empty() {
        return app.finish_compare_apply(pending);
    }
    let Some(state) = app.ui_state.compare_board.as_mut() else {
        return Task::none();
    };
    state.checking = true;
    state.pending = Some(pending);
    state.error = None;
    let job = state.job;
    Task::perform(
        crate::app::path_op_jobs::run_blocking(move || disk_changed(&to_check)),
        move |result| Message::from(CompareBoardMsg::DiskChecked { job, result }),
    )
}

fn compare_disk_checked(
    app: &mut Signex,
    job: u64,
    result: Result<Vec<PathBuf>, String>,
) -> Task<Message> {
    let Some(state) = app.ui_state.compare_board.as_mut() else {
        return Task::none();
    };
    if state.job != job || !state.checking {
        return Task::none();
    }
    state.checking = false;
    let pending = state.pending.take();
    match (result, pending) {
        (Err(why), _) => app.refuse_compare_apply(why),
        (Ok(changed), _) if !changed.is_empty() => {
            let why = t!(
                app.ui_state.i18n,
                ids::COMPARE_BOARD_DISK_CHANGED,
                "path" => changed[0].display().to_string()
            )
            .into_string();
            app.refuse_compare_apply(why)
        }
        (Ok(_), Some(pending)) => app.finish_compare_apply(pending),
        (Ok(_), None) => Task::none(),
    }
}

fn finish_compare_apply(app: &mut Signex, pending: PendingApply) -> Task<Message> {
    if let Some(why) = app.compare_board_apply_block() {
        return app.refuse_compare_apply(why);
    }
    let Some(state) = app.ui_state.compare_board.as_ref() else {
        return Task::none();
    };
    let board = state.board.clone();
    let Some(read) = state.read.clone() else {
        return Task::none();
    };
    match app.apply_compare_plan(&board, &read, pending) {
        Ok(_) => {
            app.ui_state.compare_board = None;
            Task::none()
        }
        Err(why) => app.refuse_compare_apply(why),
    }
}

fn apply_compare_plan(
    app: &mut Signex,
    board: &Path,
    read: &CompareRead,
    pending: PendingApply,
) -> Result<AppliedCompare, String> {
    let applying = |list: &EcoChangeList| list.rows.iter().filter(|r| list.applies(r)).count();
    let board_rows = applying(&pending.eco);
    let links = applying(&pending.links);
    let to_pcb = board_rows + links;
    let taken: usize = pending.takes.values().map(Vec::len).sum();
    let to_schematic = pending.back.rows.iter().filter(|r| r.applies()).count() + taken;
    let label = t!(app.ui_state.i18n, ids::COMPARE_BOARD_TITLE).into_string();
    // #4146: the board steps and the sheet entries share one undo group, so
    // one Undo takes the whole Apply back, and a refusal part-way takes back
    // what already landed.
    let group = app.mint_undo_group();
    let mut link_list = pending.links;
    if board_rows > 0 {
        app.execute_eco_list_in_group(board, &pending.eco, &label, group)?;
        // The links follow the step just made, at the board's revision
        // after it.
        if let Some(engine) = app.document_state.board_engine(board) {
            link_list.revision = engine.revision();
        }
    }
    let mut sheets = 0;
    if !pending.edits.is_empty() || !pending.takes.is_empty() {
        let (edits, takes) = (pending.edits, pending.takes);
        let written = app.write_compare_schematic(read, group, edits, takes, &pending.checked);
        match written {
            Ok(written) => sheets = written,
            Err(why) if board_rows > 0 => {
                let id = if app.take_back_compare_apply(board, group) {
                    ids::COMPARE_BOARD_SCHEMATIC_REFUSED
                } else {
                    ids::COMPARE_BOARD_SCHEMATIC_REFUSED_KEPT
                };
                return Err(t!(app.ui_state.i18n, id, "why" => why).into_string());
            }
            Err(why) => return Err(why),
        }
    }
    if links > 0
        && let Err(why) = app.execute_eco_list_in_group(board, &link_list, &label, group)
    {
        if app.take_back_compare_apply(board, group) {
            return Err(why);
        }
        let kept = ids::COMPARE_BOARD_LINKS_REFUSED_KEPT;
        return Err(t!(app.ui_state.i18n, kept, "why" => why).into_string());
    }
    app.record_compare_board_steps(board, group);
    crate::diagnostics::log_info(
        t!(
            app.ui_state.i18n,
            ids::COMPARE_BOARD_DONE,
            "pcb" => to_pcb,
            "board" => file_name(board),
            "schematic" => to_schematic
        )
        .into_string(),
    );
    Ok(AppliedCompare {
        to_pcb,
        to_schematic,
        sheets,
    })
}

fn take_back_compare_apply(app: &mut Signex, board: &Path, group: UndoGroupId) -> bool {
    if let Err(error) = app.discard_board_group(board, group) {
        crate::diagnostics::log_error(
            &format!("{LABEL}: could not take back the board step"),
            &anyhow::anyhow!(error.to_string()),
        );
    }
    let board_back =
        !(app.document_state.board_engine(board)).is_some_and(|e| e.has_undo_group(group));
    sheets_back_from_group(app, group, board_back.then_some(board));
    board_back
}

/// Take back every sheet entry of `group`. Its record goes once no history
/// holds the group; until then it stays without the documents taken back,
/// `board` among them when given (#4176).
fn sheets_back_from_group(app: &mut Signex, group: UndoGroupId, board: Option<&Path>) {
    let Some(record) = app.document_state.take_undo_group_record(group) else {
        return;
    };
    let mut taken: Vec<PathBuf> = board.map(Path::to_path_buf).into_iter().collect();
    for path in &record.live {
        let Some(discard) = app.document_state.discard_sheet_group_top(path, group) else {
            continue;
        };
        if let Some(error) = &discard.error {
            crate::diagnostics::log_error(
                &format!("{LABEL}: could not put back '{}'", path.display()),
                &anyhow::anyhow!(error.to_string()),
            );
        }
        crate::app::projector::log_notices(&app.ui_state.i18n, &discard.notices);
        if discard.taken {
            taken.push(path.clone());
        }
        // #4176: a sheet whose revision moved follows it, on an error too.
        if record.parked.contains(path) {
            app.abandon_parked_sheet(path);
        } else if let Some(patch) = discard.settle_patch() {
            app.after_sheet_change(path, patch);
        }
    }
    (app.document_state).settle_taken_group(group, Some(record), &taken);
}

fn record_compare_board_steps(app: &mut Signex, board: &Path, group: UndoGroupId) {
    let held = (app.document_state.board_engine(board)).is_some_and(|e| e.has_undo_group(group));
    if !held {
        return;
    }
    let kind = UndoGroupKind::CompareBoard;
    (app.document_state).add_board_to_undo_group(group, board, kind);
}

fn write_compare_schematic(
    app: &mut Signex,
    read: &CompareRead,
    group: UndoGroupId,
    edits: BTreeMap<PathBuf, FileEdits>,
    takes: BTreeMap<PathBuf, Vec<TakeRow>>,
    checked: &BTreeSet<PathBuf>,
) -> Result<usize, String> {
    let mut sides: BTreeMap<PathBuf, SheetSide> = BTreeMap::new();
    for (file, edit) in edits {
        sides.entry(file).or_default().edits = Some(edit);
    }
    for (file, rows) in takes {
        sides.entry(file).or_default().takes = rows;
    }
    if let Some(why) = app.unchecked_closed_sheet(sides.keys(), checked) {
        return Err(why);
    }
    let write = SheetWrite {
        label: LABEL,
        outcome: "updated from the board",
        kind: UndoGroupKind::BackAnnotate,
        loaded: &read.back.loaded,
    };
    let result = app.write_sheets_in_group(&write, group, sides, |document, side| {
        let mut commands = side
            .edits
            .as_ref()
            .map(|(single, edits)| sheet_commands(document, edits, *single))
            .unwrap_or_default();
        commands.extend(take_commands(document, &side.takes, &mut app_ids()));
        commands
    });
    result.map_err(|refusal| app.sheet_write_refusal_text(refusal))
}

fn refuse_compare_apply(app: &mut Signex, why: String) -> Task<Message> {
    if why.is_empty() {
        return Task::none();
    }
    crate::diagnostics::log_worded_warning(
        t!(app.ui_state.i18n, ids::COMPARE_BOARD_REFUSED, "why" => why.as_str()).into_string(),
    );
    if let Some(state) = app.ui_state.compare_board.as_mut() {
        state.error = Some(why);
        state.confirming = false;
        state.checking = false;
        state.pending = None;
    }
    Task::none()
}
