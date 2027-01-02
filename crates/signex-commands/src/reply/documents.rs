//! The answer of `list_documents`. What is not there is `null`, never a key
//! left out. Ids and kinds: `docs/DOCUMENT_IDS.md`.

use schemars::JsonSchema;
use serde::Serialize;

/// The documents a listing kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DocumentList {
    /// How many `documents` there are.
    pub count: usize,
    pub documents: Vec<ListedDocument>,
}

/// One document of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct ListedDocument {
    #[serde(flatten)]
    pub document: DocumentRow,
    /// Why a save of the document to the place it is at will be refused.
    /// `null` when no reason is known, which is not a promise that a save
    /// will succeed. It says nothing of Save As, nor of edits: `read_only`
    /// is about those.
    pub save_refused: Option<SaveRefused>,
}

/// Why a save will be refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct SaveRefused {
    /// `newer_format`, `repaired`, `stale_content`, `library_read_only`,
    /// `library_history_missing` or `library_on_server`. More can follow.
    pub cause: &'static str,
    /// The cause in words, for a person.
    pub reason: String,
}

/// One document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DocumentRow {
    /// The document's id; `null` for a referenced file whose id is not read.
    pub id: Option<String>,
    /// `schematic`, `pcb`, `symbol`, `footprint`, `project`, `component` or
    /// `block_diagram`.
    pub kind: &'static str,
    /// The document's file; `null` for one with no file (a component row).
    pub path: Option<String>,
    pub name: String,
    /// The open project the document belongs to.
    pub project: Option<DocumentProject>,
    /// Whether the document is held in memory; a file an open project only
    /// references is not.
    pub loaded: bool,
    /// Whether it has unsaved changes.
    pub dirty: bool,
    pub read_only: bool,
    /// Whether a save of it is under way.
    pub saving: bool,
    /// Whether it is shown in a window of its own.
    pub open_in_window: bool,
}

/// The project a document belongs to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DocumentProject {
    pub id: Option<String>,
    pub path: String,
    pub name: String,
}
