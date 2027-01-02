//! What the Modules panel shows (#3666, mockup row m234), built from the
//! project's modules and the panel's state. Pure; the panel draws it.

use std::collections::BTreeSet;

use signex_types::project::ProjectLayout;

use super::state::ModulesPanelState;
use crate::app::Signex;
use crate::app::sheet_in_view::project_of_sheet_in_view;

/// One module of the panel.
#[derive(Debug, Clone, PartialEq)]
pub struct ModuleRow {
    pub id: String,
    pub title: String,
    pub core: Option<String>,
    pub members: Vec<String>,
    pub expanded: bool,
    pub picked: bool,
}

/// What the panel draws.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModulesPanelView {
    /// The sheet in view belongs to a project.
    pub has_project: bool,
    /// The project's modules could not be read; they are kept as written.
    pub unreadable: bool,
    pub find: String,
    pub rows: Vec<ModuleRow>,
    /// Parts of the open sheets in no module.
    pub unassigned: usize,
    /// The title field of a rename: the module's id and the text typed.
    pub rename: Option<(String, String)>,
}

/// Whether `find` holds nothing or is in the module's title or a member.
fn found(find: &str, title: &str, members: &[String]) -> bool {
    passes_find(find, title) || members.iter().any(|m| passes_find(find, m))
}

/// Whether `find` holds nothing or is in `text`, ignoring case.
pub(crate) fn passes_find(find: &str, text: &str) -> bool {
    let needle = find.trim().to_lowercase();
    needle.is_empty() || text.to_lowercase().contains(&needle)
}

/// The panel for `layout` with `state`; `parts` are the parts the app holds
/// for the project.
pub fn modules_view(
    state: &ModulesPanelState,
    layout: &ProjectLayout,
    parts: &BTreeSet<String>,
) -> ModulesPanelView {
    let rows = layout
        .modules
        .iter()
        .filter(|m| found(&state.find, &m.title, &m.members))
        .map(|m| ModuleRow {
            id: m.id.clone(),
            title: m.title.clone(),
            core: m.core.clone(),
            members: m.members.clone(),
            expanded: state.expanded.contains(&m.id),
            picked: state.picked.as_deref() == Some(m.id.as_str()),
        })
        .collect();
    let assigned: BTreeSet<&String> = layout.modules.iter().flat_map(|m| &m.members).collect();
    ModulesPanelView {
        has_project: true,
        unreadable: false,
        find: state.find.clone(),
        rows,
        unassigned: parts.iter().filter(|p| !assigned.contains(p)).count(),
        rename: state.rename.clone(),
    }
}

impl Signex {
    /// The Modules panel of the project of the sheet in view.
    /// Nothing is read while the panel is closed.
    pub(crate) fn modules_panel_view(&self) -> ModulesPanelView {
        if !self.is_panel_open(crate::panels::PanelKind::Modules) {
            return ModulesPanelView::default();
        }
        let Some(project) = project_of_sheet_in_view(self) else {
            return ModulesPanelView::default();
        };
        let state = &self.ui_state.schematic_layout.modules;
        let layout = project.data.layout.clone().unwrap_or_default();
        let parts = self.layout_known_names(project.id).parts;
        ModulesPanelView {
            unreadable: project.data.has_unreadable_layout(),
            ..modules_view(state, &layout, &parts)
        }
    }
}
