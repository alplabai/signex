//! Project git-commit handlers. Split from `handlers/document_files.rs`.

use anyhow::Result;
use signex_i18n::RenderTranslatable;

use super::super::super::*;

impl Signex {
    /// v0.22 Phase 8.4 — auto-commit a saved file into the owning
    /// project's local Git repo when `enable_git` is on.
    ///
    /// Walks `document_state.projects` looking for the project whose
    /// `data.dir` is a prefix of `file_path`. If found AND
    /// `data.enable_git == true`, opens
    /// [`signex_library::adapters::local_git::project::LocalGitProjectAdapter`] and runs `commit_path`.
    ///
    /// Failure is best-effort: logged + surfaced as a non-modal
    /// status warning, never blocks the save. The user's data is on
    /// disk regardless of whether git captures it.
    ///
    /// v0.23 — Async pipeline. The save-handler synchronously
    /// resolves the owning project + relative path (cheap — just
    /// walks `DocumentState.projects`), then pushes a
    /// [`crate::app::state::PendingGitCommit`] onto
    /// `pending_git_commits` and adds the pair to
    /// `inflight_git_commits` so the status bar's "Saving…" pill
    /// shows immediately. The actual `git2` work runs in
    /// `finish_update`'s [`Self::drain_pending_git_commits`] which
    /// emits one `Task::perform` per queued commit. Result lands as
    /// `Message::Project(ProjectMsg::GitCommitDone)`; the handler clears
    /// the inflight entry.
    pub fn commit_save_to_project_git(
        &mut self,
        file_path: &std::path::Path,
        default_message: &str,
    ) {
        commit_save_to_project_git(self, file_path, default_message)
    }

    /// Like [`Self::commit_save_to_project_git`], but the commit records
    /// exactly `content`: the bytes a save wrote or a restore read back. A
    /// later write to the file (an external editor, a History restore) then
    /// cannot change what the commit says it saved.
    pub fn commit_bytes_to_project_git(
        &mut self,
        file_path: &std::path::Path,
        default_message: &str,
        content: crate::app::state::CommitBytes,
    ) {
        commit_bytes_to_project_git(self, file_path, default_message, content)
    }

    /// Queue one commit that records `old_path` moving to `new_path`: the
    /// old path is removed and the new one added in the same commit, so
    /// the history shows a rename and `git status` has no stray deletion
    /// (#1219). Both paths are absolute and lie under the owning project's
    /// directory (as it is named now). Shares the in-flight tracking and
    /// per-repo ordering of every other project commit.
    pub fn commit_project_rename_to_git(
        &mut self,
        old_path: &std::path::Path,
        new_path: &std::path::Path,
        message: &str,
    ) {
        commit_project_rename_to_git(self, old_path, new_path, message)
    }

    /// Queue the commit of a History restore. It never carries the agent edit
    /// summary: it records an old revision, not what an agent did since the
    /// last commit (docs/AGENT_JOURNALS.md, "Commit message summary").
    pub fn commit_restore_to_project_git(
        &mut self,
        file_path: &std::path::Path,
        message: &str,
        content: Option<crate::app::state::CommitBytes>,
    ) {
        commit_restore_to_project_git(self, file_path, message, content)
    }

    /// Like [`Self::commit_save_to_project_git`], but never replaces the
    /// message of a commit of this file that is already pending: it (a
    /// History "Restore X") is not this save's to replace. A commit of this
    /// file that is already running does not hide this one; it is queued
    /// behind it.
    pub fn commit_save_to_project_git_if_unqueued(
        &mut self,
        file_path: &std::path::Path,
        default_message: &str,
    ) {
        commit_save_to_project_git_if_unqueued(self, file_path, default_message)
    }

    pub(crate) fn queue_project_git_commit(
        &mut self,
        file_path: &std::path::Path,
        default_message: &str,
        replace_message: bool,
        removed_path: Option<&std::path::Path>,
        content: Option<crate::app::state::CommitBytes>,
        with_summary: bool,
    ) {
        queue_project_git_commit(
            self,
            file_path,
            default_message,
            replace_message,
            removed_path,
            content,
            with_summary,
        )
    }

    /// The deepest open project that owns `path`, when it is git-enabled: the
    /// one a commit of `path` is queued under. A History restore's guard
    /// resolves the file through here too, so both name the same repo and key.
    pub(crate) fn git_project_for(
        &self,
        path: &std::path::Path,
    ) -> Option<&crate::app::LoadedProject> {
        git_project_for(self, path)
    }

    /// `path` relative to `project`'s folder, matched under the project's
    /// case folding; `None` when the folder does not hold it.
    pub(crate) fn path_in_project(
        project: &crate::app::LoadedProject,
        path: &std::path::Path,
    ) -> Option<std::path::PathBuf> {
        path_in_project(project, path)
    }

    /// v0.23 — Drain the pending-commit queue. Returns a
    /// `Task::batch` of `Task::perform` calls that each open the
    /// project's git adapter and run `commit_path` on a tokio
    /// `spawn_blocking`. Each completion routes through
    /// `Message::Project(ProjectMsg::GitCommitDone)` which clears the
    /// matching `inflight_git_commits` entry. Returns `Task::none()` when the
    /// queue is empty.
    ///
    /// **Ordering:** commits are serialised per repository (#833). Each
    /// task opens its own `LocalGitProjectAdapter`, so the adapter's
    /// mutex never contends across tasks and two concurrent commits
    /// would race on `.git/index.lock`. Instead the dispatcher keeps
    /// at most one commit in flight per repo root
    /// (`active_git_repos`); later commits for that repo stay queued,
    /// in save order, until [`Self::handle_project_git_commit_done`]
    /// releases the repo and drains again. Different repos still run
    /// in parallel.
    pub(crate) fn drain_pending_git_commits(&mut self) -> iced::Task<crate::app::Message> {
        drain_pending_git_commits(self)
    }

    /// v0.23 — Handler for [`ProjectMsg::GitCommitDone`]. Clears
    /// the matching `inflight_git_commits` entry, logs the result, and
    /// releases the repo so its next queued commit (if any) starts —
    /// the returned task.
    pub(crate) fn handle_project_git_commit_done(
        &mut self,
        project_root: std::path::PathBuf,
        rel_path: std::path::PathBuf,
        result: Result<Option<String>, crate::app::GitCommitFailure>,
    ) -> iced::Task<crate::app::Message> {
        handle_project_git_commit_done(self, project_root, rel_path, result)
    }

    /// Auto-commit was refused for a save. Every refusal is logged; the
    /// notice card is raised once per project until a commit succeeds or the
    /// project closes (#1205).
    fn report_git_paused(
        &mut self,
        project_root: &std::path::Path,
        rel_path: &std::path::Path,
        reason: &str,
    ) {
        report_git_paused(self, project_root, rel_path, reason)
    }
}

fn commit_save_to_project_git(
    app: &mut Signex,
    file_path: &std::path::Path,
    default_message: &str,
) {
    app.queue_project_git_commit(file_path, default_message, true, None, None, true);
}

fn commit_bytes_to_project_git(
    app: &mut Signex,
    file_path: &std::path::Path,
    default_message: &str,
    content: crate::app::state::CommitBytes,
) {
    app.queue_project_git_commit(file_path, default_message, true, None, Some(content), true);
}

fn commit_project_rename_to_git(
    app: &mut Signex,
    old_path: &std::path::Path,
    new_path: &std::path::Path,
    message: &str,
) {
    app.queue_project_git_commit(new_path, message, true, Some(old_path), None, true);
}

fn commit_restore_to_project_git(
    app: &mut Signex,
    file_path: &std::path::Path,
    message: &str,
    content: Option<crate::app::state::CommitBytes>,
) {
    app.queue_project_git_commit(file_path, message, true, None, content, false);
}

fn commit_save_to_project_git_if_unqueued(
    app: &mut Signex,
    file_path: &std::path::Path,
    default_message: &str,
) {
    app.queue_project_git_commit(file_path, default_message, false, None, None, true);
}

fn queue_project_git_commit(
    app: &mut Signex,
    file_path: &std::path::Path,
    default_message: &str,
    replace_message: bool,
    removed_path: Option<&std::path::Path>,
    content: Option<crate::app::state::CommitBytes>,
    with_summary: bool,
) {
    let Some(project) = app.git_project_for(file_path) else {
        return;
    };
    if app.ui_state.io.git == crate::io_ports::GitCommits::Skip {
        crate::diagnostics::log_info(format!(
            "[git] commit skipped in a headless run: {}",
            super::save::file_label(file_path)
        ));
        return;
    }
    // While the folder moves, `data.dir` still names the old folder and
    // opening a repository there could `git init` a fresh one. The
    // commit runs once the move has finished.
    if app
        .document_state
        .project_folder_renames
        .contains(&project.id)
    {
        let project = project.id;
        app.document_state
            .deferred_git_commits
            .push(crate::app::state::DeferredGitCommit {
                project,
                file_path: file_path.to_path_buf(),
                message: default_message.to_string(),
                replace_message,
                removed_path: removed_path.map(std::path::Path::to_path_buf),
                with_summary,
            });
        return;
    }
    let project_root = std::path::PathBuf::from(&project.data.dir);
    let summary =
        (with_summary && project.data.agent_journal.summarise_in_commit).then_some(project.id);
    let Some(rel_path) = Signex::path_in_project(project, file_path) else {
        return;
    };
    let removed_rel_path = removed_path.and_then(|p| Signex::path_in_project(project, p));

    // Saves of one file can complete out of order. A commit of an older
    // write than one already queued would record bytes the file no longer
    // holds as the newest version, so it is dropped.
    let key = (project_root.clone(), rel_path.clone());
    let sequence = content.as_ref().map_or(0, |c| c.sequence);
    if sequence != 0 {
        let newest = app
            .document_state
            .git_commit_sequences
            .entry(key.clone())
            .or_insert(0);
        if sequence < *newest {
            crate::diagnostics::log_info(format!(
                "[git] skipped committing an older save of {}: a newer save is already recorded",
                super::save::file_label(&rel_path)
            ));
            return;
        }
        *newest = sequence;
    }
    let asked_by = content.as_ref().and_then(|c| c.asked_by.clone());
    let content_bytes = content.map(|c| c.bytes);

    // A (project_root, rel_path) still queued has not started, so the
    // newest write takes its bytes (even "read the file", or the newer
    // write would never be committed) and, unless the caller must not
    // relabel, its message. The newest queued entry of the file is the
    // one that merges. A commit already running is not touched: this one
    // queues behind it (commits of one repo run in order) and holds its
    // own bytes, so nothing landing after the running commit read the
    // file is left without a version.
    //
    // The exception is a History restore (sequence 0 with bytes) meeting
    // a queued entry that carries bytes: those are a save's snapshot,
    // possibly the user's last saved version, and merging would replace
    // them with the restored revision, leaving that save in neither the
    // file nor git. The restore queues behind it instead.
    let is_restore = sequence == 0 && content_bytes.is_some();
    if let Some(queued) = app
        .document_state
        .pending_git_commits
        .iter_mut()
        .rev()
        .find(|c| c.project_root == project_root && c.rel_path == rel_path)
        .filter(|queued| !(is_restore && queued.content.is_some()))
    {
        if replace_message {
            queued.message = default_message.to_string();
            // The message and its summary go together.
            queued.summary = summary;
            queued.asked_by = asked_by;
        }
        queued.content = content_bytes;
        if removed_rel_path.is_some() {
            queued.removed_rel_path = removed_rel_path;
        }
        if queued.reads_working_file() {
            app.document_state.unbound_git_commits.insert(key);
        }
        return;
    }
    if content_bytes.is_none() || removed_rel_path.is_some() {
        app.document_state.unbound_git_commits.insert(key.clone());
    }
    app.document_state.inflight_git_commits.insert(key);
    app.document_state
        .pending_git_commits
        .push(crate::app::state::PendingGitCommit {
            project_root,
            rel_path,
            removed_rel_path,
            message: default_message.to_string(),
            content: content_bytes,
            summary,
            asked_by,
        });
}

fn git_project_for<'app>(
    app: &'app Signex,
    path: &std::path::Path,
) -> Option<&'app crate::app::LoadedProject> {
    app.document_state
        .project_owning(path)
        .filter(|p| p.data.enable_git)
}

fn path_in_project(
    project: &crate::app::LoadedProject,
    path: &std::path::Path,
) -> Option<std::path::PathBuf> {
    let root = std::path::Path::new(&project.data.dir);
    crate::app::state::scope::path_is_under(path, root, project.case_fold)
        .then(|| crate::app::state::scope::rebase_under(path, root, std::path::Path::new("")))
}

fn drain_pending_git_commits(app: &mut Signex) -> iced::Task<crate::app::Message> {
    app.forget_unused_closing_reads();
    if app.document_state.pending_git_commits.is_empty() {
        return iced::Task::none();
    }
    let queued = std::mem::take(&mut app.document_state.pending_git_commits);
    let mut drained = Vec::new();
    // A repository whose commit waits for its summary's journal keeps its
    // later commits queued too, so they run in order.
    let mut waiting = std::collections::HashSet::new();
    for pending in queued {
        let root = pending.project_root.clone();
        let is_free =
            !waiting.contains(&root) && !app.document_state.active_git_repos.contains(&root);
        // `None` while it waits; else its summary's read, if it has one.
        let started = is_free
            .then(|| match pending.summary {
                Some(project) => {
                    (app.summary_read(project, &root, pending.asked_by.clone())).map(Some)
                }
                None => Some(None),
            })
            .flatten();
        match started {
            Some(summary) => {
                app.document_state.active_git_repos.insert(root);
                drained.push((pending, summary));
            }
            None => {
                waiting.insert(root);
                app.document_state.pending_git_commits.push(pending);
            }
        }
    }
    let tasks: Vec<iced::Task<crate::app::Message>> = drained
            .into_iter()
            .map(|(pending, summary)| {
                let project_root = pending.project_root.clone();
                let rel_path = pending.rel_path.clone();
                let removed_rel_path = pending.removed_rel_path.clone();
                let message = pending.message.clone();
                let content = pending.content.clone();
                let journal = app.agent.journal.mark(&project_root);
                let response_root = project_root.clone();
                let response_rel = rel_path.clone();
                iced::Task::perform(
                    async move {
                        crate::io_ports::worker::run_job(move || {
                            let adapter = signex_library::adapters::local_git_project::LocalGitProjectAdapter::open_or_init(
                                project_root.clone(),
                            )
                            .map_err(|e| match e {
                                signex_library::LibraryError::VersionControlRefused(reason) => {
                                    crate::app::GitCommitFailure::Refused(reason)
                                }
                                e => crate::app::GitCommitFailure::Failed(format!(
                                    "open_or_init({}) failed: {e}",
                                    project_root.display()
                                )),
                            })?;
                            // Agent edits in the body: docs/AGENT_JOURNALS.md, "Commit message summary".
                            let message = match summary {
                                Some(read) => crate::app::agent::journal::summary::message_with_agent_summary(
                                    &project_root,
                                    &rel_path,
                                    &message,
                                    adapter.last_commit_time_for(&rel_path),
                                    &journal,
                                    || read.read(),
                                ),
                                None => message,
                            };
                            let committed = match (&removed_rel_path, &content) {
                                (Some(removed), _) => {
                                    adapter.commit_rename(removed, &rel_path, &message)
                                }
                                (None, Some(bytes)) => {
                                    adapter.commit_path_with_bytes(&rel_path, bytes, &message)
                                }
                                (None, None) => adapter.commit_path(&rel_path, &message),
                            };
                            committed
                                .map(|oid| oid.map(|oid| oid.to_string()))
                                .map_err(|e| {
                                    crate::app::GitCommitFailure::Failed(format!(
                                        "commit_path({}) failed: {e}",
                                        rel_path.display()
                                    ))
                                })
                        })
                        .await
                        .unwrap_or_else(|e| Err(crate::app::GitCommitFailure::Failed(e)))
                    },
                    move |result| {
                        crate::app::Message::Project(crate::app::ProjectMsg::GitCommitDone {
                            project_root: response_root.clone(),
                            rel_path: response_rel.clone(),
                            result,
                        })
                    },
                )
            })
            .collect();
    iced::Task::batch(tasks)
}

fn handle_project_git_commit_done(
    app: &mut Signex,
    project_root: std::path::PathBuf,
    rel_path: std::path::PathBuf,
    result: Result<Option<String>, crate::app::GitCommitFailure>,
) -> iced::Task<crate::app::Message> {
    let key = (project_root.clone(), rel_path.clone());
    app.document_state.inflight_git_commits.remove(&key);
    app.document_state.unbound_git_commits.remove(&key);
    app.document_state.active_git_repos.remove(&project_root);
    // A save that landed while this commit ran is queued behind it and
    // still counts as in flight (and as unbound if it holds no bytes).
    if let Some(queued) = app
        .document_state
        .pending_git_commits
        .iter()
        .find(|c| c.project_root == project_root && c.rel_path == rel_path)
    {
        if queued.reads_working_file() {
            app.document_state.unbound_git_commits.insert(key.clone());
        }
        app.document_state.inflight_git_commits.insert(key);
    }
    // A commit that worked means the folder is fine now: a later refusal
    // is news again.
    if result.is_ok() {
        app.document_state.paused_git_projects.remove(&project_root);
    }
    let reload = if matches!(result, Ok(Some(_))) {
        app.reload_history_if_showing(&project_root.join(&rel_path))
    } else {
        iced::Task::none()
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
        Err(crate::app::GitCommitFailure::Refused(reason)) => {
            app.report_git_paused(&project_root, &rel_path, &reason);
        }
        Err(crate::app::GitCommitFailure::Failed(e)) => {
            crate::diagnostics::log_warning(format!("[git] {e}"));
        }
    }
    iced::Task::batch([reload, app.drain_pending_git_commits()])
}

fn report_git_paused(
    app: &mut Signex,
    project_root: &std::path::Path,
    rel_path: &std::path::Path,
    reason: &str,
) {
    crate::diagnostics::log_info(format!(
        "[git] {} in {} was not committed: {reason}",
        rel_path.display(),
        project_root.display()
    ));
    if !app
        .document_state
        .paused_git_projects
        .insert(project_root.to_path_buf())
    {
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
