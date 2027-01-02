//! What a Save writes, as core operations of [`DocumentState`]: Ctrl+S on
//! the tab in front, and `save_document` on a document a command names. What
//! is in view comes in as an argument. How each write then goes is
//! `save_plan.rs`; the app side, which starts them, is
//! `handlers/document_files/save.rs` and `command/document_operands.rs`.

use std::path::{Path, PathBuf};

use super::{DocumentState, ProjectId};
use crate::app::TabKind;
use crate::app::core::document_key::DocumentKey;
use crate::app::document_ids::{DocumentEntry, DocumentKind};

/// The sheet and the project a person looks at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InView<'a> {
    pub(crate) sheet: Option<&'a Path>,
    pub(crate) project: Option<ProjectId>,
}

/// What a pressed Save begins with.
#[derive(Debug, Clone)]
pub(crate) struct SavePressed {
    /// The sheet whose typed values land before anything is written: the one
    /// in view, whatever the tab in front shows.
    pub(crate) typed_values: Option<PathBuf>,
    /// The tab whose document is saved, with its path. `None` with no tab
    /// open: what is in view is saved all the same.
    pub(crate) tab: Option<(TabKind, PathBuf)>,
}

/// One write of a Ctrl+S.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TabSaveStep {
    /// The symbol or footprint at this path.
    Draft(PathBuf),
    Sheet(PathBuf),
    Board(PathBuf),
    /// The project's file, when it is unsaved.
    Project(ProjectId),
}

impl TabSaveStep {
    /// Whether nothing is saved after this one was refused. Any other refusal
    /// is reported, and the steps after it still run.
    pub(crate) fn refusal_ends_the_save(&self) -> bool {
        matches!(self, Self::Sheet(_))
    }
}

/// Whether a symbol or footprint has a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DraftFile {
    Missing,
    OnDisk,
}

/// What Ctrl+S does on a symbol or footprint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DraftSave {
    /// Ask where the one at this path goes; nothing is written.
    AskName(PathBuf),
    Write(Vec<TabSaveStep>),
}

/// What `save_document` does with the document it names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NamedSave {
    /// A block diagram, which answers for itself, loaded or not.
    Diagram(PathBuf),
    /// Nothing holds it: there is nothing to save.
    NotLoaded,
    Held {
        path: PathBuf,
        by: HeldSave,
    },
}

/// How a held document is saved by a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HeldSave {
    Board,
    /// Refused: a component row is saved from its library table.
    Row,
    /// A symbol or footprint: the command is answered once it is written.
    Primitive,
    /// Any other document, by the kind at its path.
    AtPath,
}

impl DocumentState {
    /// What Save begins with when the tab at `tab` is in front.
    pub(crate) fn save_pressed(&self, sheet_in_view: Option<&Path>, tab: usize) -> SavePressed {
        SavePressed {
            typed_values: sheet_in_view.map(Path::to_path_buf),
            tab: (self.tabs.get(tab)).map(|tab| (tab.kind.clone(), tab.path.clone())),
        }
    }

    /// What Ctrl+S writes on `tab`, one with no save of its own, or with no
    /// tab open; in this order. The sheet in view when it is open; the board
    /// the tab shows, itself or as one of its pages; the project in view, and
    /// the one that names the board when that is another (a New PCB names it
    /// there).
    pub(crate) fn plan_tab_save(
        &self,
        tab: Option<(&TabKind, &Path)>,
        in_view: InView<'_>,
    ) -> Vec<TabSaveStep> {
        let sheet = (in_view.sheet).filter(|path| self.engines.contains_key(*path));
        let board = tab.filter(|(kind, _)| matches!(kind, TabKind::Pcb) || kind.is_board_page());
        let board = board.map(|(_, path)| path);
        let naming = board
            .and_then(|path| self.project_naming_board(path))
            .filter(|id| Some(*id) != in_view.project);
        let projects = in_view.project.into_iter().chain(naming);
        (sheet
            .map(|path| TabSaveStep::Sheet(path.to_path_buf()))
            .into_iter())
        .chain(board.map(|path| TabSaveStep::Board(path.to_path_buf())))
        .chain(projects.map(TabSaveStep::Project))
        .collect()
    }

    /// The project whose `pcb_file` is the board at `path`.
    fn project_naming_board(&self, path: &Path) -> Option<ProjectId> {
        self.projects
            .iter()
            .find(|p| {
                (p.data.pcb_file.as_deref().map(str::trim))
                    .is_some_and(|file| !file.is_empty() && p.dir().join(file) == path)
            })
            .map(|p| p.id)
    }
}

/// What Ctrl+S writes for the symbol or footprint at `draft`. Adding one to
/// a project's libraries leaves the project unsaved apart from it, so a
/// project is saved too: the one in view, which need not be the one that owns
/// the file.
pub(crate) fn plan_draft_save(
    draft: PathBuf,
    file: DraftFile,
    project_in_view: Option<ProjectId>,
) -> DraftSave {
    match file {
        DraftFile::Missing => DraftSave::AskName(draft),
        DraftFile::OnDisk => DraftSave::Write(
            std::iter::once(TabSaveStep::Draft(draft))
                .chain(project_in_view.map(TabSaveStep::Project))
                .collect(),
        ),
    }
}

/// What `save_document` does with `entry`.
pub(crate) fn named_save(entry: &DocumentEntry) -> NamedSave {
    let Some(path) = entry.path.clone() else {
        return NamedSave::NotLoaded;
    };
    if entry.kind == DocumentKind::BlockDiagram {
        return NamedSave::Diagram(path);
    }
    let by = match &entry.key {
        None => return NamedSave::NotLoaded,
        Some(DocumentKey::Pcb(_)) => HeldSave::Board,
        Some(DocumentKey::Row(_)) => HeldSave::Row,
        Some(DocumentKey::Symbol(_) | DocumentKey::Footprint(_)) => HeldSave::Primitive,
        Some(
            DocumentKey::Schematic(_) | DocumentKey::BlockDiagram(_) | DocumentKey::Project(_),
        ) => HeldSave::AtPath,
    };
    NamedSave::Held { path, by }
}

#[cfg(test)]
#[path = "save_asked_tests.rs"]
mod tests;
