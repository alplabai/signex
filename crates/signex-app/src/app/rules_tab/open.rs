//! Open or focus a project's Rules tab. One tab per project; its path is
//! the `.snxprj` the rules are stored in, so Save writes them.

use crate::app::sheet_in_view::project_of_sheet_in_view;
use crate::app::state::ProjectId;
use crate::app::{Signex, TabInfo, TabKind};

impl Signex {
    /// The project the Rules command opens: `project`, else the active
    /// document's, else the active one.
    pub(crate) fn rules_project_for(&self, project: Option<ProjectId>) -> Option<ProjectId> {
        rules_project_for(self, project)
    }

    /// Focus `id`'s Rules tab, or open it.
    pub(crate) fn open_rules_tab(&mut self, id: ProjectId) {
        open_rules_tab(self, id)
    }
}

fn rules_project_for(app: &Signex, project: Option<ProjectId>) -> Option<ProjectId> {
    let docs = &app.document_state;
    project
        .filter(|id| docs.project_by_id(*id).is_some())
        .or_else(|| {
            docs.tabs
                .get(docs.active_tab)
                .and_then(|tab| tab.project_id)
        })
        .or_else(|| project_of_sheet_in_view(app).map(|p| p.id))
}

fn open_rules_tab(app: &mut Signex, id: ProjectId) {
    let Some(project) = app.document_state.project_by_id(id) else {
        return;
    };
    let path = project.path.clone();
    let existing = app
        .document_state
        .tabs
        .iter()
        .position(|tab| matches!(tab.kind, TabKind::Rules(held) if held == id));
    let idx = match existing {
        Some(idx) => idx,
        None => {
            let kind = TabKind::Rules(id);
            // A page tab: "<project> — Rules" (docs/PROJECT_TAB.md,
            // "Page tabs").
            let title = app.page_tab_title(&kind).unwrap_or_default();
            app.document_view.project_tabs.entry(id).or_default();
            app.document_state.tabs.push(TabInfo {
                title,
                path,
                project_id: Some(id),
                kind,
            });
            app.document_state.tabs.len() - 1
        }
    };
    if idx != app.document_state.active_tab || existing.is_none() {
        app.park_active_schematic_session();
        app.document_state.active_tab = idx;
        app.sync_active_tab();
    }
}
