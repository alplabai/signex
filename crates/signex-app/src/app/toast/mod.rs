//! The shared toast surface (#3350): one card look in three tones
//! ([`ToastCard`]), one timeout ([`expire_after`]), and the shell's own
//! toasts ([`Toasts`]), stacked at the bottom centre of the canvas, for an
//! edit whose Undo is not the key of the tab it was made on. A toast that
//! belongs to one surface (the net colour palette, Manage Layouts, the board
//! sketch) draws the same card where that surface puts it. No toast moves,
//! fades or slides, so there is no motion to reduce. See `docs/TOASTS.md`.

mod card;
mod shell;
#[cfg(test)]
mod tests;

use std::time::Duration;

use iced::Task;

pub(crate) use card::{
    ToastAction, ToastCard, ToastDismiss, ToastLink, ToastTone, narrowest_done_toast,
};
pub use shell::{ShellToast, ToastOpens, ToastUndo, Toasts};

use crate::app::Message;

/// How long a toast shows (mockup rows 71 and 208).
pub(crate) const TOAST_DURATION: Duration = Duration::from_secs(6);

/// The most shell toasts shown at once; a newer one drops the oldest.
pub(crate) const MAX_SHELL_TOASTS: usize = 3;

/// What happened to one of the shell's toasts, by its id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastMsg {
    /// Its Undo was pressed.
    UndoPressed(u64),
    /// Its link was pressed (#3475).
    LinkPressed(u64),
    /// It timed out.
    Expired(u64),
}

/// `expired`, sent after `after`: a toast's timeout. The surface drops the
/// toast only when `expired` still names the one it shows, so a newer toast
/// outlives an older timer.
pub(crate) fn expire_after(after: Duration, expired: Message) -> Task<Message> {
    // Built inside the future: `sleep` needs the runtime the task runs on.
    Task::perform(async move { tokio::time::sleep(after).await }, move |()| {
        expired
    })
}
