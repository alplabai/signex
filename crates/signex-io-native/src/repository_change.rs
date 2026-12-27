//! What a person changes in a repository, made by the library crate's git
//! code: setting one up, its author, a new branch or tag, and the branch
//! switch with its library locks, LFS content and rollback. The folder need
//! not be bound, so it is opened by its path, after the check that the
//! scope's confine holds it; no repository above it is looked for.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use signex_io::{EffectScope, Failure, StoreKey};
use signex_library::adapters::local_git::project_repo::write_author;
use signex_library::repo_branches;
use signex_library::vcs_target_guard::system_version_control_refusal;
use signex_vcs::change::{
    BranchAnswer, BranchQuery, BranchRead, BranchReadOutcome, BranchSwitch, Change, NotChanged,
    RepositoryChange, RepositoryChangeOutcome, SetUp, SwitchOutcome, SwitchRefusal,
};
use signex_vcs::view::Author;

use crate::scoped_fs::path_of;

/// Why a switch in a folder the scope does not reach is not made.
const OUT_OF_REACH: &str = "the repository's folder cannot be reached";

pub(crate) fn change(scope: &EffectScope, asked: &RepositoryChange) -> RepositoryChangeOutcome {
    let folder = folder_in(scope.confine().write(), &asked.folder)?;
    let done = match &asked.change {
        Change::SetUp(set_up) => return start(&folder, set_up),
        Change::SetAuthor(author) => write_author(&folder, author.as_ref().map(pair)),
        Change::CreateBranch { name, at } => {
            repo_branches::create_branch(&folder, name, at.as_deref())
        }
        Change::CreateTag { name, revision } => repo_branches::create_tag(&folder, name, revision),
    };
    done.map_err(|error| NotChanged::Failed(error.to_string()))
}

/// Start the project's repository. A folder that holds other projects or
/// personal files is refused before anything is written (#1205).
fn start(folder: &Path, set_up: &SetUp) -> RepositoryChangeOutcome {
    if let Some(reason) = system_version_control_refusal(folder, set_up.project.as_deref()) {
        return Err(NotChanged::Failed(reason));
    }
    signex_library::enable_project_version_control_as(
        folder,
        set_up.use_lfs,
        true,
        set_up.gitignore.as_deref(),
        set_up.keep_agent_journals,
        &set_up.message,
        set_up.author.as_ref().map(pair),
    )
    .map_err(|error| NotChanged::Failed(error.to_string()))
}

pub(crate) fn switch(scope: &EffectScope, asked: &BranchSwitch) -> SwitchOutcome {
    let root = folder_in(scope.confine().write(), &asked.repository).map_err(out_of_reach)?;
    repo_branches::switch_branch(&root, &asked.target, &asked.held)
}

pub(crate) fn on_branch(scope: &EffectScope, read: &BranchRead) -> BranchReadOutcome {
    let root = folder_in(scope.confine().read(), &read.repository).map_err(out_of_reach)?;
    match &read.query {
        BranchQuery::ChangedPaths => {
            repo_branches::changed_paths(&root, &read.target).map(BranchAnswer::ChangedPaths)
        }
        BranchQuery::File(path) => {
            repo_branches::file_on_branch(&root, &read.target, path).map(BranchAnswer::File)
        }
    }
}

/// The path of `folder`, when it lies within `granted`.
fn folder_in(granted: &BTreeSet<StoreKey>, folder: &StoreKey) -> Result<PathBuf, Failure> {
    if !granted.iter().any(|root| folder.starts_with(root)) {
        return Err(Failure::RefusedReference);
    }
    path_of(folder).ok_or(Failure::UnsupportedKey)
}

fn out_of_reach(_: Failure) -> SwitchRefusal {
    SwitchRefusal::Failed(OUT_OF_REACH.into())
}

fn pair(author: &Author) -> (&str, &str) {
    (&author.name, &author.email)
}
