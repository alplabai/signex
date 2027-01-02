//! What the Exit confirm showed (#3996): as the wait for the keyboard
//! shortcuts write does (#3991), the confirm marks each unsaved file with its
//! revision, each Component row with its work and the sketch a board owes.
//! Its Discard All then asks again for an edit made behind it, also to a file
//! or row it already lists, and exits at once when nothing changed since.

use crate::app::Signex;
use crate::app::state::QuitWaitUnsaved;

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
}

fn mark_quit_prompt(app: &mut Signex) {
    app.ui_state.quit_prompt_unsaved = Some(Box::new(app.unsaved_with_revisions()));
}

fn edited_behind_quit_prompt(app: &mut Signex) -> bool {
    let mark = app.ui_state.quit_prompt_unsaved.take().map(|mark| *mark);
    QuitWaitUnsaved::is_edited_behind_prompt(mark, || app.unsaved_with_revisions())
}
