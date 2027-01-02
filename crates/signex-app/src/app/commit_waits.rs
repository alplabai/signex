//! The commits queued while their project's folder is being bound (a rename
//! or an open whose bind still runs) wait for its answer. A close and the
//! quit wait for it with them, within the time they already give the
//! journal; what still waits then is refused, said in Messages, and its file
//! stays as it was saved. The quit waits as long for every other commit too.
//! Decisions: docs/DECISIONS.md, "Commits waiting for a project's folder" and
//! "Commits waiting at quit".

use std::collections::{HashMap, HashSet};
use std::path::Path;

use iced::Task;
use signex_io::StoreKey;

use super::agent::journal::queue::BindHold;
use super::contracts::CommitWaitMsg;
use super::core::version_queue::RepoFile;
use super::handlers::dock::last_quit_wait::look_once_more;
use super::handlers::document_files::{admit_commit, say_not_committed};
use super::root_binding::folder_key;
use super::state::ProjectId;
use super::{Message, ProjectMsg, Signex};

/// What waits for a bind on behalf of commits.
#[derive(Default)]
pub(crate) struct CommitWaits {
    /// Per project with a commit queued or running, until the last of them
    /// ended: what makes the quit wait for them, as it does for journal
    /// lines.
    quit_holds: HashMap<ProjectId, BindHold>,
    /// The timer of a quit that waits for them before its teardown; dropped,
    /// it stops.
    quit_timer: Option<iced::task::Handle>,
    /// That time ran out: the quit's flush does not wait for them again.
    has_quit_given_up: bool,
    /// The closed projects whose release waits for their bind's answer.
    closing: HashMap<ProjectId, ClosingBind>,
    /// The quit's time ended: no commit waits any more.
    is_over: bool,
    /// The files said to be maybe not committed: the flush after the close
    /// does not say them again.
    named_running: HashSet<RepoFile>,
    /// The projects whose folder still moved when the windows closed, each
    /// with the files named for it: not said again either.
    named_moves: HashMap<ProjectId, Vec<RepoFile>>,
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

    /// A quit is asked for: `false` while an earlier one waits for the
    /// commits. A new one has its own time for them.
    pub(crate) fn begin_quit_request(&mut self) -> bool {
        if self.quit_timer.is_some() {
            return false;
        }
        self.has_quit_given_up = false;
        true
    }

    /// The quit waits for the commits until the timer behind `timer` rings.
    pub(crate) fn start_quit_wait(&mut self, timer: iced::task::Handle) {
        self.quit_timer = Some(timer.abort_on_drop());
    }

    /// Whether the quit under way waited for the commits as long as it may.
    pub(crate) fn quit_gave_up(&self) -> bool {
        self.has_quit_given_up
    }
}

impl Signex {
    /// Whether the commits of `project` wait for the answer of its bind.
    pub(crate) fn commit_waits_for_bind(&self, project: ProjectId) -> bool {
        commit_waits_for_bind(self, project)
    }

    /// Have the quit wait for the projects with commits queued or running,
    /// each until all its commits ended. Once none is left, the task goes on
    /// with a quit that waits for them before its teardown.
    pub(crate) fn hold_quit_for_commits(&mut self) -> Task<Message> {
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
        CommitWaitMsg::QuitCommitsEnded => app.resume_quit_after_wait(),
        CommitWaitMsg::QuitCommitsTimedOut => give_up_on_commits(app),
        CommitWaitMsg::QuitLooksAtExports => app.look_at_exports_again(),
        CommitWaitMsg::QuitWritesEnded => look_once_more(app),
        CommitWaitMsg::QuitOver => end_quit_wait(app),
        CommitWaitMsg::QuitExits => iced::exit(),
    }
}

/// The last step of a quit's flush: exit, once every message the flush sent
/// before it was handled. `iced::exit()` ends the event loop at once and
/// drops the messages still queued, and with them the lines that name what
/// was not written or committed (#4567).
pub(crate) fn exit_after_messages() -> Task<Message> {
    Task::done(commit_wait(CommitWaitMsg::QuitExits))
}

/// The quit waited for the commits as long as it may: it goes on, and its
/// end names those left.
fn give_up_on_commits(app: &mut Signex) -> Task<Message> {
    let waits = &mut app.agent.commit_waits;
    // The last commit ended just before the time did: that goes on with it.
    if waits.quit_timer.take().is_none() {
        return Task::none();
    }
    waits.has_quit_given_up = true;
    waits.quit_holds.clear();
    app.resume_quit_after_wait()
}

/// The app goes now: the commits the quit waited for, and those of a folder
/// still moving, are given up and said, unless [`name_commits_left`] said
/// them before the windows closed.
fn end_quit_wait(app: &mut Signex) -> Task<Message> {
    let started = give_up_queued(app);
    for project in moving_projects(app) {
        say_commits_lost_to_move(
            app,
            project,
            "the app quit while its folder was still moving",
        );
    }
    started
}

/// The quit is final and its windows close next: say which commits it
/// leaves, while Messages can be read. A folder still moving may arrive
/// before the flush ends, so its commits are said as maybe not made and kept,
/// and they may still wait for their bind.
pub(crate) fn name_commits_left(app: &mut Signex) -> Task<Message> {
    let started = give_up_queued(app);
    let moving = moving_projects(app);
    app.agent.commit_waits.is_over = moving.is_empty();
    for project in moving {
        name_commits_behind_move(app, project);
    }
    started
}

fn moving_projects(app: &Signex) -> Vec<ProjectId> {
    (app.document_state.project_folder_renames.iter().copied()).collect()
}

/// No commit waits any more: what waited for a bind is refused by the drain,
/// and the others are said here.
fn give_up_queued(app: &mut Signex) -> Task<Message> {
    app.agent.commit_waits.is_over = true;
    let started = app.drain_pending_git_commits();
    let held: HashSet<ProjectId> = app.document_state.version_queue.projects().collect();
    for project in held {
        for file in app.document_state.take_queued_versions(project) {
            say_not_committed(&file, "the app quit before its turn came");
        }
        if let Some(file) = app.document_state.version_queue.running_of(project)
            && app.agent.commit_waits.named_running.insert(file.clone())
        {
            say_maybe_not_committed("", file, "the app quit while its commit ran");
        }
    }
    started
}

/// Messages says that `what` of `file`, or `file` itself with no `what`, may
/// get no commit.
fn say_maybe_not_committed(what: &str, file: &RepoFile, why: &str) {
    crate::diagnostics::log_worded_warning(format!(
        "[git] {what}{} in {} may not be committed: {why}",
        file.path.display(),
        file.root.display()
    ));
}

/// What waits for the folder of an open project to arrive before it is
/// committed.
struct CommitsBehindMove {
    /// The project file the rename gives a new name.
    renamed: RepoFile,
    /// The files saved meanwhile.
    saved: Vec<RepoFile>,
}

/// `None`: the folder of `project` does not move, or it gets no commits.
fn commits_behind_move(app: &Signex, project: ProjectId) -> Option<CommitsBehindMove> {
    let documents = &app.document_state;
    let records = (app.effect_ports.as_ref()).is_some_and(|ports| ports.records_versions());
    let open = (documents.projects.iter())
        .find(|open| open.id == project && open.data.enable_git)
        .filter(|_| records && documents.project_folder_renames.contains(&project))?;
    let file = |path: &Path| RepoFile {
        root: open.dir().to_path_buf(),
        path: Signex::path_in_project(open, path).unwrap_or_else(|| path.to_path_buf()),
    };
    Some(CommitsBehindMove {
        renamed: file(&open.path),
        saved: (documents.version_queue.deferred_of(project))
            .map(|commit| file(&commit.file))
            .collect(),
    })
}

fn name_commits_behind_move(app: &mut Signex, project: ProjectId) {
    const WHY: &str = "the app quit while its folder was still moving";
    let Some(behind) = commits_behind_move(app, project) else {
        return;
    };
    say_maybe_not_committed("The rename of ", &behind.renamed, WHY);
    for file in &behind.saved {
        say_maybe_not_committed("", file, WHY);
    }
    (app.agent.commit_waits.named_moves).insert(project, behind.saved);
}

/// The open `project` goes away. When its folder is still moving, say that
/// the rename, and what was saved meanwhile, get no commit; what a quit
/// named before its windows closed is not said again.
pub(crate) fn say_commits_lost_to_move(app: &mut Signex, project: ProjectId, why: &str) {
    let Some(CommitsBehindMove { renamed, saved }) = commits_behind_move(app, project) else {
        return;
    };
    app.document_state.take_deferred_versions(project);
    let named = app.agent.commit_waits.named_moves.get(&project);
    if named.is_none() {
        crate::diagnostics::log_worded_warning(format!(
            "[git] The rename of {} in {} was not committed: {why}",
            renamed.path.display(),
            renamed.root.display()
        ));
    }
    for file in saved {
        if named.is_none_or(|named| !named.contains(&file)) {
            say_not_committed(&file, why);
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

fn hold_quit_for_commits(app: &mut Signex) -> Task<Message> {
    let agent = &mut app.agent;
    let queue = &app.document_state.version_queue;
    if queue.projects().next().is_none() {
        agent.commit_waits.quit_holds.clear();
        let waited = agent.commit_waits.quit_timer.take();
        return waited.map_or_else(Task::none, |_| {
            Task::done(commit_wait(CommitWaitMsg::QuitCommitsEnded))
        });
    }
    if agent.commit_waits.has_quit_given_up {
        return Task::none();
    }
    let holds = &mut agent.commit_waits.quit_holds;
    // Until the last one ended: a repository's commits run one at a time.
    holds.retain(|project, _| queue.has_commits_of(*project));
    for project in queue.projects() {
        holds
            .entry(project)
            .or_insert_with(|| agent.journal.hold_for_bind(project));
    }
    Task::none()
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
