//! The block diagram as a document tab: one tab per open diagram, on the
//! main strip, titled by its file. The tab's path is the diagram's, which
//! Save writes and the dirty mark follows. It draws in the main window
//! only (`TabKind::is_block_diagram`). Closing the tab of a diagram with
//! unsaved edits keeps the diagram held, so Save All and the quit prompt
//! still see it and reopening the file shows those edits. The Projects
//! tree lists each held diagram under its project's Source Documents.

use std::path::{Path, PathBuf};

use iced::Task;

use crate::app::state::LoadedProject;
use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::panels::DiagramRow;

fn title_of(path: &Path) -> String {
    path.file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
}

impl Signex {
    /// The Projects tree rows of `project`'s block diagrams, by file name:
    /// every `.snxblk` the folder probe found in its folder, and the ones
    /// held in memory (a new one not saved yet). The listing comes from the
    /// off-thread probe (`state::project_fs`); nothing here reads the disk.
    pub(crate) fn block_diagram_rows(&self, project: &LoadedProject) -> Vec<DiagramRow> {
        block_diagram_rows(self, project)
    }
}

fn block_diagram_rows(app: &Signex, project: &LoadedProject) -> Vec<DiagramRow> {
    let docs = &app.document_state;
    let active = docs.tabs.get(docs.active_tab).map(|tab| &tab.kind);
    let listed = docs.project_fs.facts.diagrams_in(project.dir()).iter();
    let paths: std::collections::BTreeSet<&PathBuf> = docs
        .block_diagrams
        .editors
        .keys()
        .chain(listed)
        .filter(|path| super::project_holding(docs, path).is_some_and(|p| p.id == project.id))
        .collect();
    paths
        .into_iter()
        .map(|path| {
            let relative = path.strip_prefix(project.dir()).unwrap_or(path);
            let editor = docs.block_diagrams.editors.get(path);
            DiagramRow {
                filename: relative.to_string_lossy().replace('\\', "/"),
                is_open: app.block_diagram_tab(path).is_some(),
                is_dirty: editor.is_some_and(|e| e.is_dirty()),
                is_active: matches!(active, Some(TabKind::BlockDiagram(p)) if p == path),
            }
        })
        .collect()
}

impl Signex {
    /// The index of the tab showing the diagram at `path`.
    pub(crate) fn block_diagram_tab(&self, path: &Path) -> Option<usize> {
        block_diagram_tab(self, path)
    }

    /// Focus the diagram's tab, opening it at the end of the strip when
    /// there is none.
    pub(crate) fn show_block_diagram_tab(&mut self, path: &Path) {
        show_block_diagram_tab(self, path)
    }

    /// Close the diagram tab at `idx`. A diagram with unsaved edits, or
    /// one being written, stays held; any other is let go.
    pub(crate) fn close_block_diagram_tab(
        &mut self,
        idx: usize,
        keep_session: bool,
    ) -> Task<Message> {
        close_block_diagram_tab(self, idx, keep_session)
    }

    /// The diagram the main window shows, when its active tab is one.
    pub(crate) fn block_diagram_tab_in_window(&self, is_main: bool) -> Option<PathBuf> {
        block_diagram_tab_in_window(self, is_main)
    }
}

fn block_diagram_tab(app: &Signex, path: &Path) -> Option<usize> {
    app.document_state
        .tabs
        .iter()
        .position(|tab| matches!(&tab.kind, TabKind::BlockDiagram(p) if p == path))
}

fn show_block_diagram_tab(app: &mut Signex, path: &Path) {
    let existing = app.block_diagram_tab(path);
    let idx = match existing {
        Some(idx) => idx,
        None => {
            let project_id = app.document_state.project_for_path(path).map(|p| p.id);
            app.document_state.tabs.push(TabInfo {
                title: title_of(path),
                path: path.to_path_buf(),
                project_id,
                kind: TabKind::BlockDiagram(path.to_path_buf()),
            });
            app.document_state.tabs.len() - 1
        }
    };
    if existing.is_none() || idx != app.document_state.active_tab {
        app.park_active_schematic_session();
        app.document_state.active_tab = idx;
        app.sync_active_tab();
    }
}

fn close_block_diagram_tab(app: &mut Signex, idx: usize, keep_session: bool) -> Task<Message> {
    let Some(TabKind::BlockDiagram(path)) =
        app.document_state.tabs.get(idx).map(|tab| tab.kind.clone())
    else {
        return Task::none();
    };
    app.document_state.tabs.remove(idx);
    let diagrams = &mut app.document_state.block_diagrams;
    let keep = diagrams.saving.contains(&path)
        || diagrams.editors.get(&path).is_some_and(|e| e.is_dirty());
    if !keep {
        diagrams.editors.remove(&path);
        app.document_view.block_diagrams.remove(&path);
        // A later open starts its own disk baseline.
        app.document_state.document_saves.forget_disk_records(&path);
    }
    let len = app.document_state.tabs.len();
    let active = app.document_state.active_tab;
    if active > 0 && (idx < active || active >= len) {
        app.document_state.active_tab = active - 1;
    }
    if keep_session {
        app.settle_document_tiling();
    } else {
        app.sync_active_tab();
    }
    app.refresh_panel_ctx();
    Task::none()
}

fn block_diagram_tab_in_window(app: &Signex, is_main: bool) -> Option<PathBuf> {
    if !is_main {
        return None;
    }
    let docs = &app.document_state;
    match &docs.tabs.get(docs.active_tab)?.kind {
        TabKind::BlockDiagram(path) => Some(path.clone()),
        _ => None,
    }
}
