//! The `Document` trait: one question every open document answers.
//!
//! Kind state lives in different maps (engines, symbol and footprint
//! editors, `row_drafts`, the dirty path set), so there is no boxing:
//! a [`DocumentKey`] names the owner and [`Signex::document`] borrows
//! it as a [`DocumentRef`]. Only the dirty query lives here so far.

mod key;
#[cfg(test)]
mod tests;
mod undo_target;
mod unsaved;
#[cfg(test)]
mod unsaved_input_tests;

pub(crate) use crate::app::core::document_key::DocumentKey;
pub(crate) use crate::app::state::UnsavedDocuments;
pub(crate) use undo_target::UndoTarget;
pub(crate) use unsaved::{library_answers, open_library_files, unsaved_elsewhere};

use std::path::Path;

use crate::app::state::DocumentState;
use crate::app::{FootprintDocument, Signex, SymbolDocument};
use crate::library::state::{EditorAddress, LibraryState, RowDraft};

/// What every open document can say about its unsaved edits.
pub(crate) trait Document {
    /// Does it hold edits that are not on disk (the flag the quit and close
    /// gates read)?
    fn is_dirty(&self) -> bool;

    /// Unsaved work including input not yet applied to the document. Differs
    /// from [`Self::is_dirty`] only for a Component row, whose half-typed
    /// parameter buffer counts here. Every gate that prompts, parks or
    /// enables Save All asks this one (#2132).
    fn has_unsaved_input(&self) -> bool {
        self.is_dirty()
    }
}

impl Document for SymbolDocument {
    fn is_dirty(&self) -> bool {
        SymbolDocument::is_dirty(self)
    }
}

impl Document for FootprintDocument {
    fn is_dirty(&self) -> bool {
        FootprintDocument::is_dirty(self)
    }
}

/// A borrow of the owner behind a [`DocumentKey`]. A sheet, PCB or project
/// file is owned by the dirty path set in `docs`; a draft by its editor,
/// plus the set while a save's write has not landed.
pub(crate) enum DocumentRef<'a> {
    Schematic {
        docs: &'a DocumentState,
        path: &'a Path,
    },
    Pcb {
        docs: &'a DocumentState,
        path: &'a Path,
    },
    Project {
        docs: &'a DocumentState,
        path: &'a Path,
    },
    Symbol {
        docs: &'a DocumentState,
        path: &'a Path,
        draft: &'a SymbolDocument,
    },
    Footprint {
        docs: &'a DocumentState,
        path: &'a Path,
        draft: &'a FootprintDocument,
    },
    /// An open block diagram: it answers by comparing with its saved copy.
    BlockDiagram {
        editor: &'a crate::app::core::block_diagram_editor::BlockDiagramEditor,
    },
    /// An open Component row: its draft, and the core map and library state
    /// the unsaved-work gate reads it through (`row_editor.rs`).
    Row {
        docs: &'a DocumentState,
        library: &'a LibraryState,
        address: &'a EditorAddress,
        draft: &'a RowDraft,
    },
}

impl Document for DocumentRef<'_> {
    fn is_dirty(&self) -> bool {
        match self {
            Self::Schematic { docs, path }
            | Self::Pcb { docs, path }
            | Self::Project { docs, path } => docs.is_document_dirty(path),
            Self::Symbol { docs, path, draft } => {
                docs.is_document_stored_dirty(path) || Document::is_dirty(*draft)
            }
            Self::Footprint { docs, path, draft } => {
                docs.is_document_stored_dirty(path) || Document::is_dirty(*draft)
            }
            Self::BlockDiagram { editor } => editor.is_dirty(),
            Self::Row { draft, .. } => draft.dirty,
        }
    }

    fn has_unsaved_input(&self) -> bool {
        match self {
            Self::Row {
                docs,
                library,
                address,
                ..
            } => crate::library::state::row_has_unsaved_edits(
                &docs.row_drafts,
                &library.editors,
                address,
            ),
            other => other.is_dirty(),
        }
    }
}

impl Signex {
    /// [`resolve_document`] over the app's own state.
    pub(crate) fn document<'a>(&'a self, key: &'a DocumentKey) -> Option<DocumentRef<'a>> {
        resolve_document(&self.document_state, &self.library, key)
    }
}

/// The owner of `key`'s state, or `None` when it is not open (a Component
/// row with no editor, a project that closed). Takes the two fields it reads
/// so a caller holding split borrows can use it. A shared, short-lived
/// borrow for queries only: never stored, and writes stay `Signex` methods.
pub(crate) fn resolve_document<'a>(
    docs: &'a DocumentState,
    library: &'a LibraryState,
    key: &'a DocumentKey,
) -> Option<DocumentRef<'a>> {
    match key {
        DocumentKey::Row(address) => docs.row_drafts.get(address).map(|draft| DocumentRef::Row {
            docs,
            library,
            address,
            draft,
        }),
        file => resolve_file(docs, file),
    }
}

impl DocumentState {
    /// Whether the document held under `key` holds edits that are not on
    /// disk ([`Document::is_dirty`]); `false` when nothing is held there.
    pub(crate) fn is_held_dirty(&self, key: &DocumentKey) -> bool {
        match key {
            DocumentKey::Row(address) => self.row_drafts.get(address).is_some_and(|row| row.dirty),
            file => resolve_file(self, file).is_some_and(|document| document.is_dirty()),
        }
    }
}

/// [`resolve_document`] for every key but a row's, whose input the library
/// holds.
fn resolve_file<'a>(docs: &'a DocumentState, key: &'a DocumentKey) -> Option<DocumentRef<'a>> {
    match key {
        DocumentKey::Row(_) => None,
        DocumentKey::Schematic(path) => Some(DocumentRef::Schematic { docs, path }),
        DocumentKey::Pcb(path) => Some(DocumentRef::Pcb { docs, path }),
        DocumentKey::Project(id) => {
            let path = docs.project_by_id(*id)?.path.as_path();
            Some(DocumentRef::Project { docs, path })
        }
        DocumentKey::Symbol(path) => {
            let draft = docs.symbol_editors.get(path)?;
            Some(DocumentRef::Symbol { docs, path, draft })
        }
        DocumentKey::Footprint(path) => {
            let draft = docs.footprint_editors.get(path)?;
            Some(DocumentRef::Footprint { docs, path, draft })
        }
        DocumentKey::BlockDiagram(path) => {
            let editor = docs.block_diagrams.editors.get(path)?;
            Some(DocumentRef::BlockDiagram { editor })
        }
    }
}
