//! Quit waits for the Preferences keyboard shortcuts write (#3340), which
//! runs in a task and is registered in no other quit barrier.

use std::time::Duration;

use iced::Task;
use signex_i18n::{RenderTranslatable, Translatable, shortcut_ids as sids};

use crate::app::state::WriteEnded;
use crate::app::{Message, Signex};
use crate::keymap::LOCK_DEADLINE;

/// How long quit waits for the keymap write before giving up: the write's
/// own lock wait ([`LOCK_DEADLINE`]) plus a margin for the write itself, so
/// a write that is waiting on the lock is never cut short by quit.
pub(super) const KEYMAP_WRITE_QUIT_LIMIT: Duration =
    Duration::from_secs(LOCK_DEADLINE.as_secs() + KEYMAP_WRITE_MARGIN_SECS);

/// What the write itself may take once it holds the lock.
const KEYMAP_WRITE_MARGIN_SECS: u64 = 2;

impl Signex {
    /// Run `next` once the keymap write a Preferences save started has
    /// ended, or after [`KEYMAP_WRITE_QUIT_LIMIT`], saying in Messages that
    /// the shortcuts were not saved.
    pub(super) fn wait_for_keymap_write_then(&self, next: Task<Message>) -> Task<Message> {
        let ended = self
            .ui_state
            .preferences_keymap_writing
            .as_ref()
            .map(|writing| writing.ended.clone());
        wait_for_keymap_write(ended, KEYMAP_WRITE_QUIT_LIMIT, next)
    }
}

/// [`Signex::wait_for_keymap_write_then`] for the write `ended` belongs to,
/// if any, with the bound `limit`.
pub(super) fn wait_for_keymap_write(
    ended: Option<WriteEnded>,
    limit: Duration,
    next: Task<Message>,
) -> Task<Message> {
    let Some(ended) = ended else {
        return next;
    };
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                if !ended.wait(limit) {
                    crate::diagnostics::log_error_line(not_saved_line(limit));
                }
            })
            .await
            .ok();
        },
        |()| Message::noop(),
    )
    .chain(next)
}

/// The Messages line for a write still running at the deadline.
pub(super) fn not_saved_line(limit: Duration) -> String {
    Translatable::new(sids::PREF_KEYMAP_QUIT_NOT_SAVED)
        .arg("seconds", limit.as_secs().to_string())
        .render_en_us()
}
