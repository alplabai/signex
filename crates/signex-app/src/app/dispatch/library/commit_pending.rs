//! "Commit now": retry the git commit of saved changes no commit holds (#858).
//!
//! A save whose file write succeeded stays a save when its commit fails; the
//! library lists the file as uncommitted and the browser shows a banner. This
//! is that banner's button. The commit runs off the update thread, like every
//! git write, and reports to the Messages panel.

use iced::Task;

use crate::app::{Message, Signex};
use crate::library::access::asker_of;
use crate::library::messages::LibraryMessage;
use crate::library::server_gate::ServerFeature;
use crate::library::state::CommitNowReport;
use signex_library::CommitOutcome;

impl Signex {
    pub(super) fn handle_browser_commit_pending(
        &mut self,
        library_path: std::path::PathBuf,
    ) -> Task<Message> {
        handle_browser_commit_pending(self, library_path)
    }

    pub(super) fn handle_browser_commit_pending_done(
        &mut self,
        library_path: &std::path::Path,
        result: Result<CommitOutcome, String>,
    ) -> Task<Message> {
        handle_browser_commit_pending_done(self, library_path, result)
    }
}

fn handle_browser_commit_pending(
    app: &mut Signex,
    library_path: std::path::PathBuf,
) -> Task<Message> {
    // The banner is never shown for a library-server library; a command
    // that still arrives is told why.
    if app.refuse_server_library(&library_path, ServerFeature::CommitNow) {
        return Task::none();
    }
    // A git commit in a repository whose checkout runs would race it.
    if let Err(why) = app.refuse_during_branch_switch(&library_path) {
        crate::diagnostics::log_warning(format!("[library] commit refused: {why}"));
        return Task::none();
    }
    let library = (app.library).access_to_write(&library_path, &asker_of(app), None);
    let Some(library) = library else {
        return Task::none();
    };
    if app.library.begin_commit_pending(&library_path).is_none() {
        return Task::none();
    }
    Task::perform(
        async move {
            crate::io_ports::worker::run_job(move || {
                let result = library.commit_pending("").map_err(|e| e.to_string());
                (result, library.noted_commits())
            })
            .await
            .unwrap_or_else(|e| (Err(format!("commit task failed: {e}")), None))
        },
        move |(result, commits)| {
            Message::Library(LibraryMessage::BrowserCommitPendingDone {
                library_path,
                result,
                commits,
            })
        },
    )
}

fn handle_browser_commit_pending_done(
    app: &mut Signex,
    library_path: &std::path::Path,
    result: Result<CommitOutcome, String>,
) -> Task<Message> {
    let name = library_path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| library_path.display().to_string());
    match app.library.finish_commit_pending(library_path, result) {
        CommitNowReport::Committed => {
            crate::diagnostics::log_info(format!("Committed the saved changes of {name}."));
        }
        CommitNowReport::NothingToCommit => {}
        CommitNowReport::StillNotCommitted(reason) => {
            crate::diagnostics::log_warning(format!(
                "Commit now failed for {name}: {reason}. The changes stay saved on disk."
            ));
        }
        CommitNowReport::Failed(error) => {
            crate::diagnostics::log_warning(format!("Commit now failed for {name}: {error}."));
        }
    }
    Task::none()
}
