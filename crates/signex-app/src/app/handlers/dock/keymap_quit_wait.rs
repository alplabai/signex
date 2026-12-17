//! Quit waits for the Preferences keyboard shortcuts write (#3340), which
//! runs in a task and is registered in no other quit barrier. While the
//! main window is open the wait comes before any quit teardown, and a write
//! that fails or is still running at the limit keeps the page's edits and
//! the Exit confirm asks instead (#3325).

use std::time::Duration;

use iced::Task;
use signex_i18n::{RenderTranslatable, Translatable, shortcut_ids as sids};

use crate::app::state::{WriteEnded, WriteWaited};
use crate::app::{Message, PreferencesMsg, Signex};
use crate::keymap::LOCK_DEADLINE;

/// How long quit waits for the keymap write before giving up: the write's
/// own lock wait ([`LOCK_DEADLINE`]) plus a margin for the write itself, so
/// a write that is waiting on the lock is never cut short by quit.
pub(super) const KEYMAP_WRITE_QUIT_LIMIT: Duration =
    Duration::from_secs(LOCK_DEADLINE.as_secs() + KEYMAP_WRITE_MARGIN_SECS);

/// What the write itself may take once it holds the lock.
const KEYMAP_WRITE_MARGIN_SECS: u64 = 2;

impl Signex {
    /// The keymap write a quit waits for: the one a Preferences save
    /// started, unless a quit already gave up on it (#3325).
    pub(crate) fn keymap_write_quit_waits_for(&self) -> Option<WriteEnded> {
        self.ui_state
            .preferences_keymap_writing
            .as_ref()
            .filter(|writing| !writing.quit_gave_up)
            .map(|writing| writing.ended.clone())
    }

    /// Run `next` once the keymap write has ended, or after
    /// [`KEYMAP_WRITE_QUIT_LIMIT`], saying in the log that the shortcuts
    /// were not saved. This is the wait inside the quit's flush: by then
    /// nobody is asked, so it serves the second round (the main window has
    /// closed) and headless runs.
    pub(super) fn wait_for_keymap_write_then(&self, next: Task<Message>) -> Task<Message> {
        wait_for_keymap_write(
            self.keymap_write_quit_waits_for(),
            KEYMAP_WRITE_QUIT_LIMIT,
            next,
        )
    }

    /// With the main window open and a keymap write running that has not
    /// saved, the quit waits for it before any of its teardown (#3325): the
    /// returned task ends in `PreferencesMsg::KeymapWriteSavedAtQuit` or
    /// `KeymapWriteNotSavedAtQuit`. `None`: the quit goes on.
    pub(super) fn wait_for_keymap_write_before_quit(&self) -> Option<Task<Message>> {
        if !self.ui_state.main_window_opened {
            return None;
        }
        let ended = self.keymap_write_quit_waits_for()?;
        if ended.is_saved() {
            return None;
        }
        Some(wait_for_keymap_write_or_ask(ended, KEYMAP_WRITE_QUIT_LIMIT))
    }

    /// The keymap write a quit waited for saved
    /// (`PreferencesMsg::KeymapWriteSavedAtQuit`): the quit goes on. Once
    /// the main window has closed, the quit's last round exits on its own.
    pub(crate) fn resume_quit_after_keymap_write(&mut self) -> Task<Message> {
        if !self.ui_state.main_window_opened {
            return Task::none();
        }
        self.close_main_window_now()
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

/// [`Signex::wait_for_keymap_write_before_quit`]'s wait: the write saved,
/// or it did not (failed, or still running at `limit`). A wait that cannot
/// run counts as a write that did not save.
pub(super) fn wait_for_keymap_write_or_ask(ended: WriteEnded, limit: Duration) -> Task<Message> {
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let waited = ended.wait_outcome(limit);
                if waited == WriteWaited::TimedOut {
                    crate::diagnostics::log_error_line(not_saved_line(limit));
                }
                waited
            })
            .await
            .unwrap_or(WriteWaited::Failed)
        },
        |waited| {
            Message::Preferences(match waited {
                WriteWaited::Saved => PreferencesMsg::KeymapWriteSavedAtQuit,
                WriteWaited::Failed | WriteWaited::TimedOut => {
                    PreferencesMsg::KeymapWriteNotSavedAtQuit
                }
            })
        },
    )
}

/// The Messages line for a write still running at the deadline.
pub(super) fn not_saved_line(limit: Duration) -> String {
    Translatable::new(sids::PREF_KEYMAP_QUIT_NOT_SAVED)
        .arg("seconds", limit.as_secs().to_string())
        .render_en_us()
}
