//! The end of a quit with the main window open (#4567). The writes the app
//! can stay open after are waited for first. The window stays usable
//! meanwhile, so the quit then looks for unsaved work once more, and asks
//! about what changed. Only after that look is anything given up: what the
//! person agreed to discard goes, the commits left out are named and the
//! windows close. The journals, the
//! agent connections, the locks and a running library import end in the
//! flush after the main window closed (`exit_once_exports_ended`).

use iced::Task;

use super::keymap_quit_wait::go_on_after_wait;
use super::search_prefs_persist::wait_for_quit_writes_then;
use crate::app::commit_waits::{commit_wait, exit_after_messages, name_commits_left};
use crate::app::contracts::CommitWaitMsg;
use crate::app::handlers::erc::profile_quit_wait;
use crate::app::{Message, Signex};

/// Whether the quit still has to look for unsaved work before it closes the
/// main window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LastLook {
    Owed,
    /// The last wait ended just now and nothing had changed in it.
    Done,
}

/// Start the last wait; `CommitWaitMsg::QuitWritesEnded` ends it.
pub(super) fn start(app: &mut Signex) -> Task<Message> {
    // Said while the window that shows Messages is open.
    app.warn_owed_cascades_at_quit();
    app.ui_state.quit_end.start_wait();
    app.ui_state.quit_wait_unsaved = Some(app.unsaved_with_revisions());
    let ended = Task::done(commit_wait(CommitWaitMsg::QuitWritesEnded));
    wait_for_quit_writes_then(app, ended)
}

/// The last wait ended: ask about what changed in it, else close. An export,
/// a commit or a shortcuts or rule profile write started in it is waited for
/// as in any quit, and then there is a new last wait.
pub(crate) fn look_once_more(app: &mut Signex) -> Task<Message> {
    if !app.ui_state.quit_end.end_wait() {
        return Task::none();
    }
    go_on_after_wait(app, LastLook::Done)
}

/// Nothing is left to ask about: drop what the person agreed to discard and
/// close. The process exits once the main window has closed; the other
/// windows close with it, so no edit is made while the last writes end.
pub(super) fn finish(app: &mut Signex) -> Task<Message> {
    app.discard_kept_keymap_draft();
    profile_quit_wait::drop_agreed(app);
    let cleanup = app.autosave_discard_all();
    let main = app.ui_state.main_window_id;
    let Some(main) = main.filter(|_| app.ui_state.main_window_opened) else {
        let close = main.map_or_else(exit_after_messages, iced::window::close);
        return cleanup.chain(app.flush_quit_writes_then(close));
    };
    app.ui_state.quit_end.make_final();
    // The commits the quit gave up on are said before the window closes.
    let commits = name_commits_left(app);
    let others = app.ui_state.windows.keys().copied();
    let closes = [main].into_iter().chain(others.filter(|id| *id != main));
    let first = [cleanup, commits].into_iter();
    Task::batch(first.chain(closes.map(iced::window::close)))
}
