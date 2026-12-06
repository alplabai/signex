//! Opening the BOM Studio tab: one per project, a second open focuses it.

use iced::Task;
use signex_i18n::{I18n, ids, t};

use crate::app::page_tab::{page_title, project_display_name};
use crate::app::state::ProjectId;
use crate::app::{LoadedProject, Message, Signex, TabInfo, TabKind};

/// The title of a BOM Studio tab: `<project> — BOM`, or "BOM Studio" with no
/// project to name.
pub(crate) fn bom_studio_title(i18n: &I18n, project: Option<&LoadedProject>) -> String {
    match project {
        Some(project) => page_title(
            i18n,
            &project_display_name(project),
            ids::PANELS_TAB_BOM_STUDIO_PAGE,
        ),
        None => t!(i18n, ids::PANELS_KIND_BOM_STUDIO).into_string(),
    }
}

impl Signex {
    /// Focus `id`'s BOM Studio tab, or open it.
    pub(crate) fn open_bom_studio_tab(&mut self, id: ProjectId) -> Task<Message> {
        let Some(project) = self.document_state.project_by_id(id) else {
            return Task::none();
        };
        let path = project.path.clone();
        let existing = self
            .document_state
            .tabs
            .iter()
            .position(|tab| tab.kind.as_bom_studio() == Some(id));
        let idx = match existing {
            Some(idx) => idx,
            None => {
                let kind = TabKind::BomStudio(id);
                let title = self.page_tab_title(&kind).unwrap_or_default();
                self.document_view.bom_studio_tabs.entry(id).or_default();
                self.document_state.tabs.push(TabInfo {
                    title,
                    path,
                    project_id: Some(id),
                    kind,
                });
                self.document_state.tabs.len() - 1
            }
        };
        if idx != self.document_state.active_tab || existing.is_none() {
            self.park_active_schematic_session();
            self.document_state.active_tab = idx;
            self.sync_active_tab();
        }
        Task::none()
    }

    /// Open `id`'s BOM Studio tab with `variant` picked (`None` is Base): the
    /// Variant Manager's Open in BOM Studio.
    pub(crate) fn open_bom_studio_with_variant(
        &mut self,
        id: ProjectId,
        variant: Option<String>,
    ) -> Task<Message> {
        if self.document_state.project_by_id(id).is_none() {
            return Task::none();
        }
        self.document_view
            .bom_studio_tabs
            .entry(id)
            .or_default()
            .variant = variant;
        self.open_bom_studio_tab(id)
    }

    /// Open the BOM Studio tab of the active document's project; Messages
    /// says so when no project is open.
    pub(crate) fn open_bom_studio_for_active_project(&mut self) -> Task<Message> {
        match self.document_state.active_document_project().map(|p| p.id) {
            Some(id) => self.open_bom_studio_tab(id),
            None => {
                let words = t!(self.ui_state.i18n, ids::PANELS_BOM_STUDIO_NO_PROJECT);
                crate::diagnostics::log_warning(words.into_string());
                Task::none()
            }
        }
    }

    /// The project whose BOM Studio tab the main window shows. Like the other
    /// page tabs, it is not undocked.
    pub(crate) fn bom_studio_tab_in_window(&self, is_main: bool) -> Option<ProjectId> {
        if !is_main {
            return None;
        }
        let docs = &self.document_state;
        docs.tabs
            .get(docs.active_tab)
            .and_then(|tab| tab.kind.as_bom_studio())
    }
}
