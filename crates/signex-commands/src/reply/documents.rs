//! The answer of `list_documents`. What is not there is `null`, never a key
//! left out. Ids and kinds: `docs/DOCUMENT_IDS.md`.

use schemars::JsonSchema;
use serde::Serialize;

/// The documents a listing kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DocumentList {
    /// How many `documents` there are.
    pub count: usize,
    pub documents: Vec<DocumentRow>,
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
