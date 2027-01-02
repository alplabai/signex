//! A project file: held while its project is loaded, with or without a tab.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::Task;
use signex_commands::admission::Subject;
use signex_engine::{StepMark, StepProvenance};
use signex_types::format_version::FormatVersion;
use signex_types::project::SNXPRJ_VERSION;

use super::steps::refuse_no_step;
use super::{
    AgentSteps, AskSaveAs, CopiedDocument, DocumentStatus, FileReader, GroupSteps, InstallLoaded,
    InstalledCopy, KeptRevisions, LibraryDrafts, NeverSaved, NewPath, OpenDocumentKind, OpenFile,
    PathTest, ReadRefusal, RecoveryCopies, SaveAs, SaveLanded, SavedMarks, SettleFor, SettleScope,
    SpellingTwins, StepHistory, TrackedStates, WaitingSave,
};
use crate::app::command::{CommandOutcome, Ran, refused};
use crate::app::document::{DocumentKey, UnsavedDocuments};
use crate::app::document_read::LoadedDocument;
use crate::app::handlers::document_files::{
    open_project_file, overwrite_project_at, refuse_tab_save, save_sheet_and_project,
};
use crate::app::path_ops::PathOpId;
use crate::app::restore_job::RestoreKind;
use crate::app::state::{DocumentState, ProjectStep, QuitWaitUnsaved, TEXT_UNAPPLIED};
use crate::app::{Message, Signex, TabKind};
use crate::autosave::RestoredDocument;

pub(super) struct ProjectKind;

fn begin_waiting_save(
    app: &mut Signex,
    path: &Path,
    asked_by: Subject,
    _queued_before: Option<PathOpId>,
) -> anyhow::Result<Task<Message>> {
    app.begin_project_save_at(path, asked_by)
}

fn open_project(
    app: &mut Signex,
    path: PathBuf,
    _asked_by: &Subject,
) -> anyhow::Result<Task<Message>> {
    open_project_file(app, path)
}

impl OpenDocumentKind for ProjectKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        let key = app.document_state.document_key_for_path(path);
        matches!(key, Some(DocumentKey::Project(_)))
    }

    /// Never read-only: a project of a newer format takes most edits of its
    /// settings. Its save is refused (`refuse_project_save`), and so are
    /// adding a font and changing its file list.
    fn status(&self, docs: &DocumentState, path: &Path) -> Option<DocumentStatus> {
        let project = docs.projects.iter().find(|held| held.path == path)?;
        let key = DocumentKey::Project(project.id);
        let save_refused = docs.project_save_refusal(project.id);
        Some(DocumentStatus::of_held(
            docs,
            &key,
            path,
            None,
            save_refused,
        ))
    }

    /// The project tab and every page that edits the project file.
    fn shows(&self, tab: &TabKind) -> bool {
        matches!(
            tab,
            TabKind::Project(_)
                | TabKind::Rules(_)
                | TabKind::VariantManager(_)
                | TabKind::BomStudio(_)
                | TabKind::DesignChecklist(_)
        )
    }

    fn file_extensions(&self) -> &'static [&'static str] {
        &["snxprj"]
    }

    fn noun(&self) -> &'static str {
        "project"
    }

    fn format(&self) -> Option<&'static FormatVersion> {
        Some(&SNXPRJ_VERSION)
    }

    /// Never: the project is closed and opened again instead.
    fn reloads(&self, _tab: &TabKind) -> bool {
        false
    }

    /// Never: a loaded project's folder has a probe of its own.
    fn probes_folder(&self, _tab: &TabKind) -> bool {
        false
    }

    fn follows_disk(&self) -> bool {
        false
    }

    fn held_over_switch(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.projects
            .iter()
            .map(|project| project.path.clone())
            .collect()
    }

    fn leased_over_switch(&self, docs: &DocumentState) -> Vec<PathBuf> {
        self.held_over_switch(docs)
    }

    fn reread_after_switch(&self, _app: &mut Signex, _path: &Path) -> Option<Task<Message>> {
        None
    }

    /// Never: a project's folder is bound when it loads.
    fn grants_loose_folder(&self, _tab: &TabKind) -> bool {
        false
    }

    /// None until the Project tab can reload a restored file safely: see
    /// [`Self::restored_as`] (#1084).
    fn history_file<'a>(&self, _tab: &'a TabKind, _path: &'a Path) -> Option<&'a Path> {
        None
    }

    /// None: a restored project file would replace the whole loaded project
    /// under every open document (#1084).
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
        app.begin_project_save_at(path, asked_by).map(Some)
    }

    fn begin_path_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        app.begin_project_save_at(path, asked_by)
    }

    fn begin_tab_save(
        &self,
        app: &mut Signex,
        tab: &TabKind,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        let (TabKind::Project(id)
        | TabKind::Rules(id)
        | TabKind::VariantManager(id)
        | TabKind::BomStudio(id)
        | TabKind::DesignChecklist(id)) = tab
        else {
            return save_sheet_and_project(app, path, None, asked_by);
        };
        refuse_tab_save(app, path)?;
        app.begin_project_save_asked(*id, asked_by)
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
        super::claims(self, path).then(|| overwrite_project_at(app, path))
    }

    fn step_history(&self) -> Option<&'static dyn StepHistory> {
        Some(&ProjectKind)
    }

    fn opens(&self) -> Option<OpenFile> {
        Some(open_project)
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

    fn case_variant_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.projects.iter().map(|p| p.path.clone()).collect()
    }

    fn spelling_twins(&self) -> Option<&'static dyn SpellingTwins> {
        None
    }

    fn library_drafts(&self) -> Option<&'static dyn LibraryDrafts> {
        None
    }

    fn saved_marks(&self) -> Option<&'static dyn SavedMarks> {
        Some(&ProjectKind)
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
        _app: &mut Signex,
        _idx: usize,
        _park_dirty: bool,
        _keep_session: bool,
    ) -> Option<Task<Message>> {
        None
    }

    /// Nothing: the project stays loaded without its tab.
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

    /// Nothing: the project's own close unloads it.
    fn discard(&self, _app: &mut Signex, _path: &Path) -> Task<Message> {
        Task::none()
    }

    fn recovery_copies(&self) -> Option<&'static dyn RecoveryCopies> {
        Some(&ProjectKind)
    }

    fn rekey_refusal(
        &self,
        _docs: &DocumentState,
        _old: &Path,
        _new: &Path,
    ) -> Option<&'static str> {
        None
    }

    /// Nothing: the project's rename sets the loaded project's own path.
    fn rekey(&self, _app: &mut Signex, _old: &Path, _new: &Path) {}

    fn keyed_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn folder_rename_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    /// Nothing: the Projects tree removes no project file.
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

/// Its saved state is the bytes of its file (`dirty/project_history.rs`).
impl SavedMarks for ProjectKind {
    /// Three histories, and none alone says it.
    fn is_at_save_point(&self, _docs: &DocumentState, _path: &Path) -> Option<bool> {
        None
    }

    fn mark_saved(&self, docs: &mut DocumentState, path: &Path) {
        docs.record_project_saved_state(path);
    }

    fn clear_marks(&self, docs: &mut DocumentState, path: &Path) {
        docs.forget_project_saved_state(path);
    }
}

/// Two histories, one timeline to the person: the rules' (the Rules tab,
/// `rules_*`, the ERC dialog) and the Project tab's. A step goes to the one
/// holding the nearer edit, or to the only one that can step.
impl StepHistory for ProjectKind {
    fn availability(&self, app: &Signex, key: &DocumentKey) -> Option<(bool, bool)> {
        let DocumentKey::Project(id) = key else {
            return None;
        };
        Some(app.document_state.project_history_available(*id))
    }

    fn step(&self, app: &mut Signex, key: &DocumentKey, undo: bool) -> Option<bool> {
        let DocumentKey::Project(id) = key else {
            return None;
        };
        let text_waits = app.rules_text_unapplied(*id);
        Some(
            match app.document_state.project_step(*id, undo, text_waits) {
                ProjectStep::General => app.step_project_tab_history(*id, undo),
                // While text waits the Rules tab says so.
                ProjectStep::Rules | ProjectStep::TextWaits => app.step_rules_history(*id, undo),
            },
        )
    }

    fn step_by_command(
        &self,
        app: &mut Signex,
        key: &DocumentKey,
        _name: &str,
        undo: bool,
    ) -> Option<Ran> {
        let DocumentKey::Project(id) = key else {
            return None;
        };
        if let Some(refusal) = refuse_no_step(self.availability(app, key)?, undo) {
            return Some(refusal);
        }
        let text_waits = app.rules_text_unapplied(*id);
        Some(
            match app.document_state.project_step(*id, undo, text_waits) {
                ProjectStep::General => {
                    app.step_project_tab_history(*id, undo);
                    (CommandOutcome::Ran, Task::none())
                }
                ProjectStep::TextWaits => refused(TEXT_UNAPPLIED),
                ProjectStep::Rules => (CommandOutcome::Ran, app.step_rules_tab(*id, undo)),
            },
        )
    }

    fn stamp_steps_after(
        &self,
        docs: &mut DocumentState,
        mark: StepMark,
        provenance: &Arc<StepProvenance>,
    ) {
        for history in docs.general_history.values_mut() {
            history.stamp_steps_after(mark, provenance);
        }
        for history in docs.rules_history.values_mut() {
            history.stamp_steps_after(mark, provenance);
        }
        for history in docs.net_class_history.values_mut() {
            history.stamp_steps_after(mark, provenance);
        }
    }

    fn end_typing_runs(&self, docs: &mut DocumentState) {
        docs.end_project_typing_runs();
    }

    /// Not asked: a project file is never put back to a revision.
    fn has_undone_step(&self, _app: &Signex, _key: &DocumentKey) -> bool {
        false
    }
}

impl RecoveryCopies for ProjectKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.projects.iter())
            .map(|project| project.path.clone())
            .collect()
    }

    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        app.document_state.projects_due_a_copy()
    }

    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        app.document_state.is_project_unsaved(path)
    }

    fn begin_copy(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        let bytes = app.project_autosave_bytes(path)?;
        app.autosave_bytes_task(path, bytes)
    }

    fn reads_copy_of(&self, path: &Path) -> bool {
        super::claims(self, path)
    }

    /// As the project the copy is of: its folder is the project file's.
    fn read_copy(
        &self,
        bytes: &[u8],
        document: CopiedDocument<'_>,
    ) -> Result<RestoredDocument, ReadRefusal> {
        signex_types::project::parse_project_bytes(document.path, bytes, document.file_exists)
            .map(|data| RestoredDocument::Project(Box::new(data)))
            .map_err(ReadRefusal::malformed)
    }

    fn leased_path(&self, _app: &Signex, path: &Path) -> Option<PathBuf> {
        Some(path.to_path_buf())
    }

    /// A project has no tab of its own.
    fn shows_restored_copy(&self) -> bool {
        false
    }

    fn holds_as(&self, docs: &DocumentState, path: &Path, copy: &RestoredDocument) -> bool {
        matches!(copy, RestoredDocument::Project(_)) && docs.is_project_loaded(path)
    }

    fn waits_for_its_save(&self, _docs: &DocumentState, _path: &Path) -> bool {
        false
    }

    fn never_saved(&self, _docs: &DocumentState, _path: &Path) -> Option<NeverSaved> {
        None
    }

    fn keep_live_id(&self, docs: &DocumentState, path: &Path, copy: &mut RestoredDocument) {
        if let RestoredDocument::Project(data) = copy
            && let Some(live) = docs.projects.iter().find(|project| project.path == path)
        {
            data.document_id = live.data.document_id;
        }
    }

    fn install_copy(
        &self,
        app: &mut Signex,
        path: &Path,
        copy: RestoredDocument,
    ) -> Result<InstalledCopy, RestoredDocument> {
        match copy {
            RestoredDocument::Project(data) => {
                app.restore_project_copy(path, *data);
                Ok(InstalledCopy::Done)
            }
            other => Err(other),
        }
    }
}
