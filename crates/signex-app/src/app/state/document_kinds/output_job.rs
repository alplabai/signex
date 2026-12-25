//! An Export Job: a draft held by path (`app/output_job/document`), parked
//! once a dirty tab closed.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;

use super::OpenDocumentKind;
use crate::app::state::DocumentState;
use crate::app::{Message, Signex, TabKind};

pub(super) struct OutputJobKind;

impl OpenDocumentKind for OutputJobKind {
    fn holds(&self, app: &Signex, path: &Path) -> bool {
        app.document_state.output_jobs.contains_key(path)
    }

    fn shows(&self, tab: &TabKind) -> bool {
        matches!(tab, TabKind::OutputJob)
    }

    fn begin_save(
        &self,
        app: &mut Signex,
        path: &Path,
        asked_by: Subject,
    ) -> anyhow::Result<Option<Task<Message>>> {
        app.begin_output_job_save(path, asked_by, None).map(Some)
    }

    fn begin_path_save(&self, app: &mut Signex, path: &Path) -> anyhow::Result<Task<Message>> {
        app.save_output_job(path)
    }

    /// The job's save raises its own refusals.
    fn begin_tab_save(
        &self,
        app: &mut Signex,
        _tab: &TabKind,
        path: &Path,
    ) -> anyhow::Result<Task<Message>> {
        app.save_output_job(path)
    }

    fn save_error(&self, _app: &Signex, _path: &Path) -> Option<String> {
        None
    }

    /// Not guarded: two spellings of one job are two documents today.
    fn case_variant_paths(&self, _docs: &DocumentState) -> Vec<PathBuf> {
        Vec::new()
    }
}
