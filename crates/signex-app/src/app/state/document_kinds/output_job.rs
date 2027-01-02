//! An Export Job: a draft held by path (`app/output_job/document`), parked
//! once a dirty tab closed.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;
use signex_types::format_version::FormatVersion;
use signex_types::output_job::{
    OUTPUT_JOB_EXTENSION, OutputJob, SNXOUT_VERSION, encode_output_job_draft, parse_output_job,
};

use super::file_reader::text_of;
use super::{
    AgentSteps, AskSaveAs, CopiedDocument, DocumentStatus, FileReader, GroupSteps, InstallLoaded,
    InstalledCopy, KeptRevisions, LibraryDrafts, NeverSaved, NewPath, OpenDocumentKind, OpenFile,
    PathTest, ReadRefusal, RecoveryCopies, SaveAs, SaveLanded, SaveStatus, SavedMarks, SettleFor,
    SettleScope, SpellingTwins, StepHistory, TrackedStates, WaitingSave,
};
use crate::app::document::UnsavedDocuments;
use crate::app::document_read::LoadedDocument;
use crate::app::path_ops::PathOpId;
use crate::app::restore_job::RestoreKind;
use crate::app::state::{DocumentState, QuitWaitUnsaved};
use crate::app::{Message, Signex, TabKind};
use crate::autosave::RestoredDocument;

pub(super) struct OutputJobKind;

fn begin_waiting_save(
    app: &mut Signex,
    path: &Path,
    asked_by: Subject,
    queued_before: Option<PathOpId>,
) -> anyhow::Result<Task<Message>> {
    app.begin_output_job_save(path, asked_by, queued_before)
}

impl OpenDocumentKind for OutputJobKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        app.document_state.output_jobs.contains_key(path)
    }

    /// Never read-only: the reader refuses a job from a newer Signex.
    fn status(&self, docs: &DocumentState, path: &Path) -> Option<DocumentStatus> {
        docs.output_jobs.contains_key(path).then(|| DocumentStatus {
            is_unsaved: docs.is_document_dirty(path),
            save: SaveStatus::recorded(docs, path),
            read_only: None,
            save_refused: None,
        })
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::OutputJob)
    }

    fn file_extensions(&self) -> &'static [&'static str] {
        &[OUTPUT_JOB_EXTENSION]
    }

    fn noun(&self) -> &'static str {
        "Export Job"
    }

    fn format(&self) -> Option<&'static FormatVersion> {
        Some(&SNXOUT_VERSION)
    }

    /// Not here: a job reads its file back itself (`reload_output_job_at`).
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

    /// Not when it is shown: only a person's save of it asks for the folder.
    fn grants_loose_folder(&self, _tab: &TabKind) -> bool {
        false
    }

    /// None today: see [`Self::restored_as`].
    fn history_file<'a>(&self, _tab: &'a TabKind, _path: &'a Path) -> Option<&'a Path> {
        None
    }

    /// None today: an Export Job is not restored from History yet.
    fn restored_as(&self, _tab: &TabKind) -> Option<RestoreKind> {
        None
    }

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

    fn begin_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>> {
        app.begin_output_job_save(path, asked_by, None).map(Some)
    }

    fn begin_path_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        app.begin_output_job_save(path, asked_by, None)
    }

    /// The job's save raises its own refusals.
    fn begin_tab_save(
        &self,
        app: &mut Signex,
        _tab: &TabKind,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        app.begin_output_job_save(path, asked_by, None)
    }

    fn waiting_save(&self) -> Option<WaitingSave> {
        Some(begin_waiting_save)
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

    fn begin_overwrite(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        app.overwrite_output_job_at(path)
    }

    /// None: an Export Job keeps no undo steps.
    fn step_history(&self) -> Option<&'static dyn StepHistory> {
        None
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
        None
    }

    /// Not guarded: two spellings of one job are two documents today.
    fn case_variant_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn spelling_twins(&self) -> Option<&'static dyn SpellingTwins> {
        None
    }

    fn library_drafts(&self) -> Option<&'static dyn LibraryDrafts> {
        None
    }

    fn saved_marks(&self) -> Option<&'static dyn SavedMarks> {
        None
    }

    fn tracked_states(&self) -> Option<&'static dyn TrackedStates> {
        None
    }

    fn unsaved_elsewhere(&self, _app: &Signex) -> UnsavedDocuments {
        UnsavedDocuments::default()
    }

    fn mark_unsaved(
        &self,
        _app: &Signex,
        _unsaved: &UnsavedDocuments,
        _mark: &mut QuitWaitUnsaved,
    ) {
    }

    fn close_tab(
        &self,
        app: &mut Signex,
        idx: usize,
        park_dirty: bool,
        keep_session: bool,
    ) -> Option<Task<Message>> {
        Some(app.close_output_job_tab(idx, park_dirty, keep_session))
    }

    fn release_closing_tab(
        &self,
        _app: &mut Signex,
        _idx: usize,
        _tab: &TabKind,
        _park_dirty: bool,
    ) {
    }

    fn release_closed(&self, _docs: &mut DocumentState, _path: &Path) {}

    fn keeps_disk_records(&self, _docs: &DocumentState, _path: &Path) -> bool {
        false
    }

    /// Only a parked draft goes: one with a tab stays with it.
    fn discard(&self, app: &mut Signex, path: &Path) -> Task<Message> {
        app.document_state.discard_parked_output_job(path);
        Task::none()
    }

    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        Some(&OutputJobKind)
    }

    fn rekey_refusal(
        &self,
        _docs: &DocumentState,
        _old: &Path,
        _new: &Path,
    ) -> Option<&'static str> {
        None
    }

    fn rekey(&self, app: &mut Signex, old: &Path, new: &Path) {
        app.rekey_output_job(old, new);
    }

    fn keyed_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.output_jobs.keys().cloned().collect()
    }

    fn folder_rename_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.output_jobs.keys().cloned().collect()
    }

    fn drop_gone(&self, docs: &mut DocumentState, is_gone: PathTest<'_>) {
        docs.output_jobs.retain(|path, _| !is_gone(path));
    }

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

/// #4512. A restore takes the draft's place and nothing else: no run starts,
/// and the automation goes on with the job as its file holds it.
impl RecoveryCopies for OutputJobKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        app.document_state.output_jobs.keys().cloned().collect()
    }

    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.output_jobs.keys())
            .filter(|path| self.holds_edits(app, path))
            .cloned()
            .collect()
    }

    /// A new job is unsaved from the start; an untouched one holds nothing
    /// to recover.
    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        let docs = &app.document_state;
        docs.output_jobs.contains_key(path)
            && docs.is_document_dirty(path)
            && self.never_saved(docs, path) != Some(NeverSaved::TakesCopy)
    }

    /// A draft that cannot be saved yet, its folder half typed, has a copy
    /// too.
    fn begin_copy(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        let draft = app.document_state.output_jobs.get(path)?;
        let bytes = encode_output_job_draft(draft)
            .map(String::into_bytes)
            .map_err(|error| error.to_string());
        app.autosave_bytes_task(path, bytes)
    }

    fn reads_copy_of(&self, path: &Path) -> bool {
        super::claims(self, path)
    }

    fn read_copy(
        &self,
        bytes: &[u8],
        _document: CopiedDocument<'_>,
    ) -> Result<RestoredDocument, ReadRefusal> {
        parse_output_job(text_of(bytes)?)
            .map(|job| RestoredDocument::OutputJob(Box::new(job)))
            .map_err(ReadRefusal::malformed)
    }

    fn leased_path(&self, _app: &Signex, path: &Path) -> Option<PathBuf> {
        Some(path.to_path_buf())
    }

    fn shows_restored_copy(&self) -> bool {
        true
    }

    fn holds_as(&self, docs: &DocumentState, path: &Path, copy: &RestoredDocument) -> bool {
        matches!(copy, RestoredDocument::OutputJob(_)) && docs.output_jobs.contains_key(path)
    }

    /// Its dirty mark stays until the save lands.
    fn waits_for_its_save(&self, _docs: &DocumentState, _path: &Path) -> bool {
        false
    }

    /// A draft no read or save has given a baseline. A new job is empty until
    /// somebody edits it.
    fn never_saved(&self, docs: &DocumentState, path: &Path) -> Option<NeverSaved> {
        let draft = docs.output_jobs.get(path)?;
        if docs.document_saves.baseline(path).is_some() {
            return None;
        }
        Some(if *draft == OutputJob::default() {
            NeverSaved::TakesCopy
        } else {
            NeverSaved::HasEdits
        })
    }

    /// A job has no document id.
    fn keep_live_id(&self, _docs: &DocumentState, _path: &Path, _copy: &mut RestoredDocument) {}

    fn install_copy(
        &self,
        app: &mut Signex,
        path: &Path,
        copy: RestoredDocument,
    ) -> Result<InstalledCopy, RestoredDocument> {
        match copy {
            RestoredDocument::OutputJob(job) => {
                app.document_state.take_output_job_copy(path, *job);
                Ok(InstalledCopy::Done)
            }
            other => Err(other),
        }
    }
}
