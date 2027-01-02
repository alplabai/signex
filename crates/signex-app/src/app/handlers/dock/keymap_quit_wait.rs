//! Quit waits for the Preferences keyboard shortcuts write (#3340), which
//! runs in a task and is registered in no other quit barrier. While the
//! main window is open the wait comes before any quit teardown, and a write
//! that fails or is still running at the limit keeps the page's edits and
//! the Exit confirm asks instead (#3325).

use std::time::Duration;

use iced::Task;
use signex_i18n::{RenderTranslatable, Translatable, shortcut_ids as sids};

use super::last_quit_wait::LastLook;
use super::quit_prompt_mark::work_of;
use crate::app::state::{QuitWaitUnsaved, WriteEnded, WriteWaited};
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
        keymap_write_quit_waits_for(self)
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
    ///
    /// The unsaved work as the wait starts is marked (#3991): the Exit
    /// confirm was answered by then, or nothing was unsaved.
    pub(super) fn wait_for_keymap_write_before_quit(&mut self) -> Option<Task<Message>> {
        wait_for_keymap_write_before_quit(self)
    }

    /// The keymap write a quit waited for saved
    /// (`PreferencesMsg::KeymapWriteSavedAtQuit`), or its wait for the
    /// project commits is over (#4291): the quit goes on. Once the main
    /// window has closed, the quit's last round exits on its own.
    ///
    /// The main window stayed usable during the wait: an edit made then
    /// opens the Exit confirm again instead of being lost (#3991). Work
    /// unchanged since the wait started is not asked about again, so a
    /// Discard All does not loop. As any quit, it first commits typed values
    /// and is held (the pending system quit cancelled) while a path op runs.
    pub(crate) fn resume_quit_after_wait(&mut self) -> Task<Message> {
        resume_quit_after_wait(self)
    }

    /// Whether unsaved work changed since quit's wait started; the mark
    /// is used up. With no mark, any unsaved work counts: the quit asks
    /// rather than lose it.
    fn edited_during_quit_wait(&mut self) -> bool {
        edited_during_quit_wait(self)
    }

    /// The unsaved work now: each file with its revision, each row with its
    /// work, and the sketch a board owes. The Exit confirm marks it too
    /// (#3996).
    pub(crate) fn unsaved_with_revisions(&mut self) -> QuitWaitUnsaved {
        unsaved_with_revisions(self)
    }
}

fn keymap_write_quit_waits_for(app: &Signex) -> Option<WriteEnded> {
    app.ui_state
        .preferences_keymap_writing
        .as_ref()
        .filter(|writing| !writing.quit_gave_up)
        .map(|writing| writing.ended.clone())
}

fn wait_for_keymap_write_before_quit(app: &mut Signex) -> Option<Task<Message>> {
    if !app.ui_state.main_window_opened {
        return None;
    }
    let ended = app.keymap_write_quit_waits_for()?;
    if ended.is_saved() {
        return None;
    }
    app.ui_state.quit_wait_unsaved = Some(app.unsaved_with_revisions());
    Some(wait_for_keymap_write_or_ask(ended, KEYMAP_WRITE_QUIT_LIMIT))
}

fn resume_quit_after_wait(app: &mut Signex) -> Task<Message> {
    go_on_after_wait(app, LastLook::Owed)
}

/// [`Signex::resume_quit_after_wait`], with whether the quit looked for
/// unsaved work in its last wait already.
pub(super) fn go_on_after_wait(app: &mut Signex, look: LastLook) -> Task<Message> {
    // The quit is past this wait: its last wait keeps its own mark.
    if app.ui_state.quit_end.goes_on_by_itself() {
        return Task::none();
    }
    // A prompt opened since the wait started: its answer decides, and a
    // Cancel there ended the quit.
    if app.ui_state.app_quit_confirm.is_some() || app.ui_state.quit_end.is_superseded() {
        return Task::none();
    }
    if !app.ui_state.main_window_opened {
        app.ui_state.quit_wait_unsaved = None;
        return Task::none();
    }
    // As a quit does: a value still typed in a field is committed (so it
    // counts as an edit below), and a path op started in the wait holds it.
    if !app.prepare_quit() {
        app.ui_state.quit_wait_unsaved = None;
        return Signex::decline_quit();
    }
    if app.edited_during_quit_wait() {
        return app.handle_app_quit_requested();
    }
    // A timing draft its sheet refused in the wait asks, as in any quit.
    if app.ask_before_quitting_with_held_drafts() {
        return Signex::decline_quit();
    }
    app.close_main_window_after(look)
}

fn edited_during_quit_wait(app: &mut Signex) -> bool {
    let now = app.unsaved_with_revisions();
    QuitWaitUnsaved::is_edited_in_wait(app.ui_state.quit_wait_unsaved.take(), &now)
}

fn unsaved_with_revisions(app: &mut Signex) -> QuitWaitUnsaved {
    app.document_state.track_document_revisions();
    let unsaved = app.unsaved_set();
    let keymap_draft = app.asks_about_keymap_draft();
    work_of(app, &unsaved, keymap_draft)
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
