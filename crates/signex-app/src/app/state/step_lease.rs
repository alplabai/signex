//! An undo or redo step with the answer of the lease hook (#3076). The hook
//! and the line it shows stay with the caller, which asks and passes the
//! answer in; the step is refused here, so none runs on a held document.
//! A project's steps are in `project_steps.rs`, a mixed group's in
//! `undo_group_step.rs`.

use std::path::{Path, PathBuf};

use signex_engine::UndoGroupId;

use super::DocumentState;
use super::document_kinds::recorded_members;
use super::pcb_edit::BoardEditError;

/// What the lease hook said to a step or another write of a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepLease {
    Granted,
    /// It is refused; the caller has the line to show.
    Held,
}

impl StepLease {
    pub(crate) fn of(is_granted: bool) -> Self {
        if is_granted {
            Self::Granted
        } else {
            Self::Held
        }
    }

    pub(crate) fn is_held(self) -> bool {
        self == Self::Held
    }
}

/// Asks the lease hook about the edit of one document, for an operation that
/// knows only on its way which document it changes.
pub(crate) type AskLease<'a> = &'a dyn Fn(&DocumentState, &Path) -> StepLease;

impl DocumentState {
    /// The documents a step of `group` is asked for: `in_view`, the sheet
    /// the person looks at, then every member the group names.
    pub(crate) fn documents_of_group_step(
        &self,
        in_view: Option<&Path>,
        group: UndoGroupId,
    ) -> Vec<PathBuf> {
        let members = (self.undo_groups.get(&group)).map(recorded_members);
        (in_view.map(Path::to_path_buf).into_iter())
            .chain(members.unwrap_or_default())
            .collect()
    }

    /// Whether the block diagram at `path` has an undo (else redo) step to
    /// take. One from a newer format takes none.
    pub(crate) fn has_block_diagram_step(&self, path: &Path, undo: bool) -> bool {
        (self.block_diagrams.editors.get(path))
            .is_some_and(|editor| !editor.is_read_only() && editor.can_step(undo))
    }

    /// Undo (else redo) one step of the block diagram at `path`. Whether it
    /// moved.
    pub(crate) fn take_block_diagram_step(
        &mut self,
        path: &Path,
        undo: bool,
        lease: StepLease,
    ) -> bool {
        if lease.is_held() || !self.has_block_diagram_step(path, undo) {
            return false;
        }
        let Some(editor) = self.block_diagrams.editors.get_mut(path) else {
            return false;
        };
        let moved = editor.step(undo);
        if moved {
            self.sync_block_diagram_dirty(path);
        }
        moved
    }

    /// Undo (else redo) one step of the symbol file at `path`. Whether it
    /// moved.
    pub(crate) fn take_symbol_step(&mut self, path: &Path, undo: bool, lease: StepLease) -> bool {
        if lease.is_held() {
            return false;
        }
        (self.symbol_editors.get_mut(path))
            .is_some_and(|editor| if undo { editor.undo() } else { editor.redo() })
    }

    /// Undo (else redo) one step of the board at `path`. `Ok(false)` when it
    /// is held or has none.
    pub(crate) fn take_board_step(
        &mut self,
        path: &Path,
        undo: bool,
        lease: StepLease,
    ) -> Result<bool, BoardEditError> {
        if lease.is_held() {
            return Ok(false);
        }
        if undo {
            self.undo_board(path)
        } else {
            self.redo_board(path)
        }
    }
}

#[cfg(test)]
mod tests {
    use signex_library::{Symbol, SymbolFile};
    use signex_types::block_diagram::BlockDiagram;

    use super::*;
    use crate::app::core::block_diagram_editor::BlockDiagramEditor;
    use crate::app::undo_groups::UndoGroupSheets;
    use crate::app::{Signex, SymbolDocument};

    fn docs() -> DocumentState {
        Signex::new().0.document_state
    }

    #[test]
    fn a_held_block_diagram_keeps_its_step() {
        let path = Path::new("/w/d.snxblk");
        let mut docs = docs();
        assert!(!docs.has_block_diagram_step(path, true), "not open");
        let mut editor = BlockDiagramEditor::created(BlockDiagram::new());
        editor.record(editor.diagram.clone(), 10);
        let editors = &mut docs.block_diagrams.editors;
        editors.insert(path.to_path_buf(), editor);

        assert!(docs.has_block_diagram_step(path, true));
        assert!(!docs.take_block_diagram_step(path, true, StepLease::Held));
        assert!(docs.has_block_diagram_step(path, true), "still there");
        assert!(docs.take_block_diagram_step(path, true, StepLease::Granted));
        assert!(!docs.has_block_diagram_step(path, true), "taken");
        assert!(docs.has_block_diagram_step(path, false), "to redo");
    }

    #[test]
    fn a_held_symbol_file_keeps_its_step() {
        let path = Path::new("/w/s.snxsym");
        let mut docs = docs();
        let file = SymbolFile::from_symbol(Symbol::empty("T"));
        let mut editor = SymbolDocument::new(path.to_path_buf(), file);
        editor.record_edit(None, |e| {
            e.draft.file.symbols.push(Symbol::empty("U1"));
            true
        });
        docs.symbol_editors.insert(path.to_path_buf(), editor);
        let symbols = |docs: &DocumentState| docs.symbol_editors[path].draft.file.symbols.len();

        assert!(!docs.take_symbol_step(path, true, StepLease::Held));
        assert_eq!(symbols(&docs), 2, "nothing moved");
        assert!(docs.take_symbol_step(path, true, StepLease::Granted));
        assert_eq!(symbols(&docs), 1);
    }

    /// A granted step of a board that is not open says so; a held one does
    /// not get that far.
    #[test]
    fn a_held_board_step_is_refused_before_the_board_is_looked_at() {
        let path = Path::new("/w/b.snxpcb");
        let mut docs = docs();
        for undo in [true, false] {
            let held = docs.take_board_step(path, undo, StepLease::Held);
            assert_eq!(held, Ok(false));
            let granted = docs.take_board_step(path, undo, StepLease::Granted);
            let not_loaded = BoardEditError::NotLoaded(path.to_path_buf());
            assert_eq!(granted, Err(not_loaded));
        }
    }

    #[test]
    fn a_group_step_asks_for_the_sheet_in_view_and_every_member() {
        let (shown, member) = (Path::new("/w/top.snxsch"), PathBuf::from("/w/a.snxsch"));
        let mut docs = docs();
        let group = docs.mint_undo_group();
        assert_eq!(docs.documents_of_group_step(Some(shown), group), [shown]);
        let recorded = UndoGroupSheets {
            live: vec![member.clone()],
            ..UndoGroupSheets::default()
        };
        docs.record_undo_group(group, recorded);
        let asked = docs.documents_of_group_step(Some(shown), group);
        assert_eq!(asked, [shown.to_path_buf(), member.clone()]);
        let asked = docs.documents_of_group_step(None, group);
        assert_eq!(asked, [member]);
    }
}
