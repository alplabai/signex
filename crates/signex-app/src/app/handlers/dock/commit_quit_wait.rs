//! Quit waits for the project commits still queued or running (#4291). While
//! the main window is open the wait comes before any quit teardown, as the
//! keyboard shortcuts write's does: the window stays usable, so an edit made
//! meanwhile opens the Exit confirm again instead of being lost. A quit with
//! no window left to ask in waits inside its flush (`commit_waits`).
//! Decision: docs/DECISIONS.md, "Commits waiting at quit".

use iced::Task;

use crate::app::commit_waits::commit_wait;
use crate::app::contracts::CommitWaitMsg;
use crate::app::{Message, Signex};

impl Signex {
    /// With the main window open and a project commit queued or running, the
    /// quit waits for all of them, at most `quit_journal_wait`; then
    /// `CommitWaitMsg::QuitCommitsEnded` or `QuitCommitsTimedOut` goes on
    /// with it. `None`: the quit goes on now.
    pub(super) fn wait_for_commits_before_quit(&mut self) -> Option<Task<Message>> {
        wait_for_commits_before_quit(self)
    }
}

fn wait_for_commits_before_quit(app: &mut Signex) -> Option<Task<Message>> {
    let has_commits = (app.document_state.version_queue.projects().next()).is_some();
    if !app.ui_state.main_window_opened || !has_commits || app.agent.commit_waits.quit_gave_up() {
        return None;
    }
    crate::diagnostics::log_info("Quit: waiting for the project commits to end");
    app.ui_state.quit_wait_unsaved = Some(app.unsaved_with_revisions());
    let limit = app.agent.quit_journal_wait;
    let (timer, handle) = Task::perform(crate::io_ports::sleep(limit), |()| {
        commit_wait(CommitWaitMsg::QuitCommitsTimedOut)
    })
    .abortable();
    app.agent.commit_waits.start_quit_wait(handle);
    Some(timer)
}
