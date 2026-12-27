//! What a command changed, as the reply to it says it: a stable projection,
//! never the core's own event type (ADR-0006, "Compatibility"). Fields and
//! names: `docs/AGENT_SOCKET.md`, "Events".

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use signex_io::StoreKey;

/// What a request changed: one entry per document and cause, in the order of
/// first occurrence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// `collections` of the document changed.
    DocumentChanged {
        document: StoreKey,
        /// The changed collections by name (`wires`, `labels`).
        collections: Vec<String>,
        cause: EventCause,
    },
}

impl Event {
    /// The path of the document on the app's host, whose own rule joins the
    /// names: a Windows verbatim path has no `/` in it. `None` for a name
    /// that is not UTF-8.
    pub fn document_path(&self) -> Option<PathBuf> {
        let Self::DocumentChanged { document, .. } = self;
        let root = std::str::from_utf8(document.root_bytes()).ok()?;
        document
            .names()
            .try_fold(PathBuf::from(root), |folder, name| {
                Some(folder.join(std::str::from_utf8(name).ok()?))
            })
    }
}

/// Why a document changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventCause {
    /// An edit was applied.
    Edit,
    /// An undo step was taken back or made again.
    Step,
}
