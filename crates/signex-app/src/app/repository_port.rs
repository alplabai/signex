//! One git write a person starts (setup, author, branch, tag, switch)
//! through the `VersionRecorder` port: admitted on the update thread for
//! whoever caused it, made on a worker. Only the person in the window is
//! admitted, with or without a bound folder (ADR-0006, port table).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_io::StoreKey;
use signex_types::lexical_path::lexically_normalize;
use signex_vcs::change::{
    BranchAnswer, BranchQuery, BranchRead, BranchSwitch, BranchTarget, Change, NotChanged,
    RepositoryChange, SwitchRefusal,
};

use super::Signex;
use super::core::ports::admission::Admitted;
use super::core::ports::effect::{Effect, EffectResult, InstalledPorts, NotPerformed, Performer};
use super::picked_file::ports_of;
use super::root_binding::{folder_key, run_effect};
use super::store_failure::{OVERDUE, failure_text};

/// What a write's effects may reach, for a refused reference.
const REACH: &str = "the repository's folder";
const UNNAMED: &str = "the repository could not be changed";

/// An admitted write to one repository, handed to its job.
pub(super) struct RepositoryWrite {
    ports: Arc<InstalledPorts>,
    admitted: Admitted,
    folder: StoreKey,
}

/// A write to the repository at `folder` for whoever caused it, or why it
/// is not made.
pub(super) fn write_to(app: &Signex, folder: &Path) -> Result<RepositoryWrite, String> {
    let folder = folder_key(&lexically_normalize(folder))
        .ok_or_else(|| "this platform cannot name the repository's folder".to_string())?;
    let admission = &app.document_state.admission;
    let admitted = admission
        .admit_repository_write(&app.command_subject(), folder.clone())
        .map_err(|refused| refused.to_string())?;
    let ports = ports_of(app).ok_or_else(|| "no ports are installed".to_string())?;
    Ok(RepositoryWrite {
        ports,
        admitted,
        folder,
    })
}

impl RepositoryWrite {
    /// Make `change`: the inner error says why it was not made, the outer
    /// one that the worker making it stopped.
    pub(super) async fn change(self, change: Change) -> Result<Result<(), String>, String> {
        let folder = self.folder;
        let effect = Effect::ChangeRepository(RepositoryChange { folder, change });
        let issued = match effect.issue(&self.admitted) {
            Ok(issued) => issued,
            Err(refused) => return Ok(Err(refused.to_string())),
        };
        Ok(match run_effect(Some(self.ports), issued).await? {
            EffectResult::RepositoryChanged(done) => done.map_err(not_changed),
            other => Err(other_answer(&other)),
        })
    }

    /// The paths, relative to the repository, a switch to `target` would
    /// change.
    pub(super) async fn changed_paths(
        self,
        target: BranchTarget,
    ) -> Result<Vec<PathBuf>, SwitchRefusal> {
        let read = BranchRead {
            repository: self.folder,
            target,
            query: BranchQuery::ChangedPaths,
        };
        let issued = Effect::ReadBranch(read)
            .issue(&self.admitted)
            .map_err(|refused| SwitchRefusal::Failed(refused.to_string()))?;
        match run_effect(Some(self.ports), issued).await {
            Ok(EffectResult::BranchRead(answer)) => paths_of(answer?),
            Ok(other) => Err(SwitchRefusal::Failed(other_answer(&other))),
            Err(why) => Err(SwitchRefusal::Failed(why)),
        }
    }

    /// Run `job` over the branch `target`. Blocks, so a job calls it.
    pub(super) fn over_branch<T>(
        self,
        target: BranchTarget,
        job: impl FnOnce(&OverBranch<'_>) -> T,
    ) -> T {
        let repository = self.folder;
        Performer::within(&self.ports, self.admitted, |performer| {
            job(&OverBranch {
                performer,
                repository,
                target,
            })
        })
    }
}

/// What a switch to one branch reads, and the switch.
pub(super) struct OverBranch<'a> {
    performer: &'a Performer<'a>,
    repository: StoreKey,
    target: BranchTarget,
}

impl OverBranch<'_> {
    /// The paths, relative to the repository, the switch would change.
    pub(super) fn changed_paths(&self) -> Result<Vec<PathBuf>, SwitchRefusal> {
        paths_of(self.read(BranchQuery::ChangedPaths)?)
    }

    /// What the branch holds at `path`; `None` when it lacks it.
    pub(super) fn file(&self, path: &Path) -> Result<Option<Vec<u8>>, SwitchRefusal> {
        match self.read(BranchQuery::File(path.to_path_buf()))? {
            BranchAnswer::File(bytes) => Ok(bytes),
            BranchAnswer::ChangedPaths(_) => Err(unexpected()),
        }
    }

    fn read(&self, query: BranchQuery) -> Result<BranchAnswer, SwitchRefusal> {
        let read = BranchRead {
            repository: self.repository.clone(),
            target: self.target.clone(),
            query,
        };
        match self.performer.perform(Effect::ReadBranch(read)) {
            Ok(EffectResult::BranchRead(answer)) => answer,
            answer => Err(SwitchRefusal::Failed(unanswered(answer))),
        }
    }

    /// Switch the files and the checked out branch; the local branch now
    /// checked out. A switch that would change one of `held` is refused.
    pub(super) fn switch_branch(&self, held: Vec<PathBuf>) -> Result<String, SwitchRefusal> {
        let switch = BranchSwitch {
            repository: self.repository.clone(),
            target: self.target.clone(),
            held,
        };
        match self.performer.perform(Effect::SwitchBranch(switch)) {
            Ok(EffectResult::BranchSwitched(done)) => done,
            answer => Err(SwitchRefusal::Failed(unanswered(answer))),
        }
    }
}

fn not_changed(not: NotChanged) -> String {
    match not {
        NotChanged::Failed(why) => why,
        NotChanged::Store(failure) => failure_text(&failure, REACH, UNNAMED),
    }
}

/// Make `change` with `write`, or say why it was not made.
pub(super) async fn make_change(
    write: Result<RepositoryWrite, String>,
    change: Change,
) -> Result<(), String> {
    write?.change(change).await?
}

fn paths_of(answer: BranchAnswer) -> Result<Vec<PathBuf>, SwitchRefusal> {
    match answer {
        BranchAnswer::ChangedPaths(paths) => Ok(paths),
        BranchAnswer::File(_) => Err(unexpected()),
    }
}

/// What an answer of another kind than the asked one says.
fn other_answer(answer: &EffectResult) -> String {
    match answer {
        EffectResult::Unsupported(_) => "no version control is installed".into(),
        _ => "version control answered something else".into(),
    }
}

/// Why no answer of the asked kind came.
fn unanswered(answer: Result<EffectResult, NotPerformed>) -> String {
    match answer {
        Ok(other) => other_answer(&other),
        Err(NotPerformed::Refused(refused)) => refused.to_string(),
        Err(NotPerformed::Lost) => "version control lost the request".into(),
        Err(NotPerformed::Overdue) => OVERDUE.into(),
    }
}

fn unexpected() -> SwitchRefusal {
    SwitchRefusal::Failed("version control answered something else".into())
}
