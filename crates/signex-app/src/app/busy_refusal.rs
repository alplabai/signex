//! A command client's undo, redo, `revert` or `restore_revisions` refused
//! because the person is busy on a document names that document's file, as
//! the lease refusal names it, so the reason says which file holds it: the
//! file first, then the words the busy check gives. The person's own Undo
//! and Redo keep the unnamed words: they are said on the document's own
//! tab. Rules: `docs/AGENT_EDITS.md`, "A busy refusal names the file".

use std::path::Path;

use crate::app::Signex;

impl Signex {
    /// [`Self::person_busy_on`] for the sheet at `path`, as a command
    /// client's refusal that names the sheet's file.
    pub(crate) fn person_busy_refusal(&self, path: &Path) -> Option<String> {
        person_busy_refusal(self, path)
    }

    /// [`Self::person_busy_on_board`] for the board at `path`, as a command
    /// client's refusal that names the board's file.
    pub(crate) fn person_busy_refusal_on_board(&self, path: &Path) -> Option<String> {
        person_busy_refusal_on_board(self, path)
    }

    /// Why the person's work under way on the board at `path`, named
    /// `name`, stops a command client's undo, redo, `revert` or
    /// `restore_revisions` of it: the one board decision all four ask, so
    /// they cannot disagree.
    pub(crate) fn board_busy_refusal(&self, path: &Path, name: &str) -> Option<String> {
        board_busy_refusal(self, path, name)
    }
}

/// A board sketch open on the board would write its copy over the board
/// the step leaves; then what is typed or drawn and not yet on the board
/// (`person_busy_on_board`), as the sheet and row restores refuse.
fn board_busy_refusal(app: &Signex, path: &Path, name: &str) -> Option<String> {
    let sketch = app.interaction_state.board_sketch.as_ref();
    sketch
        .filter(|session| session.board_path == path)
        .map(|_| {
            format!(
                "{name} has its board sketch open; nothing was changed. Ask the person to close it"
            )
        })
        .or_else(|| app.person_busy_refusal_on_board(path))
}

fn person_busy_refusal(app: &Signex, path: &Path) -> Option<String> {
    let busy = app.person_busy_on(path)?;
    Some(busy_refusal_naming(path, busy))
}

fn person_busy_refusal_on_board(app: &Signex, path: &Path) -> Option<String> {
    let busy = app.person_busy_on_board(path)?;
    Some(busy_refusal_naming(path, busy))
}

/// `busy`, the words of a busy check, led by the file name of `path` (the
/// whole path when it has no file name), as `notice-edit-lease-refused`
/// leads with the file it names.
pub(crate) fn busy_refusal_naming(path: &Path, busy: &str) -> String {
    format!("{}: {busy}", busy_file_name(path))
}

/// The file name a busy refusal gives for `path`: its file name, or the
/// whole path when it has none.
pub(crate) fn busy_file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}
