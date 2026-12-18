//! The Variant Manager's top bar actions (#2949; DECISIONS 2026-11-25,
//! Caner): Settings... shows the not-fitted style picker (#3238, mockup row
//! 59) and Compare variants... two variants side by side (mockup row 59,
//! view d), each in place of the cards and the matrix, and Open in BOM
//! Studio opens the project's BOM Studio tab with the variant picked. The picker and
//! the comparison are view state only; no action changes the project.

use std::path::PathBuf;

use iced::Task;
use signex_types::project::is_base_variant;

use super::manager::CompareSides;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

impl Signex {
    /// Show the comparison: Base on the left, the selected variant on the
    /// right (the first definition while Base is selected). Nothing while
    /// the project defines no variant besides Base.
    pub(in crate::app::project_tab) fn open_variant_compare(&mut self, project_id: ProjectId) {
        open_variant_compare(self, project_id)
    }

    /// Settings...: the not-fitted style picker (mockup row 59) shows in
    /// place of the cards and the matrix, and of the comparison (#3238).
    pub(in crate::app::project_tab) fn open_variant_settings(&mut self, project_id: ProjectId) {
        open_variant_settings(self, project_id)
    }

    /// Close the settings: the cards and the matrix again.
    pub(in crate::app::project_tab) fn close_variant_settings(&mut self, project_id: ProjectId) {
        close_variant_settings(self, project_id)
    }

    /// Pick one side of the comparison; `None` is Base.
    pub(in crate::app::project_tab) fn pick_compare_side(
        &mut self,
        project_id: ProjectId,
        from: bool,
        name: Option<String>,
    ) {
        pick_compare_side(self, project_id, from, name)
    }

    /// Swap the two sides of the comparison.
    pub(in crate::app::project_tab) fn swap_compare_sides(&mut self, project_id: ProjectId) {
        swap_compare_sides(self, project_id)
    }

    /// Close the comparison: the cards and the matrix again.
    pub(in crate::app::project_tab) fn close_variant_compare(&mut self, project_id: ProjectId) {
        close_variant_compare(self, project_id)
    }

    fn compare_sides_mut(&mut self, project_id: ProjectId) -> Option<&mut CompareSides> {
        compare_sides_mut(self, project_id)
    }

    /// Open in BOM Studio: the project's BOM Studio tab opens, or is
    /// focused, with `variant` picked (`None` is Base; #2793).
    pub(in crate::app::project_tab) fn open_variant_bom(
        &mut self,
        project_id: ProjectId,
        variant: Option<String>,
    ) -> Task<Message> {
        open_variant_bom(self, project_id, variant)
    }

    /// The open sheet the BOM of `project_id` is built from: its root sheet
    /// when it is open, else its first open sheet by path. `None` while no
    /// sheet of the project is open.
    pub(crate) fn project_bom_source(&self, project_id: ProjectId) -> Option<PathBuf> {
        project_bom_source(self, project_id)
    }
}

fn open_variant_compare(app: &mut Signex, project_id: ProjectId) {
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return;
    };
    let Some(tab) = app.document_view.project_tabs.get(&project_id) else {
        return;
    };
    let definitions = &project.data.variant_definitions;
    let Some(first) = definitions.first() else {
        return;
    };
    // The list's selection, which follows the active variant while none
    // is clicked.
    let selected = tab
        .variant_selected
        .as_deref()
        .or(project.data.active_variant.as_deref())
        .filter(|name| !is_base_variant(name))
        .and_then(|name| {
            definitions
                .iter()
                .find(|defined| defined.eq_ignore_ascii_case(name.trim()))
        });
    let to = selected.unwrap_or(first).clone();
    if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
        tab.variant_manager.settings = false;
        tab.variant_manager.compare = Some(CompareSides {
            from: None,
            to: Some(to),
        });
    }
}

fn open_variant_settings(app: &mut Signex, project_id: ProjectId) {
    if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
        tab.variant_manager.compare = None;
        tab.variant_manager.settings = true;
    }
}

fn close_variant_settings(app: &mut Signex, project_id: ProjectId) {
    if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
        tab.variant_manager.settings = false;
    }
}

fn pick_compare_side(app: &mut Signex, project_id: ProjectId, from: bool, name: Option<String>) {
    let name = name.filter(|name| !is_base_variant(name));
    if let Some(sides) = app.compare_sides_mut(project_id) {
        if from {
            sides.from = name;
        } else {
            sides.to = name;
        }
    }
}

fn swap_compare_sides(app: &mut Signex, project_id: ProjectId) {
    if let Some(sides) = app.compare_sides_mut(project_id) {
        std::mem::swap(&mut sides.from, &mut sides.to);
    }
}

fn close_variant_compare(app: &mut Signex, project_id: ProjectId) {
    if let Some(tab) = app.document_view.project_tabs.get_mut(&project_id) {
        tab.variant_manager.compare = None;
    }
}

fn compare_sides_mut(app: &mut Signex, project_id: ProjectId) -> Option<&mut CompareSides> {
    let tab = app.document_view.project_tabs.get_mut(&project_id)?;
    tab.variant_manager.compare.as_mut()
}

fn open_variant_bom(
    app: &mut Signex,
    project_id: ProjectId,
    variant: Option<String>,
) -> Task<Message> {
    app.open_bom_studio_with_variant(project_id, variant)
}

fn project_bom_source(app: &Signex, project_id: ProjectId) -> Option<PathBuf> {
    let project = app.document_state.project_by_id(project_id)?;
    let root = crate::app::project_sheets::project_root_sheet_path(project)
        .filter(|root| app.document_state.engines.contains_key(root));
    if root.is_some() {
        return root;
    }
    let mut open: Vec<&PathBuf> = app
        .document_state
        .engines
        .keys()
        .filter(|path| {
            app.document_state
                .document_project(path)
                .is_some_and(|owner| owner.id == project_id)
        })
        .collect();
    open.sort();
    open.first().map(|path| (*path).clone())
}
