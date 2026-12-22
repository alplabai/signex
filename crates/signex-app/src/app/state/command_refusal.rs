//! The writers of the command refusal slot (#4064): an open or create command
//! arms it with the path it asks for, the open path fills it with the reason
//! it made no document, and the command takes it for its answer.

use std::path::{Path, PathBuf};

use super::DocumentState;

impl DocumentState {
    /// Arm the slot for a command that asks for `path`.
    pub(crate) fn arm_command_refusal(&mut self, path: Option<PathBuf>) {
        self.command_refusal.arm(path);
    }

    /// Name `path` as the armed command's document.
    pub(crate) fn bind_command_refusal(&mut self, path: &Path) {
        self.command_refusal.bind(path);
    }

    /// Keep `reason` as why the armed command made no document.
    pub(crate) fn fill_command_refusal(&mut self, reason: &str) {
        self.command_refusal.fill(reason);
    }

    /// The kept reason, if any, leaving the slot empty.
    pub(crate) fn take_command_refusal(&mut self) -> Option<String> {
        self.command_refusal.take()
    }
}
