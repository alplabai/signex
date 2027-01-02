//! `query_document_holders` (#4147): whether a document is editable here and,
//! when it is not, what holds it. Each fact is the one an edit of the
//! document meets: the read-only state its kind reports, the same the
//! document list shows, and an installed extension's lease hook (another
//! editor's checkout or lock). Whether its save will be refused is another
//! fact, `save_refused`: a document that takes edits and only cannot be saved
//! is editable here. It changes nothing and logs nothing.
//! See `docs/EXTENSION_API.md`, "Document holders".

use std::path::Path;

use serde_json::{Value, json};
use signex_commands::reply::SaveRefused;
use signex_i18n::{RenderTranslatable, Translatable, ids};

use super::Answer;
use crate::app::Signex;
use crate::app::command::CommandArgs;
use crate::app::core::event::{library_device_refusal_message, read_only_refusal_message};
use crate::app::document_ids::DocumentEntry;
use crate::app::state::document_kinds::{ReadOnly, document_status};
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
    // No status for a document not loaded: its format is not read yet.
    let mut holders: Vec<Value> = document_status(&app.document_state, path)
        .and_then(|status| status.read_only)
        .map(|cause| read_only_holder(path, &cause))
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
        "save_refused": save_refused(app, &entry),
    }))
}

/// What a save of `entry` to its own place would be refused with, as the
/// document list says it; `None` when no reason is known.
fn save_refused(app: &Signex, entry: &DocumentEntry) -> Option<SaveRefused> {
    let library = (entry.key.as_ref()).and_then(|key| app.library_refusal_of(key));
    let refusal = entry.save_refusal(library)?;
    Some(SaveRefused {
        cause: refusal.cause(),
        reason: entry.save_refusal_reason(&refusal).render_en_us(),
    })
}

/// The holder that says why the document at `path` is read-only.
fn read_only_holder(path: &Path, cause: &ReadOnly) -> Value {
    match cause {
        ReadOnly::NewerFormat(token) => {
            let reason = read_only_refusal_message(Some(path), token);
            json!({"kind": "newer_format", "format": token, "reason": reason})
        }
        ReadOnly::LibraryDevice(library) => {
            let reason = library_device_refusal_message(Some(path), library);
            json!({"kind": "read_only", "library": library, "reason": reason})
        }
        // Its edits are refused with the newer-format line and no token.
        ReadOnly::BodiesPending => {
            let reason = read_only_refusal_message(Some(path), "");
            json!({"kind": "read_only", "reason": reason})
        }
        ReadOnly::Repaired => {
            let reason = Translatable::new(ids::EDITORS_SYMBOL_READ_ONLY_REPAIRED);
            json!({"kind": "read_only", "reason": reason.render_en_us()})
        }
    }
}
