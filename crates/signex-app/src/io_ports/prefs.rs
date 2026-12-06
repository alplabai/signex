//! The shell's preference write for a value kept per project (#2793): the
//! BOM Studio's Build quantity and Overage. It is the ordered, off-thread
//! `prefs.json` merge, so the edits of one key land in the order the user
//! made them and a quit waits for the last one.

use iced::Task;

use crate::app::Message;

/// Merge the preference `key` through `write` on the blocking pool, in the
/// order the edits of `key` were made; `done` turns the outcome into the
/// message that says a failure.
pub(crate) fn keep_merged<T: Send + 'static>(
    key: &'static str,
    write: impl FnOnce() -> Result<T, String> + Send + 'static,
    done: impl Fn(Result<T, String>) -> Message + Send + 'static,
) -> Task<Message> {
    crate::fonts::background_pref_merge(key, write, done)
}
