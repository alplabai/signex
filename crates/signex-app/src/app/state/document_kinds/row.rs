//! A Component row: a draft of its library's table, addressed by library,
//! table and row, and never a file of its own.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_commands::admission::Subject;
use signex_engine::{RevisionDropped, StepMark, StepProvenance};
use signex_types::format_version::FormatVersion;

use super::steps::refuse_no_step;
use super::{
    AgentSteps, AskSaveAs, CopiedDocument, DocumentStatus, FileReader, GroupSteps, InstallLoaded,
    InstalledCopy, KeptRevisions, LibraryDrafts, NeverSaved, NewPath, OpenDocumentKind, OpenFile,
    PathTest, ReadRefusal, RecoveryCopies, SaveAs, SaveLanded, SavedMarks, SettleFor, SettleScope,
    SpellingTwins, StepHistory, TrackedStates, WaitingSave, not_saved_automatically,
    not_saved_by_path, not_stepped_by_command,
};
use crate::app::command::Ran;
use crate::app::document::{DocumentKey, UnsavedDocuments};
use crate::app::document_read::LoadedDocument;
use crate::app::handlers::document_files::save_sheet_and_project;
use crate::app::restore_job::RestoreKind;
use crate::app::state::{DocumentState, QuitWaitUnsaved, RowWork};
use crate::app::{Message, Signex, TabKind};
use crate::autosave::RestoredDocument;
use crate::library::state::{EditorAddress, has_typed_text};

pub(super) struct RowKind;

impl OpenDocumentKind for RowKind {
    /// No file is a row: every list of files goes past it.
    fn holds(&self, _app: &Signex, _path: &Path) -> bool {
        false
    }

    /// Not held by a path: its draft answers under its address.
    fn status(&self, _docs: &DocumentState, _path: &Path) -> Option<DocumentStatus> {
        None
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::ComponentEditor(_))
    }

    fn file_extensions(&self) -> &'static [&'static str] {
        &[]
    }

    fn noun(&self) -> &'static str {
        "component row"
    }

    /// None: the row is saved in its library's table.
    fn format(&self) -> Option<&'static FormatVersion> {
        None
    }

    /// Never: the tab's path is made up, no file is at it.
    fn reloads(&self, _tab: &TabKind) -> bool {
        false
    }

    fn probes_folder(&self, _tab: &TabKind) -> bool {
        false
    }

    fn follows_disk(&self) -> bool {
        false
    }

    fn held_over_switch(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn leased_over_switch(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn reread_after_switch(&self, _app: &mut Signex, _path: &Path) -> Option<Task<Message>> {
        None
    }

    fn grants_loose_folder(&self, _tab: &TabKind) -> bool {
        false
    }

    /// None: the tab writes no file of its own.
    fn history_file<'a>(&self, _tab: &'a TabKind, _path: &'a Path) -> Option<&'a Path> {
        None
    }

    /// As its library, which the row is a part of.
    fn restored_as(&self, tab: &TabKind) -> Option<RestoreKind> {
        self.shows(tab).then_some(RestoreKind::Library)
    }

    /// None: its library's adapter reads it again, on the UI side.
    fn file_reader(&self) -> Option<&'static dyn FileReader> {
        None
    }

    fn settle(&self, _app: &mut Signex, _path: &Path, _why: SettleFor) -> Result<(), String> {
        Ok(())
    }

    fn settle_drafts(&self, _app: &mut Signex, _scope: SettleScope) {}

    fn settle_mode(&self, _app: &mut Signex, _scope: SettleScope) -> bool {
        true
    }

    /// Refused: Save All writes the rows it is given by address, apart from
    /// the files.
    fn begin_save(
        &self,
        _app: &mut Signex,
        _path: &Path,
        _asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>> {
        Err(not_saved_automatically())
    }

    fn begin_path_save(
        &self,
        _app: &mut Signex,
        _path: &Path,
        _asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        Err(not_saved_by_path())
    }

    /// The row is saved by its own Save or by Save All; Ctrl+S here saves the
    /// project.
    fn begin_tab_save(
        &self,
        app: &mut Signex,
        _tab: &TabKind,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        save_sheet_and_project(app, path, None, asked_by)
    }

    fn waiting_save(&self) -> Option<WaitingSave> {
        None
    }

    fn save_landed(&self) -> Option<SaveLanded> {
        None
    }

    fn save_as(&self) -> Option<&'static SaveAs> {
        None
    }

    fn ask_save_as(&self) -> Option<AskSaveAs> {
        None
    }

    /// None: no file is a row.
    fn begin_overwrite(&self, _app: &mut Signex, _path: &Path) -> Option<Task<Message>> {
        None
    }

    fn step_history(&self) -> Option<&'static dyn StepHistory> {
        Some(&RowKind)
    }

    fn opens(&self) -> Option<OpenFile> {
        None
    }

    fn opens_tree_row(&self) -> Option<OpenFile> {
        None
    }

    fn installs_loaded(&self) -> Option<InstallLoaded> {
        None
    }

    fn show_parked(&self, _app: &mut Signex, _path: &Path, _title: &str, _front: bool) -> bool {
        false
    }

    fn superseded_title<'a>(&self, _read: &'a LoadedDocument) -> Option<&'a str> {
        None
    }

    fn group_steps(&self) -> Option<&'static dyn GroupSteps> {
        None
    }

    /// None: `revert` acts on a sheet or a board.
    fn agent_steps(&self, _app: &Signex, _path: &Path) -> Option<&'static dyn AgentSteps> {
        None
    }

    fn kept_revisions(&self) -> Option<&'static dyn KeptRevisions> {
        Some(&RowKind)
    }

    fn case_variant_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn spelling_twins(&self) -> Option<&'static dyn SpellingTwins> {
        None
    }

    /// No file is a row; see [`Self::unsaved_elsewhere`].
    fn library_drafts(&self) -> Option<&'static dyn LibraryDrafts> {
        None
    }

    /// None by path: the row's own save clears its flag.
    fn saved_marks(&self) -> Option<&'static dyn SavedMarks> {
        None
    }

    fn tracked_states(&self) -> Option<&'static dyn TrackedStates> {
        None
    }

    /// A row with its dirty flag or a half-typed value (#2132).
    fn unsaved_elsewhere(&self, app: &Signex) -> UnsavedDocuments {
        UnsavedDocuments {
            files: Vec::new(),
            rows: app.library.dirty_editors(&app.document_state.row_drafts),
        }
    }

    /// Each row with its edit count, its working copy and its typed text.
    fn mark_unsaved(&self, app: &Signex, unsaved: &UnsavedDocuments, mark: &mut QuitWaitUnsaved) {
        mark.rows = (unsaved.rows.iter())
            .filter_map(|at| Some((at.clone(), row_work(app, at)?)))
            .collect();
    }

    fn close_tab(
        &self,
        _app: &mut Signex,
        _idx: usize,
        _park_dirty: bool,
        _keep_session: bool,
    ) -> Option<Task<Message>> {
        None
    }

    /// Drop the row's editor, unless its draft stays (it is parked in
    /// `document_state.row_drafts`).
    fn release_closing_tab(&self, app: &mut Signex, _idx: usize, tab: &TabKind, park_dirty: bool) {
        let Some(row) = tab.as_component_editor() else {
            return;
        };
        let address = EditorAddress::new(row.library_path.clone(), row.table.clone(), row.row_id);
        let has_typed_text = has_typed_text(&app.library.editors, &address);
        let draft = app.document_state.row_drafts.get(&address);
        if draft.is_some_and(|draft| draft.stays_after_its_tab(park_dirty, has_typed_text)) {
            return;
        }
        app.close_row_editor(&address);
        app.library.alternate_generations.remove(&address);
    }

    fn release_closed(&self, _docs: &mut DocumentState, _path: &Path) {}

    fn keeps_disk_records(&self, _docs: &DocumentState, _path: &Path) -> bool {
        false
    }

    /// Nothing: the prompts discard their rows by address
    /// (`close_component_preview`).
    fn discard(&self, _app: &mut Signex, _path: &Path) -> Task<Message> {
        Task::none()
    }

    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        Some(&RowKind)
    }

    fn rekey_refusal(
        &self,
        _docs: &DocumentState,
        _old: &Path,
        _new: &Path,
    ) -> Option<&'static str> {
        None
    }

    /// Nothing: a row is addressed by its library, not by a file.
    fn rekey(&self, _app: &mut Signex, _old: &Path, _new: &Path) {}

    fn keyed_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn folder_rename_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    /// Nothing: a row has no file of its own.
    fn drop_gone(&self, _docs: &mut DocumentState, _is_gone: PathTest<'_>) {}

    fn rekey_moves_tab(&self, _tab: &TabKind) -> bool {
        false
    }

    fn stays_behind(
        &self,
        _docs: &DocumentState,
        _new_path: NewPath<'_>,
    ) -> Vec<(PathBuf, &'static str)> {
        Vec::new()
    }

    fn sweep_with_project(&self, _docs: &mut DocumentState, _closes: PathTest<'_>) {}
}

impl KeptRevisions for RowKind {
    /// When its history was opened, restarted or rebased.
    fn changed_at(&self, docs: &DocumentState, key: &DocumentKey) -> Option<u64> {
        let DocumentKey::Row(address) = key else {
            return None;
        };
        (docs.row_drafts.get(address)).map(|draft| draft.history.changed_at())
    }

    fn restore(
        &self,
        docs: &mut DocumentState,
        key: &DocumentKey,
        revision: u64,
    ) -> Option<Result<bool, RevisionDropped>> {
        let DocumentKey::Row(address) = key else {
            return None;
        };
        Some((docs.row_drafts.get_mut(address)?).restore_revision(revision))
    }

    /// The view drops what was typed or picked against the row before.
    fn restored(&self, app: &mut Signex, key: &DocumentKey) {
        let DocumentKey::Row(address) = key else {
            return;
        };
        if let Some(view) = app.library.editors.get_mut(address) {
            view.clear_edit_buffers();
        }
    }
}

impl StepHistory for RowKind {
    fn availability(&self, app: &Signex, key: &DocumentKey) -> Option<(bool, bool)> {
        let DocumentKey::Row(address) = key else {
            return None;
        };
        Some(app.component_history_of(address))
    }

    fn step(&self, app: &mut Signex, key: &DocumentKey, undo: bool) -> Option<bool> {
        let DocumentKey::Row(address) = key else {
            return None;
        };
        Some(app.step_component_editor_at(address, undo))
    }

    /// Refused, with or without a step to take.
    fn step_by_command(
        &self,
        app: &mut Signex,
        key: &DocumentKey,
        name: &str,
        undo: bool,
    ) -> Option<Ran> {
        let refusal = refuse_no_step(self.availability(app, key)?, undo);
        Some(refusal.unwrap_or_else(|| not_stepped_by_command(key, name)))
    }

    fn stamp_steps_after(
        &self,
        docs: &mut DocumentState,
        mark: StepMark,
        provenance: &Arc<StepProvenance>,
    ) {
        for draft in docs.row_drafts.values_mut() {
            draft.history.stamp_steps_after(mark, provenance);
        }
    }

    fn end_typing_runs(&self, _docs: &mut DocumentState) {}

    fn has_undone_step(&self, app: &Signex, key: &DocumentKey) -> bool {
        let DocumentKey::Row(address) = key else {
            return false;
        };
        (app.row_editor(address)).is_some_and(|editor| editor.draft.history.can_redo())
    }
}

/// The unsaved work of the row at `at`; `None` when no draft is held.
fn row_work(app: &Signex, at: &EditorAddress) -> Option<RowWork> {
    let draft = app.document_state.row_drafts.get(at)?;
    let typed = (app.library.editors.get(at))
        .map(|view| view.params_edit_buf.clone())
        .unwrap_or_default();
    Some(RowWork::of(draft, typed))
}

/// A row's copy is keyed by the made-up path of its tab.
impl RecoveryCopies for RowKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.row_drafts.keys())
            .map(EditorAddress::synthetic_tab_path)
            .collect()
    }

    /// A row with only half-typed text has nothing a copy could hold.
    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.row_drafts.iter())
            .filter(|(_, draft)| draft.dirty || draft.saving_row.is_some())
            .map(|(address, _)| address.synthetic_tab_path())
            .collect()
    }

    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        app.document_state.is_row_unsaved(path)
    }

    fn begin_copy(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        let bytes = app.row_autosave_bytes(path)?;
        app.autosave_bytes_task(path, bytes)
    }

    fn reads_copy_of(&self, path: &Path) -> bool {
        EditorAddress::is_synthetic_tab_path(path)
    }

    fn read_copy(
        &self,
        bytes: &[u8],
        _document: CopiedDocument<'_>,
    ) -> Result<RestoredDocument, ReadRefusal> {
        serde_json::from_slice(bytes)
            .map(RestoredDocument::Row)
            .map_err(ReadRefusal::malformed)
    }

    /// A row lives in its library, so a lease on the library holds it.
    fn leased_path(&self, app: &Signex, path: &Path) -> Option<PathBuf> {
        app.row_library_at(path)
    }

    fn shows_restored_copy(&self) -> bool {
        true
    }

    fn holds_as(&self, docs: &DocumentState, path: &Path, copy: &RestoredDocument) -> bool {
        matches!(copy, RestoredDocument::Row(_)) && docs.row_draft_at(path).is_some()
    }

    fn waits_for_its_save(&self, _docs: &DocumentState, _path: &Path) -> bool {
        false
    }

    fn never_saved(&self, _docs: &DocumentState, _path: &Path) -> Option<NeverSaved> {
        None
    }

    /// A row's id is its place in the library.
    fn keep_live_id(&self, _docs: &DocumentState, _path: &Path, _copy: &mut RestoredDocument) {}

    fn install_copy(
        &self,
        app: &mut Signex,
        path: &Path,
        copy: RestoredDocument,
    ) -> Result<InstalledCopy, RestoredDocument> {
        match copy {
            RestoredDocument::Row(row) => {
                app.restore_row_copy(path, *row);
                Ok(InstalledCopy::Done)
            }
            other => Err(other),
        }
    }
}
