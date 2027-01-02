//! How far the end of a quit with the main window open has come (#4567), and
//! the keyboard shortcuts draft it may drop. The steps are in
//! `handlers/dock/last_quit_wait.rs`.

use crate::keymap::KeymapEditorModel;

#[derive(Debug, Default)]
pub(crate) struct QuitEnd {
    /// The last wait before the window closes runs.
    is_waiting: bool,
    /// The windows are told to close: the quit cannot be called off.
    is_final: bool,
    /// A prompt opened, or Cancel was answered, since the waits under way
    /// started: their end does not go on with the quit. The next step towards
    /// closing, from a new answer or a new quit, clears it.
    is_superseded: bool,
    /// The kept shortcuts draft as Discard All was answered for it. It stays
    /// on the page until the quit is final.
    agreed_draft: Option<KeymapEditorModel>,
    /// The line this quit last named the owed library updates with.
    named_owed: Option<String>,
}

impl QuitEnd {
    pub(crate) fn start_wait(&mut self) {
        self.is_waiting = true;
    }

    /// The last wait is over: whether one ran.
    pub(crate) fn end_wait(&mut self) -> bool {
        std::mem::take(&mut self.is_waiting)
    }

    pub(crate) fn make_final(&mut self) {
        self.is_final = true;
    }

    pub(crate) fn is_final(&self) -> bool {
        self.is_final
    }

    /// The quit under way goes on without being asked: a further request, or
    /// the end of an earlier wait, starts nothing.
    pub(crate) fn goes_on_by_itself(&self) -> bool {
        self.is_waiting || self.is_final
    }

    pub(crate) fn supersede_waits(&mut self) {
        self.is_superseded = true;
    }

    /// The quit goes on to close: the end of a wait counts again.
    pub(crate) fn go_on(&mut self) {
        self.is_superseded = false;
    }

    pub(crate) fn is_superseded(&self) -> bool {
        self.is_superseded
    }

    pub(crate) fn agree_to_drop(&mut self, draft: KeymapEditorModel) {
        self.agreed_draft = Some(draft);
    }

    /// Whether `draft` is the one agreed to go; an edit to it since is not.
    pub(crate) fn has_agreed_to_drop(&self, draft: &KeymapEditorModel) -> bool {
        self.agreed_draft.as_ref() == Some(draft)
    }

    /// Whether `line` names other owed updates than this quit named last; it
    /// is the one named last from here.
    pub(crate) fn is_new_owed_line(&mut self, line: &str) -> bool {
        let is_new = self.named_owed.as_deref() != Some(line);
        if is_new {
            self.named_owed = Some(line.to_string());
        }
        is_new
    }

    pub(crate) fn forget_named_owed(&mut self) {
        self.named_owed = None;
    }

    pub(crate) fn forget_agreed_draft(&mut self) {
        self.agreed_draft = None;
    }
}
