//! Validate and Execute. Execute writes the ticked rows into every changed
//! sheet as ONE undo group (`app/sheet_write.rs`): a sheet that is not open
//! is loaded from the copy the read took and left unsaved, after its file is
//! stated again off the UI thread; nothing is written to disk. A list that
//! no longer describes the board or the sheets is refused (Refresh).

use std::collections::BTreeMap;
use std::path::PathBuf;

use iced::Task;
use signex_engine::pcb::eco::{BackChangeList, SheetEdit, sheet_commands};
use signex_i18n::{ids, t};

use super::{BackAnnotateMsg, BackRead, PendingWrite};
use crate::app::sheet_write::{SheetWrite, SheetWriteRefusal, disk_changed};
use crate::app::{Message, Signex, UndoGroupKind};

const LABEL: &str = "Back Annotate";

/// The edits of one sheet file: whether it is placed once, and its edits.
pub(crate) type FileEdits = (bool, Vec<SheetEdit>);

impl Signex {
    /// The list no longer describes the board or the design: the board moved
    /// past its revision, or a sheet the read used was edited, closed or
    /// opened since.
    pub fn back_annotate_stale(&self) -> bool {
        let Some(state) = self.ui_state.back_annotate.as_ref() else {
            return false;
        };
        let (Some(list), Some(read), Some(board)) = (
            state.list.as_ref(),
            state.read.as_ref(),
            state.board.as_deref(),
        ) else {
            return false;
        };
        self.back_read_stale(list, read, board)
    }

    /// `list`, read as `read` against `board`, no longer describes them:
    /// the dialog's check and the operand form's (#2470).
    pub(crate) fn back_read_stale(
        &self,
        list: &BackChangeList,
        read: &BackRead,
        board: &std::path::Path,
    ) -> bool {
        let board_moved = self
            .document_state
            .board_engine(board)
            .is_none_or(|engine| engine.revision() != list.revision);
        let sheet_edited = read.sheet_revisions.iter().any(|(path, then)| {
            let now = self.document_state.engines.get(path).map(|e| e.revision());
            now != *then
        });
        board_moved || sheet_edited
    }

    /// Validate: would the ticked rows apply to every sheet? Runs them on
    /// copies of the sheets.
    pub(super) fn validate_back_annotate(&mut self) {
        let verdict = self.back_annotate_plan().and_then(|(_, read, edits)| {
            for (file, (single, file_edits)) in &edits {
                let document = match self.document_state.engines.get(file) {
                    Some(engine) => engine.document().clone(),
                    None => read.loaded.get(file).cloned().ok_or_else(|| {
                        self.back_annotate_text_path(ids::BACK_ANNOTATE_NOT_LOADED, file)
                    })?,
                };
                if document.is_read_only() {
                    return Err(self.back_annotate_text_path(ids::BACK_ANNOTATE_READ_ONLY, file));
                }
                let commands = sheet_commands(&document, file_edits, *single);
                let mut engine = signex_engine::Engine::new(document)
                    .map(crate::app::engine_ids::with_app_ids)
                    .map_err(|e| self.back_annotate_refused(file, &e.to_string()))?;
                engine
                    .execute_batch(commands)
                    .map_err(|e| self.back_annotate_refused(file, &e.to_string()))?;
            }
            Ok(())
        });
        if let Some(state) = self.ui_state.back_annotate.as_mut() {
            state.validation = Some(verdict);
        }
    }

    /// Execute: plan the writes from the ticks now, state the closed sheets
    /// they reach again, then write exactly that plan. The ticks and Refresh
    /// are off while the check runs.
    pub(super) fn execute_back_annotate(&mut self) -> Task<Message> {
        let (list, read, edits) = match self.back_annotate_plan() {
            Ok(plan) => plan,
            Err(why) => return self.refuse_back_annotate_execute(why),
        };
        let to_check = self.closed_sheets_to_check(&read, &edits);
        let pending = PendingWrite {
            checked: to_check.iter().map(|(file, _)| file.clone()).collect(),
            rows: list.rows.iter().filter(|r| r.applies()).count(),
            edits,
        };
        if to_check.is_empty() {
            return self.write_back_annotate(pending);
        }
        let Some(state) = self.ui_state.back_annotate.as_mut() else {
            return Task::none();
        };
        state.checking = true;
        state.pending = Some(pending);
        state.validation = None;
        let job = state.job;
        Task::perform(
            crate::app::path_op_jobs::run_blocking(move || disk_changed(&to_check)),
            move |result| Message::from(BackAnnotateMsg::DiskChecked { job, result }),
        )
    }

    /// The closed sheets were stated again: write the plan Execute made, or
    /// refuse when one of them changed on disk since the read.
    pub(super) fn back_annotate_disk_checked(
        &mut self,
        job: u64,
        result: Result<Vec<PathBuf>, String>,
    ) -> Task<Message> {
        let Some(state) = self.ui_state.back_annotate.as_mut() else {
            return Task::none();
        };
        if state.job != job || !state.checking {
            return Task::none();
        }
        state.checking = false;
        let pending = state.pending.take();
        match (result, pending) {
            (Err(why), _) => self.refuse_back_annotate_execute(why),
            (Ok(changed), _) if !changed.is_empty() => {
                let why =
                    self.back_annotate_text_path(ids::BACK_ANNOTATE_DISK_CHANGED, &changed[0]);
                self.refuse_back_annotate_execute(why)
            }
            (Ok(_), Some(pending)) => self.write_back_annotate(pending),
            (Ok(_), None) => Task::none(),
        }
    }

    /// Write `pending` as one undo group, after checking again what can have
    /// moved: a stale list, or a sheet no engine holds that the plan did not
    /// state again, refuses it. On success the dialog closes.
    fn write_back_annotate(&mut self, pending: PendingWrite) -> Task<Message> {
        let Some(read) = self
            .ui_state
            .back_annotate
            .as_ref()
            .and_then(|s| s.read.clone())
        else {
            return Task::none();
        };
        if let Some(why) = self.back_annotate_change_refusal() {
            return self.refuse_back_annotate_execute(why);
        }
        if self.back_annotate_stale() {
            let why = t!(self.ui_state.i18n, ids::BACK_ANNOTATE_STALE).into_string();
            return self.refuse_back_annotate_execute(why);
        }
        match self.write_back_annotation(&read, pending.edits, &pending.checked) {
            Ok(sheets) => {
                crate::diagnostics::log_info(
                    t!(
                        self.ui_state.i18n,
                        ids::BACK_ANNOTATE_DONE,
                        "count" => pending.rows,
                        "sheets" => sheets
                    )
                    .into_string(),
                );
                self.ui_state.back_annotate = None;
                Task::none()
            }
            Err(why) => self.refuse_back_annotate_execute(why),
        }
    }

    /// Block the value rows of `list` (read as `read` for project `owner`)
    /// whose sheet file another open project reaches: a value written there
    /// would change that project's part too (#1224).
    pub(crate) fn block_values_shared_elsewhere(
        &self,
        owner: crate::app::state::ProjectId,
        read: &BackRead,
        list: &mut BackChangeList,
    ) {
        let shared: std::collections::HashSet<(
            signex_types::schematic::InstancePath,
            Vec<uuid::Uuid>,
        )> = read
            .files
            .iter()
            .filter(|(_, part)| self.shared_with_project_other_than(owner, &part.file))
            .map(|(key, _)| key.clone())
            .collect();
        list.block_shared_values(|sheet, units| shared.contains(&(sheet.clone(), units.to_vec())));
    }

    /// The closed sheet files `edits` reaches, with the stamp each was read
    /// at, for the disk check before the write.
    pub(crate) fn closed_sheets_to_check(
        &self,
        read: &BackRead,
        edits: &BTreeMap<PathBuf, FileEdits>,
    ) -> Vec<(PathBuf, Option<crate::library::closed_sheets::FileStamp>)> {
        edits
            .keys()
            .filter(|file| !self.document_state.engines.contains_key(*file))
            .map(|file| (file.clone(), read.stamps.get(file).copied().flatten()))
            .collect()
    }

    /// Write `edits` into their sheets as ONE Back Annotate undo group. A
    /// sheet no engine holds is loaded from the copy `read` took; one not in
    /// `checked` (stated again since the read) refuses the whole write. The
    /// number of sheets changed, or why nothing was. Compare Board with
    /// Schematic's Apply writes its edits with its takes instead
    /// (`compare_board/apply.rs`), through the same checks.
    pub(crate) fn write_back_annotation(
        &mut self,
        read: &BackRead,
        edits: BTreeMap<PathBuf, FileEdits>,
        checked: &std::collections::BTreeSet<PathBuf>,
    ) -> Result<usize, String> {
        if let Some(why) = self.unchecked_closed_sheet(edits.keys(), checked) {
            return Err(why);
        }
        let write = SheetWrite {
            label: LABEL,
            outcome: "back-annotated",
            kind: UndoGroupKind::BackAnnotate,
            loaded: &read.loaded,
        };
        let result = self.write_sheets_as_group(&write, edits, |document, (single, edits)| {
            sheet_commands(document, edits, *single)
        });
        result.map_err(|refusal| self.sheet_write_refusal_text(refusal))
    }

    /// Why a grouped write of Back Annotate (or of Compare Board with
    /// Schematic's schematic side) changed nothing, in words.
    pub(crate) fn sheet_write_refusal_text(&self, refusal: SheetWriteRefusal) -> String {
        let (id, path) = match refusal {
            SheetWriteRefusal::Busy(p) => (ids::BACK_ANNOTATE_BUSY, p),
            SheetWriteRefusal::ReadOnly(p) => (ids::BACK_ANNOTATE_READ_ONLY, p),
            SheetWriteRefusal::NotLoaded(p) => (ids::BACK_ANNOTATE_NOT_LOADED, p),
            SheetWriteRefusal::NotChanged(p) => (ids::BACK_ANNOTATE_NOT_CHANGED, p),
        };
        self.back_annotate_text_path(id, &path)
    }

    /// Why a write to `files` is refused: one no engine holds was not
    /// stated again since the read (`checked`). `None`: every one was.
    pub(crate) fn unchecked_closed_sheet<'a>(
        &self,
        mut files: impl Iterator<Item = &'a PathBuf>,
        checked: &std::collections::BTreeSet<PathBuf>,
    ) -> Option<String> {
        let file = files.find(|file| {
            !self.document_state.engines.contains_key(*file) && !checked.contains(*file)
        })?;
        Some(self.back_annotate_text_path(ids::BACK_ANNOTATE_DISK_CHANGED, file))
    }

    /// The ready list, its read and its edits per sheet file, or why Execute
    /// and Validate cannot run.
    #[allow(clippy::type_complexity)]
    fn back_annotate_plan(
        &self,
    ) -> Result<
        (
            BackChangeList,
            std::sync::Arc<BackRead>,
            BTreeMap<PathBuf, FileEdits>,
        ),
        String,
    > {
        let Some(state) = self.ui_state.back_annotate.as_ref() else {
            return Err(String::new());
        };
        let (Some(list), Some(read)) = (state.ready_list(), state.read.clone()) else {
            return Err(String::new());
        };
        if let Some(why) = self.back_annotate_change_refusal() {
            return Err(why);
        }
        if self.back_annotate_stale() {
            return Err(t!(self.ui_state.i18n, ids::BACK_ANNOTATE_STALE).into_string());
        }
        let by_file = self.back_annotate_edits(state.project, list, &read)?;
        Ok((list.clone(), read, by_file))
    }

    /// The edits of the rows of `list` that apply, by sheet file of
    /// `project`, or why one has no file. Staleness is the caller's check.
    pub(crate) fn back_annotate_edits(
        &self,
        project: crate::app::state::ProjectId,
        list: &BackChangeList,
        read: &BackRead,
    ) -> Result<BTreeMap<PathBuf, FileEdits>, String> {
        let mut by_file: BTreeMap<PathBuf, FileEdits> = BTreeMap::new();
        for edit in list.sheet_edits() {
            let key = (edit.placement.clone(), edit.units.clone());
            let Some(part) = read.files.get(&key) else {
                return Err(t!(self.ui_state.i18n, ids::BACK_ANNOTATE_NO_FILE).into_string());
            };
            // A sheet another open project reaches keeps its `reference`
            // for that project: write a per-placement entry instead (#1224).
            let single = part.single && !self.shared_with_project_other_than(project, &part.file);
            by_file
                .entry(part.file.clone())
                .or_insert_with(|| (single, Vec::new()))
                .1
                .push(edit);
        }
        Ok(by_file)
    }

    /// Keep the dialog open with `why` shown; the Messages panel gets it too,
    /// whole: most reasons follow a full sheet path (#3489).
    pub(super) fn refuse_back_annotate_execute(&mut self, why: String) -> Task<Message> {
        if why.is_empty() {
            return Task::none();
        }
        crate::diagnostics::log_worded_warning(format!("{LABEL}: nothing was changed: {why}"));
        if let Some(state) = self.ui_state.back_annotate.as_mut() {
            state.validation = Some(Err(why));
            state.checking = false;
            state.pending = None;
        }
        Task::none()
    }

    fn back_annotate_text_path(
        &self,
        id: signex_i18n::MessageId,
        path: &std::path::Path,
    ) -> String {
        t!(self.ui_state.i18n, id, "path" => path.display().to_string()).into_string()
    }

    fn back_annotate_refused(&self, path: &std::path::Path, why: &str) -> String {
        t!(
            self.ui_state.i18n,
            ids::BACK_ANNOTATE_REFUSED,
            "path" => path.display().to_string(),
            "why" => why
        )
        .into_string()
    }
}
