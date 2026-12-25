//! The commits queued while their project's folder is being bound (a rename
//! or an open whose bind still runs) wait for its answer. A close and the
//! quit wait for it with them, within the time they already give the
//! journal; what still waits then is refused, said in Messages, and its file
//! stays as it was saved. Decision: docs/DECISIONS.md, "Commits waiting for
//! a project's folder".

use std::collections::{HashMap, HashSet};

use iced::Task;
use signex_io::StoreKey;

use super::agent::journal::queue::BindHold;
use super::contracts::CommitWaitMsg;
use super::handlers::document_files::admit_commit;
use super::root_binding::folder_key;
use super::state::ProjectId;
use super::{Message, ProjectMsg, Signex};

/// What waits for a bind on behalf of commits.
#[derive(Default)]
pub(crate) struct CommitWaits {
    /// Per project with commits waiting: what makes the quit wait for them,
    /// as it does for journal lines.
    quit_holds: HashMap<ProjectId, BindHold>,
    /// The closed projects whose release waits for their bind's answer.
    closing: HashMap<ProjectId, ClosingBind>,
    /// The quit's time ended: no commit waits any more.
    is_over: bool,
}

/// A closed project whose bind had not answered.
struct ClosingBind {
    /// The folder its commits are in, which its bind must be of.
    folder: StoreKey,
    /// The bind answered, or its time ran out.
    is_answered: bool,
    /// The close's journal lines were written, which the release also waits
    /// for.
    is_flushed: bool,
}

impl CommitWaits {
    /// The folder of the closed `project` whose bind is still waited for.
    pub(crate) fn closing_folder(&self, project: ProjectId) -> Option<&StoreKey> {
        self.closing.get(&project).map(|closing| &closing.folder)
    }
}

impl Signex {
    /// Whether the commits of `project` wait for the answer of its bind.
    pub(crate) fn commit_waits_for_bind(&self, project: ProjectId) -> bool {
        commit_waits_for_bind(self, project)
    }

    /// Have the quit wait for exactly the projects with commits waiting now.
    pub(crate) fn hold_quit_for_commits(&mut self) {
        hold_quit_for_commits(self)
    }

    /// The folder whose bind the close of `project` waits for: that of its
    /// queued commits, while a bind of it runs. `None` for a project still
    /// open (a refused rebind releases its old folder at once).
    pub(crate) fn bind_awaited_at_close(&self, project: ProjectId) -> Option<StoreKey> {
        bind_awaited_at_close(self, project)
    }

    /// Hold the release of the closed `project` until its bind of `folder`
    /// answered and `flush`, the close's journal lines, was written, at most
    /// as long as the close waits for the journal: the task to run now.
    pub(crate) fn hold_close_for_bind(
        &mut self,
        project: ProjectId,
        folder: StoreKey,
        flush: Option<Task<Message>>,
    ) -> Task<Message> {
        hold_close_for_bind(self, project, folder, flush)
    }

    /// The bind of `project` answered; go on with its close if that waited.
    pub(crate) fn close_bind_answered(&mut self, project: ProjectId) -> Task<Message> {
        close_bind_answered(self, project)
    }

    pub(crate) fn handle_commit_wait(&mut self, wait: CommitWaitMsg) -> Task<Message> {
        handle_commit_wait(self, wait)
    }

    /// `project` closes and its folder is still bound: admit its queued
    /// commits now, before the bind is let go.
    pub(crate) fn admit_closing_commits(&mut self, project: ProjectId) {
        admit_closing_commits(self, project)
    }
}

/// `wait` as the message the update loop takes.
pub(crate) fn commit_wait(wait: CommitWaitMsg) -> Message {
    Message::Project(ProjectMsg::CommitWait(wait))
}

fn commit_waits_for_bind(app: &Signex, project: ProjectId) -> bool {
    let waits = &app.agent.commit_waits;
    !waits.is_over
        && (waits.closing.contains_key(&project)
            || app.agent.journal_binds_running.contains(&project))
}

fn close_bind_answered(app: &mut Signex, project: ProjectId) -> Task<Message> {
    close_step(app, project, |closing| closing.is_answered = true)
}

fn handle_commit_wait(app: &mut Signex, wait: CommitWaitMsg) -> Task<Message> {
    match wait {
        CommitWaitMsg::CloseFlushed(project) => {
            close_step(app, project, |closing| closing.is_flushed = true)
        }
        CommitWaitMsg::CloseTimedOut(project) => close_bind_answered(app, project),
        CommitWaitMsg::QuitOver => {
            app.agent.commit_waits.is_over = true;
            Task::none()
        }
    }
}

fn admit_closing_commits(app: &mut Signex, project: ProjectId) {
    let window = app.window_subject();
    app.document_state
        .admit_closing_versions(project, |admission, commit| {
            admit_commit(admission, &window, commit)
        });
}

fn hold_quit_for_commits(app: &mut Signex) {
    let waiting: HashSet<ProjectId> = (app.document_state.version_queue.queued().iter())
        .map(|commit| commit.project)
        .filter(|project| app.commit_waits_for_bind(*project))
        .collect();
    let agent = &mut app.agent;
    let holds = &mut agent.commit_waits.quit_holds;
    holds.retain(|project, _| waiting.contains(project));
    for project in waiting {
        holds
            .entry(project)
            .or_insert_with(|| agent.journal.hold_for_bind(project));
    }
}

fn bind_awaited_at_close(app: &Signex, project: ProjectId) -> Option<StoreKey> {
    let documents = &app.document_state;
    if documents.projects.iter().any(|open| open.id == project)
        || !app.commit_waits_for_bind(project)
    {
        return None;
    }
    (documents.version_queue.queued().iter())
        .find(|commit| commit.project == project)
        .and_then(|commit| folder_key(&commit.file.root))
}

fn hold_close_for_bind(
    app: &mut Signex,
    project: ProjectId,
    folder: StoreKey,
    flush: Option<Task<Message>>,
) -> Task<Message> {
    let closing = ClosingBind {
        folder,
        is_answered: false,
        is_flushed: flush.is_none(),
    };
    app.agent.commit_waits.closing.insert(project, closing);
    let timer = Task::perform(
        crate::io_ports::sleep(app.agent.close_journal_wait),
        move |()| commit_wait(CommitWaitMsg::CloseTimedOut(project)),
    );
    let flush = flush.map(|flush| {
        flush.chain(Task::done(commit_wait(CommitWaitMsg::CloseFlushed(
            project,
        ))))
    });
    Task::batch([timer].into_iter().chain(flush))
}

/// Note a step of the close of `project` that waits for its bind, and end
/// that close once nothing is waited for.
fn close_step(
    app: &mut Signex,
    project: ProjectId,
    step: impl FnOnce(&mut ClosingBind),
) -> Task<Message> {
    let closing = &mut app.agent.commit_waits.closing;
    let Some(waiting) = closing.get_mut(&project) else {
        return Task::none();
    };
    step(waiting);
    if !(waiting.is_answered && waiting.is_flushed) {
        return Task::none();
    }
    closing.remove(&project);
    app.close_bound_root(project, None)
        .unwrap_or_else(Task::none)
}
