//! The two `.snxnbk` documents a project holds, one of each at most: its
//! notebook and its generated design report. Both stay with the project when
//! their tab closes.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;
use signex_notebook::{
    NOTEBOOK_EXTENSION, NOTEBOOK_FORMAT, NotebookDocument, NotebookFile, NotebookLoad,
    notebook_path,
};
use signex_types::format_version::FormatVersion;

use super::file_reader::text_of;
use super::{
    AgentSteps, AskSaveAs, CopiedDocument, DocumentStatus, FileReader, GroupSteps, InstallLoaded,
    InstalledCopy, KeptRevisions, LibraryDrafts, NeverSaved, NewPath, OpenDocumentKind, OpenFile,
    PathTest, ReadOnly, ReadRefusal, RecoveryCopies, SaveAs, SaveLanded, SaveStatus, SavedMarks,
    SettleFor, SettleScope, SpellingTwins, StepHistory, TrackedStates, WaitingSave,
    not_saved_by_path,
};
use crate::app::core::save_refusal::SaveRefusal;
use crate::app::document::UnsavedDocuments;
use crate::app::document_read::LoadedDocument;
use crate::app::handlers::document_files::{begin_page_save_asked, save_on_tab};
use crate::app::notebook_generate::ReportTabMsg;
use crate::app::path_ops::PathOpId;
use crate::app::restore_job::RestoreKind;
use crate::app::state::recovery_install::{NotebookCopy, is_newer_notebook};
use crate::app::state::{DocumentState, ProjectId, QuitWaitUnsaved};
use crate::app::{Message, Signex, TabKind};
use crate::autosave::RestoredDocument;

pub(super) struct NotebookKind;

pub(super) struct DesignReportKind;

/// Both pages': which of the two is held at `path` is asked now.
fn begin_waiting_save(
    app: &mut Signex,
    path: &Path,
    asked_by: Subject,
    _queued_before: Option<PathOpId>,
) -> anyhow::Result<Task<Message>> {
    begin_page_save_asked(app, path, asked_by)
}

impl OpenDocumentKind for NotebookKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        app.notebook_at_path(path).is_some()
    }

    /// #3082: a notebook keeps its own save state, beside the records.
    fn status(&self, docs: &DocumentState, path: &Path) -> Option<DocumentStatus> {
        let notebook = docs.notebooks.get(&docs.notebook_at_path(path)?)?;
        let recorded = SaveStatus::recorded(docs, path);
        let own_failure = || notebook.save_error.clone();
        let newer = notebook.file.as_ref().filter(|file| file.is_read_only());
        let token = newer.map(|file| file.token().to_owned());
        let read_only = token.clone().map(ReadOnly::NewerFormat);
        Some(DocumentStatus {
            is_unsaved: docs.is_document_dirty(path),
            save: SaveStatus {
                is_running: recorded.is_running || notebook.saving,
                last_failure: recorded.last_failure.or_else(own_failure),
            },
            read_only,
            save_refused: token.map(SaveRefusal::NewerFormat),
        })
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::Notebook(_))
    }

    /// Claimed by the design report too.
    fn file_extensions(&self) -> &'static [&'static str] {
        &[NOTEBOOK_EXTENSION]
    }

    fn noun(&self) -> &'static str {
        "notebook"
    }

    fn format(&self) -> Option<&'static FormatVersion> {
        Some(&NOTEBOOK_FORMAT)
    }

    /// Not here: a notebook reads its file back itself
    /// (`reload_notebook_at`).
    fn reloads(&self, _tab: &TabKind) -> bool {
        false
    }

    fn probes_folder(&self, _tab: &TabKind) -> bool {
        false
    }

    /// Not here: a notebook watches its file itself (`notebook_tab/disk.rs`).
    fn follows_disk(&self) -> bool {
        false
    }

    /// None: only its open tab holds the file.
    fn held_over_switch(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn leased_over_switch(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    /// Read again when it is held and clean, its tab closed (#3019).
    fn reread_after_switch(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        app.reread_clean_notebook(path)
    }

    fn grants_loose_folder(&self, _tab: &TabKind) -> bool {
        false
    }

    /// None until the tab can reload a restored file: see
    /// [`Self::restored_as`].
    fn history_file<'a>(&self, _tab: &'a TabKind, _path: &'a Path) -> Option<&'a Path> {
        None
    }

    /// None today: a restore would replace text the tab holds.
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
        app.begin_notebook_save_at(path, asked_by).map(Some)
    }

    /// Refused: a notebook is saved from its tab or by Save All.
    fn begin_path_save(
        &self,
        _app: &mut Signex,
        _path: &Path,
        _asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        Err(not_saved_by_path())
    }

    /// The tab answers Ctrl+S itself (`app/notebook_tab/keys`), so what
    /// comes here saves the project.
    fn begin_tab_save(
        &self,
        app: &mut Signex,
        tab: &TabKind,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        save_on_tab(app, tab, path, asked_by)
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
        app.overwrite_notebook_at(path)
    }

    /// None: a notebook has no [`DocumentKey`](crate::app::document::DocumentKey),
    /// so no window's Undo steps it.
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

    /// Not guarded: its path follows its project's folder.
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

    /// The text stays with its project however the tab is closed.
    fn close_tab(
        &self,
        app: &mut Signex,
        idx: usize,
        _park_dirty: bool,
        keep_session: bool,
    ) -> Option<Task<Message>> {
        Some(app.close_notebook_tab(idx, keep_session))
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

    /// The unsaved text goes, and its tab with it.
    fn discard(&self, app: &mut Signex, path: &Path) -> Task<Message> {
        app.discard_notebook_at(path)
    }

    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        Some(&NotebookKind)
    }

    fn rekey_refusal(
        &self,
        _docs: &DocumentState,
        _old: &Path,
        _new: &Path,
    ) -> Option<&'static str> {
        None
    }

    /// Nothing: held by project, it follows the project's folder
    /// ([`DocumentState::follow_notebook_folder`]).
    fn rekey(&self, _app: &mut Signex, _old: &Path, _new: &Path) {}

    fn keyed_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    /// Its recovery copy goes along, also with its tab closed.
    fn folder_rename_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.notebooks
            .values()
            .map(|doc| doc.path.clone())
            .collect()
    }

    /// By the path it was opened at, or where its project puts it now.
    fn drop_gone(&self, docs: &mut DocumentState, is_gone: PathTest<'_>) {
        let gone: Vec<ProjectId> = (docs.notebooks.iter())
            .filter(|(id, doc)| {
                let project = docs.project_by_id(**id);
                is_gone(&doc.path) || project.is_some_and(|p| is_gone(&notebook_path(p.dir())))
            })
            .map(|(id, _)| *id)
            .collect();
        docs.notebooks.retain(|id, _| !gone.contains(id));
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

/// The notebook held at `path`, its tab open or closed.
fn held_at<'a>(docs: &'a DocumentState, path: &Path) -> Option<&'a NotebookDocument> {
    docs.notebooks.values().find(|doc| doc.path == path)
}

/// #2326. A restore replaces the text and nothing else: no cell runs, and no
/// answer about running one comes along (`docs/DESIGN_NOTEBOOK_TAB.md`,
/// "Recovery copies").
impl RecoveryCopies for NotebookKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        let notebooks = app.document_state.notebooks.values();
        notebooks.map(|doc| doc.path.clone()).collect()
    }

    /// A file a newer Signex wrote takes no edit and cannot be encoded.
    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.notebooks.values())
            .filter(|doc| doc.is_unsaved() && !doc.is_read_only())
            .map(|doc| doc.path.clone())
            .collect()
    }

    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        held_at(&app.document_state, path).is_some_and(NotebookDocument::is_unsaved)
    }

    /// The file a save would write now.
    fn begin_copy(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        let written = held_at(&app.document_state, path)?.written_text()?;
        let bytes = written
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
        let text = text_of(bytes)?;
        // A newer Signex's copy is refused when it would go in, which keeps
        // it; refused here, autosave would resume and write over it.
        if !is_newer_notebook(text) {
            NotebookFile::parse(text).map_err(ReadRefusal::malformed)?;
        }
        Ok(RestoredDocument::Notebook(text.to_owned()))
    }

    fn leased_path(&self, _app: &Signex, path: &Path) -> Option<PathBuf> {
        Some(path.to_path_buf())
    }

    fn shows_restored_copy(&self) -> bool {
        true
    }

    fn holds_as(&self, docs: &DocumentState, path: &Path, copy: &RestoredDocument) -> bool {
        matches!(copy, RestoredDocument::Notebook(_)) && held_at(docs, path).is_some()
    }

    /// Its dirty mark stays until the save lands.
    fn waits_for_its_save(&self, _docs: &DocumentState, _path: &Path) -> bool {
        false
    }

    /// The read found no file, and no save made one since. The tab is empty
    /// until a template or an import fills it.
    fn never_saved(&self, docs: &DocumentState, path: &Path) -> Option<NeverSaved> {
        let notebook = held_at(docs, path)?;
        let is_read = matches!(notebook.load, NotebookLoad::Open | NotebookLoad::Missing);
        if !is_read || notebook.disk_text.is_some() {
            return None;
        }
        Some(if notebook.is_unsaved() {
            NeverSaved::HasEdits
        } else {
            NeverSaved::TakesCopy
        })
    }

    /// A notebook has no document id.
    fn keep_live_id(&self, _docs: &DocumentState, _path: &Path, _copy: &mut RestoredDocument) {}

    /// Given back too when the open notebook takes no text now, so that the
    /// copy stays on offer.
    fn install_copy(
        &self,
        app: &mut Signex,
        path: &Path,
        copy: RestoredDocument,
    ) -> Result<InstalledCopy, RestoredDocument> {
        let RestoredDocument::Notebook(text) = &copy else {
            return Err(copy);
        };
        match app.document_state.take_notebook_copy(path, text) {
            Some(NotebookCopy::Replaced(id)) => Ok(InstalledCopy::NotebookText(id)),
            Some(NotebookCopy::SameText) => Ok(InstalledCopy::Done),
            None => Err(copy),
        }
    }
}

impl OpenDocumentKind for DesignReportKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        app.generated_report_at(path).is_some()
    }

    /// Never read-only: it is made here, not read from a file.
    fn status(&self, docs: &DocumentState, path: &Path) -> Option<DocumentStatus> {
        docs.generated_report_at(path)?;
        Some(DocumentStatus {
            is_unsaved: docs.is_document_dirty(path),
            save: SaveStatus::recorded(docs, path),
            read_only: None,
            save_refused: None,
        })
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::DesignReport(_))
    }

    /// Claimed by the notebook too.
    fn file_extensions(&self) -> &'static [&'static str] {
        &[NOTEBOOK_EXTENSION]
    }

    fn noun(&self) -> &'static str {
        "notebook"
    }

    /// The notebook's: a report is saved as one.
    fn format(&self) -> Option<&'static FormatVersion> {
        Some(&NOTEBOOK_FORMAT)
    }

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

    /// None: Regenerate makes the report, so there is nothing to restore
    /// (#2978).
    fn history_file<'a>(&self, _tab: &'a TabKind, _path: &'a Path) -> Option<&'a Path> {
        None
    }

    /// None: a report is generated again (#2978).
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
        app.begin_generated_report_save_at(path, asked_by).map(Some)
    }

    /// Refused: a report is saved from its tab or by Save All.
    fn begin_path_save(
        &self,
        _app: &mut Signex,
        _path: &Path,
        _asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        Err(not_saved_by_path())
    }

    /// Pressed as the tab's own Save, which writes the held report (#2978),
    /// raises its own refusals and stamps the window's subject itself.
    fn begin_tab_save(
        &self,
        app: &mut Signex,
        tab: &TabKind,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        let Some(project_id) = tab.as_design_report() else {
            return save_on_tab(app, tab, path, asked_by);
        };
        let save = ReportTabMsg::SavePressed { project_id };
        Ok(Task::done(save.into()))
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

    /// None: a report's own save raises no such card.
    fn begin_overwrite(&self, _app: &mut Signex, _path: &Path) -> Option<Task<Message>> {
        None
    }

    /// None: a report is generated, not edited.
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

    /// Not guarded: its path follows its project's folder.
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

    /// A held report stays with its project however the tab is closed (#2978).
    fn close_tab(
        &self,
        app: &mut Signex,
        idx: usize,
        _park_dirty: bool,
        keep_session: bool,
    ) -> Option<Task<Message>> {
        Some(app.close_design_report_tab(idx, keep_session))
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

    /// The held report goes; its tab stays open.
    fn discard(&self, app: &mut Signex, path: &Path) -> Task<Message> {
        app.document_state.discard_generated_report(path);
        Task::none()
    }

    /// None: a report is generated again.
    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        None
    }

    fn rekey_refusal(
        &self,
        _docs: &DocumentState,
        _old: &Path,
        _new: &Path,
    ) -> Option<&'static str> {
        None
    }

    /// Nothing: held by project, its path follows the project's folder.
    fn rekey(&self, _app: &mut Signex, _old: &Path, _new: &Path) {}

    fn keyed_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn folder_rename_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn drop_gone(&self, docs: &mut DocumentState, is_gone: PathTest<'_>) {
        let gone: Vec<ProjectId> = (docs.generated_reports.iter())
            .filter(|(id, report)| {
                (docs.project_by_id(**id)).is_some_and(|p| is_gone(&p.dir().join(&report.path)))
            })
            .map(|(id, _)| *id)
            .collect();
        docs.generated_reports.retain(|id, _| !gone.contains(id));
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
