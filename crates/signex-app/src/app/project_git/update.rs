//! `update` of the project git slice: reads, the Project tab's branch pick
//! and the author write. Every git call runs on the blocking pool; the
//! switch itself is in `switch`.

use std::path::Path;

use iced::Task;
use signex_library::adapters::local_git::project_repo::{parse_author, write_author};
use signex_library::repo_branches::BranchTarget;
use signex_vcs::repository::RepoFacts;
use signex_vcs::view::{HistoryAnswer, HistoryQuery};

use super::{
    AuthorProblem, ProjectGitMsg, SwitchRequest, SwitchSurface, folder_reached, tell_folder_missing,
};
use crate::app::ProjectSection;
use crate::app::handlers::dock::project_navigation::add_io::on_blocking_pool;
use crate::app::history_port::{HistoryLook, NoLook, look_at, unexpected};
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::io_ports::worker::run_job;

/// Said when the repository went away after the last probe saw it.
const NO_REPOSITORY: &str = "the project folder has no Git repository";

impl Signex {
    pub(crate) fn dispatch_project_git_message(&mut self, msg: ProjectGitMsg) -> Task<Message> {
        dispatch_project_git_message(self, msg)
    }

    /// Start a read of `project_id`'s repository, unless one is running or
    /// the folder has none.
    pub(crate) fn read_project_repo(&mut self, project_id: ProjectId) -> Task<Message> {
        read_project_repo(self, project_id)
    }

    /// The poll tick: read the repositories whose Version control section
    /// is showing, so a commit or an outside branch change appears.
    pub(crate) fn reread_shown_project_repos(&mut self) -> Task<Message> {
        reread_shown_project_repos(self)
    }

    fn install_repo_read(
        &mut self,
        project_id: ProjectId,
        generation: u64,
        result: Result<RepoFacts, String>,
    ) {
        install_repo_read(self, project_id, generation, result)
    }

    fn toggle_branch_switcher(&mut self, project_id: ProjectId) -> Task<Message> {
        toggle_branch_switcher(self, project_id)
    }

    /// A branch row of the Project tab's switcher was pressed.
    fn pick_project_branch(&mut self, project_id: ProjectId, name: String) -> Task<Message> {
        pick_project_branch(self, project_id, name)
    }

    /// Enter in the Author field. Empty removes this repository's own
    /// identity, so git's user-level one applies.
    fn write_project_author(&mut self, project_id: ProjectId) -> Task<Message> {
        write_project_author(self, project_id)
    }

    /// The write landed. The draft is cleared only when it still is the text
    /// that was written: what was typed meanwhile stays (#3743).
    fn finish_author_write(
        &mut self,
        project_id: ProjectId,
        written: String,
        result: Result<(), String>,
    ) -> Task<Message> {
        finish_author_write(self, project_id, written, result)
    }
}

fn dispatch_project_git_message(app: &mut Signex, msg: ProjectGitMsg) -> Task<Message> {
    use ProjectGitMsg as M;
    match msg {
        M::RepoReadRequested { project_id } => app.read_project_repo(project_id),
        M::RepoRead {
            project_id,
            generation,
            result,
        } => {
            app.install_repo_read(project_id, generation, result);
            Task::none()
        }
        M::RepoFolderMissing {
            project_id,
            generation,
            folder,
        } => {
            note_folder_missing(app, project_id, generation, &folder);
            Task::none()
        }
        M::SwitcherToggled { project_id } => app.toggle_branch_switcher(project_id),
        M::BranchPicked { project_id, name } => app.pick_project_branch(project_id, name),
        M::BranchSwitched { project_id, result } => {
            app.finish_branch_switch(SwitchSurface::ProjectTab(project_id), result)
        }
        M::SwitchChecked {
            request,
            pick,
            result,
        } => {
            app.finish_switch_check(*request, pick, result);
            Task::none()
        }
        M::SaveAndSwitchPressed => app.save_then_switch(),
        M::ReopenRefsResolved { done, result } => app.finish_project_reopen(done, result),
        M::AuthorEdited { project_id, text } => {
            if app.document_state.project_by_id(project_id).is_some() {
                let repo = app.ui_state.project_git.repo_mut(project_id);
                repo.author_draft = Some(text);
                repo.author_problem = None;
            }
            Task::none()
        }
        M::AuthorSubmitted { project_id } => app.write_project_author(project_id),
        M::AuthorWritten {
            project_id,
            written,
            result,
        } => app.finish_author_write(project_id, written, result),
    }
}

fn read_project_repo(app: &mut Signex, project_id: ProjectId) -> Task<Message> {
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return Task::none();
    };
    let root = project.dir().to_path_buf();
    // A folder known to be missing is asked about too: the person is told.
    if app.document_state.project_fs.facts.may_enable_git(&root) {
        return Task::none();
    }
    let is_reading = (app.ui_state.project_git.repo(project_id)).is_some_and(|r| r.is_reading);
    if is_reading {
        return Task::none();
    }
    // A command client's visit reads nothing; the person's next poll does.
    let Some(look) = look_at(app, &root) else {
        return Task::none();
    };
    let repo = app.ui_state.project_git.repo_mut(project_id);
    repo.is_reading = true;
    repo.generation += 1;
    let generation = repo.generation;
    let job = run_job(move || read_facts(look));
    Task::perform(job, move |read| {
        let result = match read.unwrap_or_else(|why| Err(NoLook::Failed(why))) {
            Ok(facts) => Ok(facts),
            Err(NoLook::Failed(why)) => Err(why),
            Err(NoLook::FolderMissing) => {
                return Message::from(ProjectGitMsg::RepoFolderMissing {
                    project_id,
                    generation,
                    folder: root.clone(),
                });
            }
        };
        Message::from(ProjectGitMsg::RepoRead {
            project_id,
            generation,
            result,
        })
    })
}

fn read_facts(look: HistoryLook) -> Result<RepoFacts, NoLook> {
    match look.ask(HistoryQuery::Facts)? {
        Some(HistoryAnswer::Facts(facts)) => Ok(facts),
        Some(_) => Err(unexpected()),
        None => Err(NoLook::Failed(NO_REPOSITORY.into())),
    }
}

/// The folder is gone: the section says so from the probe, and what was read
/// before it went stays for when it is back.
fn note_folder_missing(app: &mut Signex, project_id: ProjectId, generation: u64, folder: &Path) {
    if app.document_state.project_by_id(project_id).is_none() {
        app.ui_state.project_git.repos.remove(&project_id);
        return;
    }
    let repo = app.ui_state.project_git.repo_mut(project_id);
    if repo.generation == generation {
        repo.is_reading = false;
        tell_folder_missing(app, folder);
    }
}

fn reread_shown_project_repos(app: &mut Signex) -> Task<Message> {
    let shown: Vec<ProjectId> = app
        .document_view
        .project_tabs
        .iter()
        .filter(|(_, tab)| tab.section == ProjectSection::VersionControl)
        .map(|(id, _)| *id)
        .collect();
    Task::batch(shown.into_iter().map(|id| app.read_project_repo(id)))
}

fn install_repo_read(
    app: &mut Signex,
    project_id: ProjectId,
    generation: u64,
    result: Result<RepoFacts, String>,
) {
    let Some(project) = app.document_state.project_by_id(project_id) else {
        app.ui_state.project_git.repos.remove(&project_id);
        return;
    };
    let folder = project.dir().to_path_buf();
    let repo = app.ui_state.project_git.repo_mut(project_id);
    if repo.generation != generation {
        return;
    }
    repo.is_reading = false;
    match result {
        Ok(facts) => {
            repo.facts = Some(facts);
            repo.read_error = None;
            folder_reached(app, &folder);
        }
        Err(why) => repo.read_error = Some(why),
    }
}

fn toggle_branch_switcher(app: &mut Signex, project_id: ProjectId) -> Task<Message> {
    app.clear_save_offer();
    let git = &mut app.ui_state.project_git;
    if git.is_switcher_open(project_id) {
        git.switcher = None;
        return Task::none();
    }
    git.switcher = Some(project_id);
    git.repo_mut(project_id).block = None;
    app.read_project_repo(project_id)
}

fn pick_project_branch(app: &mut Signex, project_id: ProjectId, name: String) -> Task<Message> {
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return Task::none();
    };
    let root = project.dir().to_path_buf();
    let git = &mut app.ui_state.project_git;
    let repo = git.repo_mut(project_id);
    if repo.switching.is_some() {
        return Task::none();
    }
    let is_current = repo
        .facts
        .as_ref()
        .is_some_and(|facts| facts.branch.as_deref() == Some(name.as_str()));
    if is_current {
        git.switcher = None;
        git.parked = None;
        return Task::none();
    }
    app.request_branch_switch(SwitchRequest {
        surface: SwitchSurface::ProjectTab(project_id),
        root,
        target: BranchTarget::Local(name),
    })
}

fn write_project_author(app: &mut Signex, project_id: ProjectId) -> Task<Message> {
    let Some(project) = app.document_state.project_by_id(project_id) else {
        return Task::none();
    };
    let root = project.dir().to_path_buf();
    let repo = app.ui_state.project_git.repo_mut(project_id);
    let Some(draft) = repo.author_draft.clone() else {
        return Task::none();
    };
    let typed = draft.trim().to_string();
    let author = if typed.is_empty() {
        None
    } else {
        match parse_author(&typed) {
            Some(pair) => Some(pair),
            None => {
                repo.author_problem = Some(AuthorProblem::Unreadable);
                return Task::none();
            }
        }
    };
    repo.author_problem = None;
    Task::perform(
        on_blocking_pool(move || {
            let pair = author.as_ref().map(|(n, e)| (n.as_str(), e.as_str()));
            write_author(&root, pair).map_err(|e| e.to_string())
        }),
        move |result| {
            Message::from(ProjectGitMsg::AuthorWritten {
                project_id,
                written: draft,
                result,
            })
        },
    )
}

fn finish_author_write(
    app: &mut Signex,
    project_id: ProjectId,
    written: String,
    result: Result<(), String>,
) -> Task<Message> {
    if app.document_state.project_by_id(project_id).is_none() {
        app.ui_state.project_git.repos.remove(&project_id);
        return Task::none();
    }
    let repo = app.ui_state.project_git.repo_mut(project_id);
    match result {
        Ok(()) => {
            if repo.author_draft.as_deref() == Some(written.as_str()) {
                repo.author_draft = None;
            }
            repo.author_problem = None;
            app.read_project_repo(project_id)
        }
        Err(why) => {
            repo.author_problem = Some(AuthorProblem::WriteFailed(why));
            Task::none()
        }
    }
}
