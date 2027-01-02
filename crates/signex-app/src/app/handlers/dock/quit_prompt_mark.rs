//! What a prompt that can discard unsaved work showed. The Exit confirm
//! (#3996): as the wait for the keyboard shortcuts write does (#3991), it
//! marks each unsaved file with its revision, each Component row with its
//! work and the sketch a board owes. Its Discard All then asks again for an
//! edit made behind it, also to a file or row it already lists, and exits at
//! once when nothing changed since. The Close Project and Close Library
//! prompts mark the work they list the same way (#4561) and keep the mark in
//! their own state.

use std::path::PathBuf;

use crate::app::Signex;
use crate::app::state::document_kinds::document_kinds;
use crate::app::state::{QuitWaitUnsaved, UnsavedDocuments};
use crate::library::state::EditorAddress;

impl Signex {
    /// Mark the unsaved work the Exit confirm shows now.
    pub(super) fn mark_quit_prompt(&mut self) {
        mark_quit_prompt(self)
    }

    /// Whether unsaved work changed since the Exit confirm was marked; the
    /// mark is used up. No mark (a confirm no quit request opened): `false`,
    /// and the caller's check of what the confirm lists stands alone.
    pub(super) fn edited_behind_quit_prompt(&mut self) -> bool {
        edited_behind_quit_prompt(self)
    }

    /// Whether one of `files`, whose changes the Exit confirm's Discard
    /// '<project>' drops, was edited since the confirm was marked; the mark is
    /// used up. No mark: `true` (#4561).
    pub(super) fn any_edited_behind_quit_prompt(&mut self, files: &[PathBuf]) -> bool {
        any_edited_behind_quit_prompt(self, files)
    }

    /// The work a close prompt lists as it is now: each of `files` with its
    /// revision, each of `rows` with its work, and the sketch one of `files`
    /// owes.
    pub(crate) fn listed_work(
        &mut self,
        files: &[PathBuf],
        rows: &[EditorAddress],
    ) -> QuitWaitUnsaved {
        listed_work(self, files, rows)
    }
}

fn mark_quit_prompt(app: &mut Signex) {
    app.ui_state.quit_prompt_unsaved = Some(Box::new(app.unsaved_with_revisions()));
}

fn edited_behind_quit_prompt(app: &mut Signex) -> bool {
    let mark = app.ui_state.quit_prompt_unsaved.take().map(|mark| *mark);
    QuitWaitUnsaved::is_edited_behind_prompt(mark, || app.unsaved_with_revisions())
}

fn any_edited_behind_quit_prompt(app: &mut Signex, files: &[PathBuf]) -> bool {
    let mark = app.ui_state.quit_prompt_unsaved.take().map(|mark| *mark);
    QuitWaitUnsaved::is_any_edited_behind(mark, &app.unsaved_with_revisions(), files)
}

fn listed_work(app: &mut Signex, files: &[PathBuf], rows: &[EditorAddress]) -> QuitWaitUnsaved {
    app.document_state.track_document_revisions();
    let listed = UnsavedDocuments {
        files: files.to_vec(),
        rows: rows.to_vec(),
    };
    let mut work = work_of(app, &listed, false);
    // The sketch of a board the prompt does not list is not its work.
    let owes_listed = (app.board_sketch_owed()).is_some_and(|board| files.contains(&board));
    if !owes_listed {
        work.owed_sketch = None;
    }
    work
}

/// The mark of `unsaved`, with what each kind of document adds to it. The
/// caller has the revisions tracked.
pub(super) fn work_of(
    app: &Signex,
    unsaved: &UnsavedDocuments,
    keymap_draft: bool,
) -> QuitWaitUnsaved {
    let mut mark = app.document_state.unsaved_mark(unsaved, keymap_draft);
    for kind in document_kinds() {
        kind.mark_unsaved(app, unsaved, &mut mark);
    }
    mark
}
