//! The Start screen's reads off the UI thread (#2696): the Projects page's
//! sheet and board counts, and the project hint's recent documents.

use std::path::PathBuf;

use signex_i18n::{ids, t};

use super::super::super::*;
use crate::start_screen::{
    HintRecent, ProjectCounts, RecentDocument, RecentDocuments, StartPage, StartScreenMsg, message,
    newest_documents, project_documents, read_modified,
};

impl Signex {
    /// Read the sheet and board counts of every project the Projects page
    /// lists, on a blocking worker; the answer comes back as
    /// [`StartScreenMsg::ProjectCountsRead`].
    pub(crate) fn read_project_counts(&mut self) -> iced::Task<Message> {
        let projects = crate::start_screen::listed_projects(
            self.ui_state.recent_projects.entries(),
            &self.ui_state.pinned_projects,
        );
        let state = &mut self.ui_state.start_screen;
        state.project_counts_generation += 1;
        let generation = state.project_counts_generation;
        iced::Task::perform(
            crate::app::path_op_jobs::run_blocking(move || {
                crate::start_screen::read_project_counts(projects)
            }),
            move |result| message(StartScreenMsg::ProjectCountsRead { generation, result }),
        )
    }

    /// Read the counts again when the Projects page shows: a project in
    /// its list changed.
    pub(crate) fn refresh_project_counts(&mut self) -> iced::Task<Message> {
        if self.start_screen_shown() && self.ui_state.start_screen.page == StartPage::Projects {
            self.read_project_counts()
        } else {
            iced::Task::none()
        }
    }

    /// The counts read finished; an older read's answer is dropped.
    pub(crate) fn finish_project_counts_read(
        &mut self,
        generation: u64,
        result: Result<Vec<(PathBuf, Option<ProjectCounts>)>, String>,
    ) {
        if generation != self.ui_state.start_screen.project_counts_generation {
            return;
        }
        match result {
            Ok(counts) => self.ui_state.start_screen.project_counts = counts.into_iter().collect(),
            Err(reason) => crate::diagnostics::log_warning(
                t!(self.ui_state.i18n, ids::START_PROJECT_COUNTS_FAILED, "reason" => reason)
                    .into_string(),
            ),
        }
    }

    /// The project the hint shows for: the active project while no tab is
    /// open.
    fn hint_project(&self) -> Option<&crate::app::LoadedProject> {
        if !self.document_state.tabs.is_empty() {
            return None;
        }
        self.document_state.active_loaded_project()
    }

    /// Read the hint's recent documents when it shows for a project it has
    /// not read yet, and drop them while it does not show, so each showing
    /// reads the files afresh. Run after every message.
    pub(crate) fn sync_hint_recent_documents(&mut self) -> iced::Task<Message> {
        let Some(project) = self.hint_project() else {
            self.ui_state.start_screen.recent_documents = None;
            return iced::Task::none();
        };
        let held = self.ui_state.start_screen.recent_documents.as_ref();
        if held.is_some_and(|held| held.project == project.path) {
            return iced::Task::none();
        }
        let path = project.path.clone();
        let files = project_documents(&project.path, &project.data);
        self.ui_state.start_screen.recent_documents = Some(RecentDocuments {
            project: path.clone(),
            documents: None,
            read_at: chrono::Utc::now(),
        });
        iced::Task::perform(
            crate::app::path_op_jobs::run_blocking(move || newest_documents(read_modified(files))),
            move |result| {
                message(StartScreenMsg::RecentDocumentsRead {
                    project: path,
                    result,
                })
            },
        )
    }

    /// The recent documents read finished for `project`; a read for a
    /// project the hint no longer shows is dropped.
    pub(crate) fn finish_recent_documents_read(
        &mut self,
        project: PathBuf,
        result: Result<Vec<RecentDocument>, String>,
    ) {
        let failed = result.as_ref().err().cloned();
        let Some(held) = self
            .ui_state
            .start_screen
            .recent_documents
            .as_mut()
            .filter(|held| held.project == project)
        else {
            return;
        };
        held.documents = Some(result.unwrap_or_default());
        held.read_at = chrono::Utc::now();
        if let Some(reason) = failed {
            crate::diagnostics::log_warning(
                t!(self.ui_state.i18n, ids::START_HINT_RECENT_FAILED, "reason" => reason)
                    .into_string(),
            );
        }
    }

    /// What the hint's recent list shows: nothing until the read for the
    /// project in view has landed.
    pub(crate) fn hint_recent(&self) -> Option<HintRecent<'_>> {
        let project = self.hint_project()?;
        let held = self
            .ui_state
            .start_screen
            .recent_documents
            .as_ref()
            .filter(|held| held.project == project.path)?;
        Some(HintRecent {
            project_name: &project.data.name,
            documents: held.documents.as_deref()?,
            now: held.read_at,
        })
    }
}
