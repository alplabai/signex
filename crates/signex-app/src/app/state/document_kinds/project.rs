//! A project file: held while its project is loaded, with or without a tab.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use super::{OpenDocumentKind, RecoveryCopies};
use crate::app::document::{DocumentKey, UnsavedDocuments};
use crate::app::handlers::document_files::{refuse_tab_save, save_sheet_and_project};
use crate::app::state::DocumentState;
use crate::app::{Message, Signex, TabKind};

pub(super) struct ProjectKind;

impl OpenDocumentKind for ProjectKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        let key = app.document_state.document_key_for_path(path);
        matches!(key, Some(DocumentKey::Project(_)))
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

    fn begin_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>> {
        app.begin_project_save_at(path, asked_by).map(Some)
    }

    fn begin_path_save(&self, app: &mut Signex, path: &Path) -> anyhow::Result<Task<Message>> {
        app.save_project_at_path(path)
    }

    fn begin_tab_save(
        &self,
        app: &mut Signex,
        tab: &TabKind,
        path: &Path,
    ) -> anyhow::Result<Task<Message>> {
        let (TabKind::Project(id)
        | TabKind::Rules(id)
        | TabKind::VariantManager(id)
        | TabKind::BomStudio(id)
        | TabKind::DesignChecklist(id)) = tab
        else {
            return save_sheet_and_project(app, path, None);
        };
        refuse_tab_save(app, path)?;
        app.begin_project_save(*id)
    }

    fn save_error(&self, _app: &Signex, _path: &Path) -> Option<String> {
        None
    }

    fn case_variant_paths(&self, docs: &DocumentState) -> Vec<PathBuf> {
        docs.projects.iter().map(|p| p.path.clone()).collect()
    }

    fn unsaved_drafts(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }

    fn unsaved_elsewhere(&self, _app: &Signex) -> UnsavedDocuments {
        UnsavedDocuments::default()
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
}

impl RecoveryCopies for ProjectKind {
    fn held_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.projects.iter())
            .map(|project| project.path.clone())
            .collect()
    }

    /// Not a read-only project (newer minor): it cannot be encoded, and its
    /// banner already says so; autosave stays quiet (#2904).
    fn due_paths(&self, app: &Signex) -> Vec<PathBuf> {
        (app.document_state.projects.iter())
            .filter(|project| app.is_dirty_project(&project.path))
            .filter(|project| !project.data.is_from_newer_minor())
            .map(|project| project.path.clone())
            .collect()
    }

    fn holds_edits(&self, app: &Signex, path: &Path) -> bool {
        app.is_dirty_project(path)
    }

    fn begin_copy(&self, app: &mut Signex, dir: &Path, path: &Path) -> Option<Task<Message>> {
        let bytes = app.project_autosave_bytes(path)?;
        app.autosave_bytes_task(dir, path, bytes)
    }
}
