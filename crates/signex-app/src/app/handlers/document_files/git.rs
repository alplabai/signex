//! Project git-commit handlers: which writes ask for a commit, whose turn it
//! is, and what its answer comes to. The commit itself is `git_record.rs`;
//! the rules of the queue are `core/version_queue.rs`.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_commands::admission::Subject;
use signex_i18n::RenderTranslatable;

use super::super::super::*;
use super::git_record::{Turn, commit_task, turn_of};
use crate::app::core::version_queue::{DeferredCommit, Enqueued, OnMerge, QueuedCommit, RepoFile};
use crate::app::state::CommitBytes;

/// A commit of one file asked for by the write that just ended. The paths
/// are absolute.
pub(crate) struct CommitRequest<'a> {
    pub file: &'a Path,
    pub message: &'a str,
    pub on_merge: OnMerge,
    /// The path the file moved from, which the same commit removes.
    pub removed: Option<&'a Path>,
    /// The bytes written; `None` commits the file as it is when the commit
    /// runs.
    pub content: Option<CommitBytes>,
    /// Whether the message may carry the agent edit summary.
    pub may_summarise: bool,
    /// Who asked for the write; `None`: the window's person.
    pub asked_by: Option<Subject>,
}

impl<'a> CommitRequest<'a> {
    /// The commit of a write by `asked_by` that kept no copy of its bytes.
    pub(crate) fn of_write(file: &'a Path, message: &'a str, asked_by: Option<Subject>) -> Self {
        Self {
            file,
            message,
            on_merge: OnMerge::Relabel,
            removed: None,
            content: None,
            may_summarise: true,
            asked_by,
        }
    }

    /// The commit of `content`, for whoever asked for its write.
    fn of_bytes(file: &'a Path, message: &'a str, content: CommitBytes) -> Self {
        Self {
            asked_by: content.asked_by.clone(),
            content: Some(content),
            ..Self::of_write(file, message, None)
        }
    }
}

impl Signex {
    /// Commit a saved file to the owning project's local Git repository when
    /// its `enable_git` is on, for the window's person. Best effort: the save
    /// stands whether or not git captures it, and a commit that is not made
    /// is said in Messages.
    pub fn commit_save_to_project_git(&mut self, file_path: &Path, default_message: &str) {
        commit_save_to_project_git(self, file_path, default_message)
    }

    /// Like [`Self::commit_save_to_project_git`], but the commit records
    /// exactly `content`: the bytes a save wrote or a restore read back. A
    /// later write to the file (an external editor, a History restore) then
    /// cannot change what the commit says it saved.
    pub fn commit_bytes_to_project_git(
        &mut self,
        file_path: &Path,
        default_message: &str,
        content: CommitBytes,
    ) {
        commit_bytes_to_project_git(self, file_path, default_message, content)
    }

    /// Queue one commit that records `old_path` moving to `new_path`: the
    /// old path is removed and the new one added in the same commit, so
    /// the history shows a rename and `git status` has no stray deletion
    /// (#1219). Both paths are absolute and lie under the owning project's
    /// directory (as it is named now).
    pub fn commit_project_rename_to_git(
        &mut self,
        old_path: &Path,
        new_path: &Path,
        message: &str,
    ) {
        commit_project_rename_to_git(self, old_path, new_path, message)
    }

    /// Queue the commit of a History restore. It never carries the agent edit
    /// summary: it records an old revision, not what an agent did since the
    /// last commit (docs/AGENT_JOURNALS.md, "Commit message summary").
    pub fn commit_restore_to_project_git(
        &mut self,
        file_path: &Path,
        message: &str,
        content: Option<CommitBytes>,
    ) {
        commit_restore_to_project_git(self, file_path, message, content)
    }

    pub(crate) fn queue_project_git_commit(&mut self, request: CommitRequest<'_>) {
        queue_project_git_commit(self, request)
    }

    /// The deepest open project that owns `path`, when it is git-enabled: the
    /// one a commit of `path` is queued under. A History restore's guard
    /// resolves the file through here too, so both name the same repo and key.
    pub(crate) fn git_project_for(&self, path: &Path) -> Option<&LoadedProject> {
        git_project_for(self, path)
    }

    /// `path` relative to `project`'s folder, matched under the project's
    /// case folding; `None` when the folder does not hold it.
    pub(crate) fn path_in_project(project: &LoadedProject, path: &Path) -> Option<PathBuf> {
        path_in_project(project, path)
    }

    /// Start the queued commits whose turn it is, each admitted now, and let
    /// go of the closed projects' folders no commit or run holds any more.
    /// Runs at the end of every update, so a commit queued beside a bind
    /// (a folder rename) sees that bind running and waits for it.
    pub(crate) fn drain_pending_git_commits(&mut self) -> Task<Message> {
        drain_pending_git_commits(self)
    }

    /// The commit of `rel_path` in `project_root` ended with `result`: say
    /// it, and start the repository's next one.
    pub(crate) fn handle_project_git_commit_done(
        &mut self,
        project_root: PathBuf,
        rel_path: PathBuf,
        result: Result<Option<String>, GitCommitFailure>,
    ) -> Task<Message> {
        handle_project_git_commit_done(self, project_root, rel_path, result)
    }

    /// Auto-commit was refused for a save. Every refusal is logged; the
    /// notice card is raised once per project until a commit succeeds or the
    /// project closes (#1205).
    fn report_git_paused(&mut self, project_root: &Path, rel_path: &Path, reason: &str) {
        report_git_paused(self, project_root, rel_path, reason)
    }
}

fn commit_save_to_project_git(app: &mut Signex, file: &Path, message: &str) {
    app.queue_project_git_commit(CommitRequest::of_write(file, message, None));
}

fn commit_bytes_to_project_git(app: &mut Signex, file: &Path, message: &str, content: CommitBytes) {
    app.queue_project_git_commit(CommitRequest::of_bytes(file, message, content));
}

fn commit_project_rename_to_git(app: &mut Signex, from: &Path, to: &Path, message: &str) {
    app.queue_project_git_commit(CommitRequest {
        removed: Some(from),
        ..CommitRequest::of_write(to, message, None)
    });
}

fn commit_restore_to_project_git(
    app: &mut Signex,
    file: &Path,
    message: &str,
    content: Option<CommitBytes>,
) {
    let asked_by = content.as_ref().and_then(|c| c.asked_by.clone());
    app.queue_project_git_commit(CommitRequest {
        content,
        may_summarise: false,
        ..CommitRequest::of_write(file, message, asked_by)
    });
}

fn queue_project_git_commit(app: &mut Signex, request: CommitRequest<'_>) {
    let Some(project) = app.git_project_for(request.file) else {
        return;
    };
    // A host without a recorder keeps no history: where a repository is (a
    // `gitdir:` file, a link, config includes) is the project folder's say,
    // not the caller's.
    if !(app.effect_ports.as_ref()).is_some_and(|ports| ports.records_versions()) {
        crate::diagnostics::log_info(format!(
            "[git] commit skipped in a headless run: {}",
            super::save::file_label(request.file)
        ));
        return;
    }
    // While the folder moves, `data.dir` still names the old folder, where a
    // commit could start a fresh repository: it is queued once the move has
    // finished.
    let id = project.id;
    if app.document_state.project_folder_renames.contains(&id) {
        app.document_state.defer_version(deferred(id, request));
        return;
    }
    let sequence = request.content.as_ref().map_or(0, |c| c.sequence);
    let on_merge = request.on_merge;
    let Some(commit) = queued(project, request) else {
        return;
    };
    let label = super::save::file_label(&commit.file.path);
    if app.document_state.queue_version(commit, sequence, on_merge) == Enqueued::Outdated {
        crate::diagnostics::log_info(format!(
            "[git] skipped committing an older save of {label}: a newer save is already recorded"
        ));
    }
}

fn deferred(project: ProjectId, request: CommitRequest<'_>) -> DeferredCommit {
    DeferredCommit {
        project,
        file: request.file.to_path_buf(),
        removed: request.removed.map(Path::to_path_buf),
        message: request.message.to_string(),
        on_merge: request.on_merge,
        may_summarise: request.may_summarise,
        asked_by: request.asked_by,
    }
}

/// `request` as the queue keeps it; `None` when `project`'s folder does not
/// hold the file.
fn queued(project: &LoadedProject, request: CommitRequest<'_>) -> Option<QueuedCommit> {
    Some(QueuedCommit {
        project: project.id,
        file: RepoFile {
            root: PathBuf::from(&project.data.dir),
            path: path_in_project(project, request.file)?,
        },
        removed: (request.removed).and_then(|from| path_in_project(project, from)),
        message: request.message.to_string(),
        content: request.content.map(|content| content.bytes),
        with_summary: request.may_summarise && project.data.agent_journal.summarise_in_commit,
        asked_by: request.asked_by,
        admitted_at_close: None,
    })
}

fn git_project_for<'app>(app: &'app Signex, path: &Path) -> Option<&'app LoadedProject> {
    app.document_state
        .project_owning(path)
        .filter(|p| p.data.enable_git)
}

fn path_in_project(project: &LoadedProject, path: &Path) -> Option<PathBuf> {
    let root = Path::new(&project.data.dir);
    crate::app::state::scope::path_is_under(path, root, project.case_fold)
        .then(|| crate::app::state::scope::rebase_under(path, root, Path::new("")))
}

fn drain_pending_git_commits(app: &mut Signex) -> Task<Message> {
    app.forget_unused_closing_reads();
    if app.document_state.version_queue.queued().is_empty() {
        return Task::batch([app.hold_quit_for_commits(), app.release_closed_folders()]);
    }
    let mut tasks = Vec::new();
    // A refused commit frees its repository at once, so the next one's turn
    // comes in the same pass.
    loop {
        let mut was_refused = false;
        for (commit, turn) in start_commits(app) {
            match turn {
                Turn::Runs(run) => tasks.push(commit_task(commit, *run)),
                Turn::Refused(why) => {
                    refuse_commit(app, &commit.file, &why);
                    was_refused = true;
                }
            }
        }
        if !was_refused {
            break;
        }
    }
    tasks.push(app.hold_quit_for_commits());
    tasks.push(app.release_closed_folders());
    Task::batch(tasks)
}

/// Take out the commits whose turn it is, each with what it runs under.
fn start_commits(app: &mut Signex) -> Vec<(QueuedCommit, Turn)> {
    let mut queue = app.document_state.lend_version_queue();
    let started = queue.start(|commit| turn_of(app, commit));
    app.document_state.return_version_queue(queue);
    started
}

/// The commit of `file`, whose turn came, is not made.
fn refuse_commit(app: &mut Signex, file: &RepoFile, why: &str) {
    app.document_state.version_ended(&file.root);
    say_not_committed(file, why);
}

/// The commit of `file` is not made: the file stands as it was written, and
/// Messages says why, whole however long the folder's path is.
pub(crate) fn say_not_committed(file: &RepoFile, why: &str) {
    crate::diagnostics::log_worded_warning(format!(
        "[git] {} in {} was not committed: {why}",
        file.path.display(),
        file.root.display()
    ));
}

fn handle_project_git_commit_done(
    app: &mut Signex,
    project_root: PathBuf,
    rel_path: PathBuf,
    result: Result<Option<String>, GitCommitFailure>,
) -> Task<Message> {
    app.document_state.version_ended(&project_root);
    // A commit that worked means the folder is fine now: a later refusal
    // is news again.
    if result.is_ok() {
        app.document_state.forget_version_pause(&project_root);
    }
    let reload = if matches!(result, Ok(Some(_))) {
        app.reload_history_if_showing(&project_root.join(&rel_path))
    } else {
        Task::none()
    };
    match result {
        Ok(Some(oid)) => crate::diagnostics::log_info(format!(
            "[git] committed {} in {} ({})",
            rel_path.display(),
            project_root.display(),
            oid
        )),
        Ok(None) => crate::diagnostics::log_info(format!(
            "[git] {} unchanged in {}; nothing to commit",
            rel_path.display(),
            project_root.display(),
        )),
        Err(GitCommitFailure::Refused(reason)) => {
            app.report_git_paused(&project_root, &rel_path, &reason);
        }
        Err(GitCommitFailure::Failed(e)) => {
            crate::diagnostics::log_warning(format!("[git] {e}"));
        }
    }
    Task::batch([reload, app.drain_pending_git_commits()])
}

fn report_git_paused(app: &mut Signex, project_root: &Path, rel_path: &Path, reason: &str) {
    crate::diagnostics::log_info(format!(
        "[git] {} in {} was not committed: {reason}",
        rel_path.display(),
        project_root.display()
    ));
    if !app.document_state.pause_versions(project_root) {
        return;
    }
    let message = signex_i18n::Translatable::new(signex_i18n::ids::NOTICE_VCS_PAUSED)
        .arg("path", project_root.display().to_string())
        .arg("reason", reason);
    crate::diagnostics::log_warning(format!("[git] {}", message.render_en_us()));
    app.document_view.error_notice = Some(crate::app::state::ErrorNotice::version_control_paused(
        message,
    ));
}
