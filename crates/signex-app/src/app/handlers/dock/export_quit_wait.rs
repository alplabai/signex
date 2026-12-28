//! Quit waits for the exports under way (`running_exports`): a file still
//! being made, a Fabrication Outputs run, an Export Job's package up to its
//! Clear. As for the project commits (`commit_quit_wait`), the wait comes
//! before any quit teardown and the window stays usable. It has no time
//! limit: an export that was started is finished, as it always was. The wait
//! looks again by message instead of blocking, because the steps of a
//! package go through `update`.

use std::time::Duration;

use iced::Task;

use crate::app::commit_waits::commit_wait;
use crate::app::contracts::CommitWaitMsg;
use crate::app::running_exports::QuitStep;
use crate::app::{Message, Signex};

/// How long the quit waits before it looks at the exports again.
const LOOK_AGAIN: Duration = Duration::from_millis(100);

impl Signex {
    /// With an export under way, the quit waits for it and then goes on with
    /// `step`. `None`: the quit goes on now.
    pub(super) fn wait_for_exports_before_quit(&mut self, step: QuitStep) -> Option<Task<Message>> {
        wait_for_exports_before_quit(self, step)
    }

    /// The end of a quit with no window left to ask in, or of a headless
    /// session: flush and exit, once no export runs.
    pub(crate) fn exit_once_exports_ended(&mut self) -> Task<Message> {
        match self.wait_for_exports_before_quit(QuitStep::Exit) {
            Some(wait) => wait,
            None => self.flush_quit_writes_then(iced::exit()),
        }
    }

    /// `CommitWaitMsg::QuitLooksAtExports`: go on with the quit that waits,
    /// or wait on.
    pub(crate) fn look_at_exports_again(&mut self) -> Task<Message> {
        look_at_exports_again(self)
    }
}

fn wait_for_exports_before_quit(app: &mut Signex, step: QuitStep) -> Option<Task<Message>> {
    let running = &mut app.ui_state.running_exports;
    if !running.is_any() {
        running.end_quit_wait();
        return None;
    }
    let is_waiting = running.start_quit_wait(step);
    if step == QuitStep::CloseWindow {
        app.ui_state.quit_wait_unsaved = Some(app.unsaved_with_revisions());
    }
    if is_waiting {
        return Some(Task::none());
    }
    crate::diagnostics::log_info("Quit: waiting for the running export to end");
    Some(look_later())
}

fn look_later() -> Task<Message> {
    Task::perform(crate::io_ports::sleep(LOOK_AGAIN), |()| {
        commit_wait(CommitWaitMsg::QuitLooksAtExports)
    })
}

fn look_at_exports_again(app: &mut Signex) -> Task<Message> {
    let running = &mut app.ui_state.running_exports;
    if running.is_any() && running.is_quit_waiting() {
        return look_later();
    }
    match running.end_quit_wait() {
        Some(QuitStep::CloseWindow) => app.resume_quit_after_wait(),
        Some(QuitStep::Exit) => app.flush_quit_writes_then(iced::exit()),
        None => Task::none(),
    }
}

#[cfg(test)]
#[path = "export_quit_wait_tests.rs"]
mod tests;
