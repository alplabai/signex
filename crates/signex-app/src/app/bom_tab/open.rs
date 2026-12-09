//! Opening the BOM Studio tab: one per project, a second open focuses it.

use iced::Task;
use signex_i18n::{I18n, ids, t};

use super::prefs_move::BomPrefsMove;
use super::settings::StoredSettings;
use super::state::BomStudioTab;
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
        // The tab's state follows its page tab, so a page tab kept without
        // its state (a reopen) gets a fresh one.
        self.ensure_bom_studio_tab(id);
        let idx = match existing {
            Some(idx) => idx,
            None => {
                let kind = TabKind::BomStudio(id);
                let title =
                    bom_studio_title(&self.ui_state.i18n, self.document_state.project_by_id(id));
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
        self.ensure_bom_studio_tab(id);
        let changed = self
            .document_view
            .bom_studio_tabs
            .get_mut(&id)
            .is_some_and(|tab| std::mem::replace(&mut tab.variant, variant.clone()) != variant);
        let opened = self.open_bom_studio_tab(id);
        if changed {
            // The lines read for the other variant are no longer the ones.
            Task::batch([opened, self.request_bom_studio_build(id)])
        } else {
            opened
        }
    }

    /// The project's tab state, started with its active variant and the
    /// Build qty and overages the project keeps, after moving what
    /// `prefs.json` still keeps for it (#3715).
    fn ensure_bom_studio_tab(&mut self, id: ProjectId) {
        self.move_bom_prefs_into_project(id, BomPrefsMove::All);
        // A tab kept open follows the project in `sync_bom_studio`.
        if self.document_view.bom_studio_tabs.contains_key(&id) {
            return;
        }
        let seeded = match self.document_state.project_by_id(id) {
            Some(project) => {
                let stored = StoredSettings::of(&project.data);
                let mut tab = BomStudioTab::seeded(
                    project
                        .data
                        .active_variant
                        .clone()
                        .filter(|name| !signex_types::project::is_base_variant(name)),
                    stored.boards,
                    stored.overage,
                );
                tab.line_overage = stored.lines;
                tab
            }
            None => BomStudioTab::default(),
        };
        self.document_view.bom_studio_tabs.insert(id, seeded);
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
