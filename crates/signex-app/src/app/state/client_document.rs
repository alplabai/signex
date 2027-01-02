//! Which document a command client may act on, close and open (ADR-0006), as
//! core operations. What the interface holds of the person comes in as an
//! argument. Which commands a client may send is admission, not here; the
//! app side is `agent/document_gate.rs`.

use std::path::PathBuf;

use super::DocumentState;
use crate::app::core::call_context::CallContext;
use crate::app::document::DocumentKey;
use crate::app::document_ids::{DocumentEntry, DocumentKind, DocumentTarget};

/// What the person has of a document a client asks to close.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct PersonHolds<'a> {
    /// The document in front of the person, whichever it is.
    pub(crate) front: Option<&'a DocumentKey>,
    /// Typed title-block, page-settings or sheet-variable text of it.
    pub(crate) has_page_drafts: bool,
    /// A typed timing source of it, pending or refused (#3578).
    pub(crate) has_timing_draft: bool,
}

/// Whether a client's call of `id` goes on when it names no document: only
/// one that `may_leave_out` it does, never onto the person's active one.
pub(crate) fn check_unnamed_document(id: &str, may_leave_out: bool) -> Result<(), String> {
    if may_leave_out {
        return Ok(());
    }
    Err(format!(
        "`{id}` needs an explicit `document`: an agent never acts on the person's active one"
    ))
}

fn refuse_outside_projects(entry: &DocumentEntry) -> Result<(), String> {
    if entry.project.is_some() {
        return Ok(());
    }
    Err(format!(
        "{} is not part of a project open in this app",
        entry.name
    ))
}

/// Whether a client may close `entry`: the close must not move the person's
/// tab, close a window or take typed text, which is not the client's to
/// finish or lose.
pub(crate) fn check_client_close(
    entry: &DocumentEntry,
    person: &PersonHolds<'_>,
) -> Result<(), String> {
    if entry.key.is_some() && entry.key.as_ref() == person.front {
        return Err(format!(
            "{} is the person's active document; closing it would move their tab",
            entry.name
        ));
    }
    if entry.open_in_window {
        return Err(format!(
            "{} is open in a window of its own; closing it would close that window",
            entry.name
        ));
    }
    if person.has_page_drafts {
        return Err("the person is editing this sheet's title block or page settings".to_string());
    }
    if person.has_timing_draft {
        return Err(format!(
            "{} holds the person's pending timing source draft; it stays open until they commit or drop it",
            entry.name
        ));
    }
    Ok(())
}

/// Whether the `path` of a client's open is plain: no `.` or `..` segment.
/// The key a path is matched under folds one away, while the disk follows a
/// link before it (as for a diagram named by path, `unopened_block_diagram`).
pub(crate) fn check_plain_path(text: &str) -> Result<(), String> {
    let is_plain = text
        .split(['/', '\\'])
        .all(|segment| segment != "." && segment != "..");
    if is_plain {
        return Ok(());
    }
    Err(format!(
        "`path` {text} holds a `.` or `..` segment: name the file by its plain path"
    ))
}

impl DocumentState {
    /// The document a client's `target` names, which belongs to an open
    /// project. An open project's own file belongs to none and counts only
    /// where the command `may_name_project_file` (#3067).
    pub(crate) fn document_for_client(
        &self,
        call: &CallContext<()>,
        target: &DocumentTarget,
        may_name_project_file: bool,
    ) -> Result<DocumentEntry, String> {
        let entry = self.resolve_document_target(call, target)?;
        let is_project_file = matches!(entry.key, Some(DocumentKey::Project(_)));
        if !(is_project_file && may_name_project_file) {
            refuse_outside_projects(&entry)?;
        }
        Ok(entry)
    }

    /// The file a client's open of `text` opens (#4147): resolved as a
    /// `document` is (#2172), to a sheet or a board an open project lists or
    /// holds, and answered as that document's own path, never the client's
    /// spelling. A path outside every open project, a loose sheet and any
    /// other kind are refused. `text` was checked by [`check_plain_path`];
    /// the answer is the project's own path and is not held to that rule.
    pub(crate) fn client_open_path(
        &self,
        call: &CallContext<()>,
        text: &str,
    ) -> Result<PathBuf, String> {
        let target = match DocumentTarget::parse(text) {
            Ok(target @ DocumentTarget::Path(_)) => target,
            _ => return Err(format!("`path` {text} is not an absolute file path")),
        };
        let entry = self.resolve_document_target(call, &target)?;
        refuse_outside_projects(&entry)?;
        if !matches!(entry.kind, DocumentKind::Schematic | DocumentKind::Pcb) {
            return Err(format!(
                "{} is not a sheet or a board: a command client opens only those",
                entry.name
            ));
        }
        entry
            .path
            .ok_or_else(|| format!("{} has no file to open", entry.name))
    }
}

#[cfg(test)]
#[path = "client_document_tests.rs"]
mod tests;
