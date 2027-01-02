//! Quit waits for the exports under way (`running_exports`): a file still
//! being made, a Fabrication Outputs run, an Export Job's package up to its
//! Clear. As for the project commits (`commit_quit_wait`), the wait comes
//! before any quit teardown and the window stays usable. It has no time
//! limit: an export that was started is finished, as it always was. The wait
//! looks again by message instead of blocking, because the steps of a
//! package go through `update`.

use std::time::Duration;

use iced::Task;
use signex_i18n::ids;

use crate::app::commit_waits::{commit_wait, exit_after_messages};
use crate::app::contracts::CommitWaitMsg;
use crate::app::running_exports::QuitStep;
use crate::app::state::ErrorNotice;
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
        exit_once_exports_ended(self)
    }

    /// `CommitWaitMsg::QuitLooksAtExports`: go on with the quit that waits,
    /// or wait on.
    pub(crate) fn look_at_exports_again(&mut self) -> Task<Message> {
        look_at_exports_again(self)
    }

    /// Say in a card that the quit waits for an export; asking to quit again
    /// brings a dismissed one back.
    pub(super) fn show_export_wait(&mut self) {
        show_export_wait(self)
    }
}

fn exit_once_exports_ended(app: &mut Signex) -> Task<Message> {
    match app.wait_for_exports_before_quit(QuitStep::Exit) {
        Some(wait) => wait,
        None => app.flush_quit_writes_then(exit_after_messages()),
    }
}

fn show_export_wait(app: &mut Signex) {
    app.document_view.raise_or_queue_notice(export_wait_card());
}

fn export_wait_card() -> ErrorNotice {
    ErrorNotice::quit_held(ids::NOTICE_QUIT_HELD_EXPORT)
}

/// The wait is over: take its card away, and return the quit's next step.
fn end_export_wait(app: &mut Signex) -> Option<QuitStep> {
    let step = app.ui_state.running_exports.end_quit_wait()?;
    let card = export_wait_card();
    let view = &mut app.document_view;
    view.queued_notices.retain(|queued| *queued != card);
    if view.error_notice.as_ref() == Some(&card) {
        view.close_error_notice();
    }
    Some(step)
}

fn wait_for_exports_before_quit(app: &mut Signex, step: QuitStep) -> Option<Task<Message>> {
    if !app.ui_state.running_exports.is_any() {
        end_export_wait(app);
        return None;
    }
    let is_waiting = app.ui_state.running_exports.start_quit_wait(step);
    if step == QuitStep::CloseWindow {
        app.ui_state.quit_wait_unsaved = Some(app.unsaved_with_revisions());
        app.show_export_wait();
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
    let running = &app.ui_state.running_exports;
    if running.is_any() && running.is_quit_waiting() {
        return look_later();
    }
    match end_export_wait(app) {
        Some(QuitStep::CloseWindow) => app.resume_quit_after_wait(),
        Some(QuitStep::Exit) => app.flush_quit_writes_then(exit_after_messages()),
        None => Task::none(),
    }
}

#[cfg(test)]
#[path = "export_quit_wait_tests.rs"]
mod tests;
