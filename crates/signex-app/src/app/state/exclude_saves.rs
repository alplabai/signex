//! Exclude from Project prompts whose Save is still writing (#3734). The
//! Save All carries only a ticket (`SaveAllNext::ExcludeFromProject`), so
//! its core-bound tail holds no dialog state; the GUI holds the prompt here.

use std::collections::HashMap;

use crate::app::RemoveDialogState;

#[derive(Debug, Default)]
pub struct ExcludeSaves {
    held: HashMap<u64, RemoveDialogState>,
    /// The last ticket handed out.
    ticket: u64,
}

impl ExcludeSaves {
    /// Hold `dialog` while its Save All writes; the ticket names it.
    pub(crate) fn hold(&mut self, dialog: RemoveDialogState) -> u64 {
        self.ticket += 1;
        self.held.insert(self.ticket, dialog);
        self.ticket
    }

    /// The prompt a settled Save All was writing for. Asked once.
    pub(crate) fn take(&mut self, ticket: u64) -> Option<RemoveDialogState> {
        self.held.remove(&ticket)
    }
}
