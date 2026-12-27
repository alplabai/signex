//! Which project and board Update PCB acts on, from the document in view or
//! a project the Projects tree names, and the Design menu row's label.

use std::path::{Path, PathBuf};

use crate::app::state::{LoadedProject, ProjectId};
use crate::app::{Signex, TabKind};

use super::state::file_name;

/// The Design menu row's target: a schematic updates its project's board, a
/// board imports from its project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PcbSyncLabel {
    /// A schematic of a project; the board's file name when it has one.
    UpdateBoard(Option<String>),
    /// A board of a project; the project's file name.
    ImportFrom(String),
}

impl Signex {
    /// The document Update PCB starts from: inside a window's event the
    /// window's own (its documents are swapped into the main slots), else
    /// the main window's active tab.
    pub(crate) fn update_pcb_source(&self) -> Option<PathBuf> {
        update_pcb_source(self)
    }

    /// The project that owns the document at `path`:
    /// `DocumentState::open_document_project` (its tab's when that project
    /// lists it, else the first that owns it), else its tab's, else the one
    /// whose folder holds it.
    pub(crate) fn owning_project(&self, path: &Path) -> Option<&LoadedProject> {
        owning_project(self, path)
    }

    /// The board file a project names, joined to its folder.
    pub(crate) fn project_board(project: &LoadedProject) -> Option<PathBuf> {
        project_board(project)
    }

    /// The project of the document in view, for New PCB with no project
    /// named: the document's owner, else the active project.
    pub(crate) fn project_in_view(&self) -> Option<ProjectId> {
        project_in_view(self)
    }

    /// The Design menu row's label target for `window` (`None`: the main
    /// window): the schematic or board that window shows, when a project
    /// owns it.
    pub(crate) fn pcb_sync_label(&self, window: Option<iced::window::Id>) -> Option<PcbSyncLabel> {
        pcb_sync_label(self, window)
    }

    /// Projects tree, project row: New PCB (`new_pcb`) or Update PCB Document
    /// for the project at `tree_path[0]`.
    pub(crate) fn pcb_sync_from_tree(
        &mut self,
        tree_path: &[usize],
        new_pcb: bool,
    ) -> iced::Task<crate::app::Message> {
        pcb_sync_from_tree(self, tree_path, new_pcb)
    }

    /// Projects tree, project row: Add New ▸ PCB with different setup...,
    /// the New PCB dialog for the project at `tree_path[0]` (#3475).
    pub(crate) fn new_pcb_dialog_from_tree(
        &mut self,
        tree_path: &[usize],
    ) -> iced::Task<crate::app::Message> {
        new_pcb_dialog_from_tree(self, tree_path)
    }

    /// The project of the Projects tree row at `tree_path[0]`.
    fn project_at_tree_path(&self, tree_path: &[usize]) -> Option<crate::app::state::ProjectId> {
        project_at_tree_path(self, tree_path)
    }

    /// The document an undocked tab window shows.
    fn undocked_document_path(&self, window: iced::window::Id) -> Option<PathBuf> {
        undocked_document_path(self, window)
    }
}

fn update_pcb_source(app: &Signex) -> Option<PathBuf> {
    if app.interaction_state.acting_window.is_some() {
        app.document_state.active_path.clone()
    } else {
        app.active_tab_path()
    }
}

fn owning_project<'app>(app: &'app Signex, path: &Path) -> Option<&'app LoadedProject> {
    let docs = &app.document_state;
    // The one rule (#4338); a tab of a project that lists no copy of the
    // document, then the folder holding it, only where no project owns it.
    let tab_project = || {
        (docs.tabs.iter())
            .find(|tab| tab.path == path)
            .and_then(|tab| tab.project_id)
            .and_then(|id| docs.project_by_id(id))
    };
    docs.open_document_project(path)
        .or_else(tab_project)
        .or_else(|| docs.project_for_path(path))
}

fn project_board(project: &LoadedProject) -> Option<PathBuf> {
    let file = project.data.pcb_file.as_deref()?.trim();
    (!file.is_empty()).then(|| project.dir().join(file))
}

fn project_in_view(app: &Signex) -> Option<ProjectId> {
    app.update_pcb_source()
        .and_then(|path| app.owning_project(&path).map(|p| p.id))
        .or(app.document_state.active_project)
}

fn pcb_sync_label(app: &Signex, window: Option<iced::window::Id>) -> Option<PcbSyncLabel> {
    let path = match window {
        Some(id) if app.ui_state.main_window_id != Some(id) => app.undocked_document_path(id)?,
        _ => app.active_tab_path()?,
    };
    let project = app.owning_project(&path)?;
    let is_board = app
        .document_state
        .tabs
        .iter()
        .any(|tab| tab.path == path && matches!(tab.kind, TabKind::Pcb));
    if is_board {
        return Some(PcbSyncLabel::ImportFrom(file_name(&project.path)));
    }
    let is_sheet = app.document_state.engines.contains_key(&path);
    is_sheet.then(|| {
        PcbSyncLabel::UpdateBoard(Signex::project_board(project).as_deref().map(file_name))
    })
}

fn pcb_sync_from_tree(
    app: &mut Signex,
    tree_path: &[usize],
    new_pcb: bool,
) -> iced::Task<crate::app::Message> {
    let Some(project) = app.project_at_tree_path(tree_path) else {
        return iced::Task::none();
    };
    app.dispatch_update_pcb_message(if new_pcb {
        super::UpdatePcbMsg::NewPcbRequested(Some(project))
    } else {
        super::UpdatePcbMsg::RequestedForProject(project)
    })
}

fn new_pcb_dialog_from_tree(
    app: &mut Signex,
    tree_path: &[usize],
) -> iced::Task<crate::app::Message> {
    let Some(project) = app.project_at_tree_path(tree_path) else {
        return iced::Task::none();
    };
    app.dispatch_update_pcb_message(super::UpdatePcbMsg::NewPcbDialogRequested(Some(project)))
}

fn project_at_tree_path(app: &Signex, tree_path: &[usize]) -> Option<crate::app::state::ProjectId> {
    tree_path
        .first()
        .and_then(|idx| app.document_state.projects.get(*idx))
        .map(|p| p.id)
}

fn undocked_document_path(app: &Signex, window: iced::window::Id) -> Option<PathBuf> {
    match app.ui_state.windows.get(&window)? {
        crate::app::state::WindowKind::UndockedTab { path, .. } => Some(path.clone()),
        _ => None,
    }
}
