//! `query_document_holders` (#4147): whether a document is editable here and,
//! when it is not, what holds it. Each fact is the one an edit of the
//! document meets: the read-only state of a loaded sheet or board (a newer
//! format, a library device sheet) and an installed extension's lease hook
//! (another editor's checkout or lock). It changes nothing and logs nothing.
//! See `docs/EXTENSION_API.md`, "Document holders".

use std::path::Path;

use serde_json::{Value, json};

use super::Answer;
use crate::app::command::CommandArgs;
use crate::app::core::event::{library_device_refusal_message, read_only_refusal_message};
use crate::app::{DocumentKey, SheetReadOnly, Signex};
use crate::extension::EditKind;

impl Signex {
    pub(super) fn query_document_holders(&self, args: &CommandArgs) -> Answer {
        query_document_holders(self, args)
    }
}

fn query_document_holders(app: &Signex, args: &CommandArgs) -> Answer {
    let entry = app.document_operand(args)?;
    let Some(path) = entry.path.as_deref() else {
        return Err(format!("{} has no file, so nothing holds it", entry.name));
    };
    let mut holders: Vec<Value> = entry
        .key
        .as_ref()
        .and_then(|key| read_only_holder(app, key))
        .into_iter()
        .collect();
    // The hook is asked as an edit asks it, under the spelling the app
    // holds the document by; its line is the one the edit would refuse with.
    if let Some((owner, reason)) = app.lease_refusal_line(path, EditKind::Edit) {
        holders.push(json!({"kind": "lease", "by": owner, "reason": reason}));
    }
    Ok(json!({
        "id": entry.id.map(|id| id.to_string()),
        "name": entry.name,
        "kind": entry.kind.as_str(),
        "loaded": entry.loaded,
        "editable": holders.is_empty(),
        "holders": holders,
    }))
}

/// The read-only state the document's edits are refused for: a sheet's is
/// the edit refusal's own decision (`sheet_read_only_at`), a board's the
/// newer format its edits refuse (`editable_board`). `None` for a document
/// not loaded, whose format is not read yet.
fn read_only_holder(app: &Signex, key: &DocumentKey) -> Option<Value> {
    match key {
        DocumentKey::Schematic(path) => match app.document_state.sheet_read_only_at(path)? {
            SheetReadOnly::LibraryDevice(library) => {
                let reason = library_device_refusal_message(Some(path.as_path()), library);
                Some(json!({"kind": "read_only", "library": library, "reason": reason}))
            }
            SheetReadOnly::Format(token) => Some(newer_format(path, token)),
        },
        DocumentKey::Pcb(path) => {
            let board = app.document_state.board_engine(path)?.board();
            let token = board.unknown.newer_minor_source.as_deref()?;
            Some(newer_format(path, token))
        }
        _ => None,
    }
}

/// A document this build reads only: its format token and the edit's
/// refusal line. A sheet whose bodies wait for its project has no token and
/// is refused with the same line.
fn newer_format(path: &Path, token: &str) -> Value {
    let reason = read_only_refusal_message(Some(path), token);
    match token {
        "" => json!({"kind": "read_only", "reason": reason}),
        _ => json!({"kind": "newer_format", "format": token, "reason": reason}),
    }
}
