//! External-edit poll handlers (#531): refresh the `OpenLibrary` caches of
//! a `.snxlib` another process changed. The timer and the off-thread `stat`
//! live in `library::external_poll`.

use super::*;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use crate::library::external_poll;
use crate::library::refresh::RefreshFollowUp;

impl Signex {
    /// Timer tick: start the off-thread `stat` pass, unless the previous
    /// one is still running (or stuck past its timeout) or nothing is
    /// mounted.
    pub(super) fn handle_external_edits_poll_ticked(&mut self) -> Task<Message> {
        handle_external_edits_poll_ticked(self)
    }

    fn start_library_stat_pass(&mut self) -> Task<Message> {
        start_library_stat_pass(self)
    }

    /// `stat` pass done: refresh every library it named and tell the user
    /// in the Messages panel, so an external edit never changes the view
    /// silently. A pass that timed out or failed is reported once, not per
    /// tick.
    pub(super) fn handle_external_edits_polled(
        &mut self,
        outcome: external_poll::PollOutcome,
    ) -> Task<Message> {
        handle_external_edits_polled(self, outcome)
    }
}

fn handle_external_edits_poll_ticked(app: &mut Signex) -> Task<Message> {
    // The only clock `view` gets (ages of cached prices).
    app.library.clock = chrono::Utc::now();
    // The same tick re-checks the project tree's `(missing)` marks (#111).
    let stat_pass = app.start_library_stat_pass();
    // ...and open documents against the disk (#1877).
    let disk_poll = app.start_document_disk_poll();
    // ...and the repository a Version control section is showing.
    let repos = Task::batch([
        app.reread_shown_project_repos(),
        app.resume_parked_branch_switch(),
    ]);
    match app.start_project_fs_probe(true) {
        Some(probe) => Task::batch([stat_pass, disk_poll, repos, probe]),
        None => Task::batch([stat_pass, disk_poll, repos]),
    }
}

fn start_library_stat_pass(app: &mut Signex) -> Task<Message> {
    let stat_running = &app.library.external_poll_stat_running;
    if app.library.external_poll_in_flight || stat_running.load(Ordering::SeqCst) {
        return Task::none();
    }
    let watched = app.library.watched_libraries();
    if watched.is_empty() {
        return Task::none();
    }
    app.library.external_poll_in_flight = true;
    let stat_running = Arc::clone(stat_running);
    Task::perform(
        external_poll::changed_libraries(watched, stat_running),
        |outcome| Message::Library(LibraryMessage::ExternalEditsPolled(outcome)),
    )
}

fn handle_external_edits_polled(
    app: &mut Signex,
    outcome: external_poll::PollOutcome,
) -> Task<Message> {
    app.library.external_poll_in_flight = false;
    let changed = match outcome {
        external_poll::PollOutcome::TimedOut => {
            if !app.library.external_poll_stall_reported {
                app.library.external_poll_stall_reported = true;
                crate::diagnostics::log_warning(format!(
                    "[library] checking mounted libraries for external edits took longer \
                         than {} s (an unreachable network drive?); paused until it responds",
                    external_poll::POLL_TIMEOUT.as_secs()
                ));
            }
            return Task::none();
        }
        external_poll::PollOutcome::Failed(reason) => {
            if !app.library.external_poll_failure_reported {
                app.library.external_poll_failure_reported = true;
                crate::diagnostics::log_warning(format!(
                    "[library] checking mounted libraries for external edits failed: \
                         {reason}; retrying quietly until a check succeeds"
                ));
            }
            return Task::none();
        }
        external_poll::PollOutcome::Changed(changed) => changed,
    };
    let stalled = std::mem::take(&mut app.library.external_poll_stall_reported);
    let failed = std::mem::take(&mut app.library.external_poll_failure_reported);
    if stalled || failed {
        crate::diagnostics::log_info("[library] external-edit checks resumed");
    }
    let mut tasks = Vec::new();
    for (path, stamp) in &changed {
        let Some(lib) = app.library.library_at(path) else {
            continue;
        };
        // A refresh of this library is already on its way: its caches
        // are about to change, and what the stamp shows may be the
        // app's own write.
        if app.library.refresh_in_flight(path) {
            continue;
        }
        // The caches were refilled under this exact stamp while the pass
        // ran (an in-app write): the result is stale, nothing to do.
        if lib.observed_stamp == Some(*stamp) {
            continue;
        }
        // Quiet only when the file is exactly what the app's own class
        // write left; any later external edit changes the stamp and is
        // reported as usual.
        let own_edit = lib.own_edit_stamp == Some(*stamp);
        tasks.push(app.refresh_library_task(
            path,
            RefreshFollowUp::ExternalEdit {
                stamp: *stamp,
                own_edit,
            },
        ));
    }
    Task::batch(tasks)
}
