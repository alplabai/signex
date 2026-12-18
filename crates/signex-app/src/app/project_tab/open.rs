//! Open or focus a project's Project tab, or its Variant Manager tab.

use crate::app::project_tab::ProjectTabMsg;
use crate::app::{Message, ProjectMsg, Signex, TabInfo, TabKind};

impl Signex {
    /// Project Options (project tree): focus the project's tab, or open it.
    /// One tab per project.
    pub(crate) fn open_project_tab(&mut self, project_idx: usize) {
        open_project_tab(self, project_idx)
    }

    /// Variant Manager (project tree, mockup row 20): the project's Variant
    /// Manager tab (mockup row 32), opened or focused, its parts read.
    pub(crate) fn open_variant_manager(&mut self, project_idx: usize) -> iced::Task<Message> {
        open_variant_manager(self, project_idx)
    }

    /// In variant ▸ (mockup row 62): the Variant Manager of `project_id`;
    /// with `new_variant` a variant from Base is added there too, as its `+`
    /// adds one. A project closed since the menu opened drops the pick.
    pub(crate) fn open_variant_manager_of(
        &mut self,
        project_id: crate::app::state::ProjectId,
        new_variant: bool,
    ) -> iced::Task<Message> {
        open_variant_manager_of(self, project_id, new_variant)
    }
}

fn open_project_tab(app: &mut Signex, project_idx: usize) {
    let Some(project) = app.document_state.projects.get(project_idx) else {
        crate::diagnostics::log_warning(format!(
            "Project Options: no project at tree index {project_idx}"
        ));
        return;
    };
    let id = project.id;
    let path = project.path.clone();
    let existing = app
        .document_state
        .tabs
        .iter()
        .position(|tab| tab.kind.as_project() == Some(id));
    let idx = match existing {
        Some(idx) => idx,
        None => {
            let kind = TabKind::Project(id);
            // A page tab: "<project> — Project" (docs/PROJECT_TAB.md,
            // "Page tabs").
            let title = app.page_tab_title(&kind).unwrap_or_default();
            app.document_view.project_tabs.entry(id).or_default();
            app.document_state.tabs.push(TabInfo {
                title,
                path,
                project_id: Some(id),
                kind,
            });
            // A tab pinned before it was closed reopens first.
            app.keep_pinned_tabs_first();
            app.document_state
                .tabs
                .iter()
                .position(|tab| tab.kind.as_project() == Some(id))
                .unwrap_or(app.document_state.tabs.len() - 1)
        }
    };
    if idx != app.document_state.active_tab || existing.is_none() {
        app.park_active_schematic_session();
        app.document_state.active_tab = idx;
        app.sync_active_tab();
    }
}

fn open_variant_manager(app: &mut Signex, project_idx: usize) -> iced::Task<Message> {
    let Some(project_id) = app.document_state.projects.get(project_idx).map(|p| p.id) else {
        crate::diagnostics::log_warning(format!(
            "Variant Manager: no project at tree index {project_idx}"
        ));
        return iced::Task::none();
    };
    app.open_variant_manager_tab(project_id)
}

fn open_variant_manager_of(
    app: &mut Signex,
    project_id: crate::app::state::ProjectId,
    new_variant: bool,
) -> iced::Task<Message> {
    let Some(project_idx) = app
        .document_state
        .projects
        .iter()
        .position(|p| p.id == project_id)
    else {
        crate::diagnostics::log_warning("In variant: the project was closed; the pick was dropped");
        return iced::Task::none();
    };
    let opened = app.open_variant_manager(project_idx);
    if !new_variant {
        return opened;
    }
    let added = app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::NewVariantRequested { project_id },
    )));
    iced::Task::batch([opened, added])
}
