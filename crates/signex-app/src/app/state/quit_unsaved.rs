//! What Exit asks about and may discard, as core operations of
//! [`DocumentState`] (ADR-0006). A change to work the prompt already lists is
//! found by its mark (`quit_wait_unsaved.rs`).

use std::path::PathBuf;

use super::unsaved_work::UnsavedDocuments;
use super::{AgreedDiscard, DocumentState};
use crate::library::state::EditorAddress;

/// The unsaved work an Exit asks about.
#[derive(Debug, PartialEq)]
pub(crate) struct QuitUnsaved {
    pub(crate) documents: UnsavedDocuments,
    /// A keyboard shortcuts draft kept from a failed write (#3325).
    pub(crate) keymap_draft: bool,
}

/// What the Exit prompt showed.
pub(crate) struct ShownQuit<'a> {
    pub(crate) files: &'a [PathBuf],
    pub(crate) rows: &'a [EditorAddress],
    pub(crate) keymap_draft: bool,
}

impl QuitUnsaved {
    pub(crate) fn is_empty(&self) -> bool {
        self.documents.is_empty() && !self.keymap_draft
    }

    /// Whether Discard All asks again instead of discarding: it discards only
    /// what was `shown`, so not when work became unsaved since, or when what
    /// was shown was edited behind the prompt (`is_edited_behind`, #3996).
    /// Work that was saved since is no reason to ask.
    pub(crate) fn asks_again(&self, shown: &ShownQuit<'_>, is_edited_behind: bool) -> bool {
        is_edited_behind
            || self.documents.has_unseen(shown.files, shown.rows)
            || (self.keymap_draft && !shown.keymap_draft)
    }
}

impl DocumentState {
    /// What an Exit asks about: all unsaved work, with what the interface
    /// holds `elsewhere` and its `keymap_draft`, but not the changes `agreed`
    /// to go at an earlier prompt of this Exit.
    pub(crate) fn quit_asks(
        &self,
        elsewhere: UnsavedDocuments,
        keymap_draft: bool,
        agreed: &[AgreedDiscard],
    ) -> QuitUnsaved {
        let UnsavedDocuments { files, rows } = self.unsaved_work(elsewhere);
        QuitUnsaved {
            documents: UnsavedDocuments {
                files: self.still_asked(files, agreed),
                rows,
            },
            keymap_draft,
        }
    }
}

#[cfg(test)]
#[path = "quit_unsaved_tests.rs"]
mod tests;
