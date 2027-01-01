//! The two `.snxnbk` documents a project holds, one of each at most: its
//! notebook and its generated design report. Both stay with the project when
//! their tab closes.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;
use signex_notebook::{NOTEBOOK_EXTENSION, notebook_path};

use super::{
    AgentSteps, FileReader, OpenDocumentKind, PathTest, RecoveryCopies, SettleFor, StepHistory,
    not_saved_by_path,
};
use crate::app::document::UnsavedDocuments;
use crate::app::handlers::document_files::save_sheet_and_project;
use crate::app::notebook_generate::ReportTabMsg;
use crate::app::restore_job::RestoreKind;
use crate::app::state::{DocumentState, ProjectId};
use crate::app::{Message, Signex, TabKind};

pub(super) struct NotebookKind;

pub(super) struct DesignReportKind;

impl OpenDocumentKind for NotebookKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        app.notebook_at_path(path).is_some()
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::Notebook(_))
    }

    /// Claimed by the design report too.
    fn file_extensions(&self) -> &'static [&'static str] {
        &[NOTEBOOK_EXTENSION]
    }

    fn changes_erc_results(&self) -> bool {
        false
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
        _tab: &TabKind,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Task<Message>> {
        save_sheet_and_project(app, path, None, asked_by)
    }

    fn begin_overwrite(&self, app: &mut Signex, path: &Path) -> Option<Task<Message>> {
        app.overwrite_notebook_at(path)
    }

    /// None: a notebook has no [`DocumentKey`](crate::app::document::DocumentKey),
    /// so no window's Undo steps it.
    fn step_history(&self) -> Option<&'static dyn StepHistory> {
        None
    }

    /// None: `revert` acts on a sheet or a board.
    fn agent_steps(&self, _app: &Signex, _path: &Path) -> Option<&'static dyn AgentSteps> {
        None
    }

    /// #3082: a notebook keeps its own save error.
    fn save_error(&self, app: &Signex, path: &Path) -> Option<String> {
        app.notebook_save_error_at(path)
    }

    /// Not guarded: its path follows its project's folder.
    fn case_variant_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn unsaved_drafts(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn unsaved_elsewhere(&self, _app: &Signex) -> UnsavedDocuments {
        UnsavedDocuments::default()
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

    /// The unsaved text goes, and its tab with it.
    fn discard(&self, app: &mut Signex, path: &Path) -> Task<Message> {
        app.discard_notebook_at(path)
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

    /// None today: a crash loses the unsaved text.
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

    /// Nothing: held by project, it follows the project's folder
    /// (`app/notebook_tab/open`).
    fn rekey(&self, _app: &mut Signex, _old: &Path, _new: &Path) {}
}

impl OpenDocumentKind for DesignReportKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        app.generated_report_at(path).is_some()
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::DesignReport(_))
    }

    /// Claimed by the notebook too.
    fn file_extensions(&self) -> &'static [&'static str] {
        &[NOTEBOOK_EXTENSION]
    }

    fn changes_erc_results(&self) -> bool {
        false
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
            return save_sheet_and_project(app, path, None, asked_by);
        };
        let save = ReportTabMsg::SavePressed { project_id };
        Ok(Task::done(save.into()))
    }

    /// None: a report's own save raises no such card.
    fn begin_overwrite(&self, _app: &mut Signex, _path: &Path) -> Option<Task<Message>> {
        None
    }

    /// None: a report is generated, not edited.
    fn step_history(&self) -> Option<&'static dyn StepHistory> {
        None
    }

    /// None: `revert` acts on a sheet or a board.
    fn agent_steps(&self, _app: &Signex, _path: &Path) -> Option<&'static dyn AgentSteps> {
        None
    }

    fn save_error(&self, _app: &Signex, _path: &Path) -> Option<String> {
        None
    }

    /// Not guarded: its path follows its project's folder.
    fn case_variant_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn unsaved_drafts(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn unsaved_elsewhere(&self, _app: &Signex) -> UnsavedDocuments {
        UnsavedDocuments::default()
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

    /// The held report goes; its tab stays open.
    fn discard(&self, app: &mut Signex, path: &Path) -> Task<Message> {
        app.discard_generated_report_at(path);
        Task::none()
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
}
