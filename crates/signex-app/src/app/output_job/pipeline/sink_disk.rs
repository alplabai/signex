//! A person's package run on the new path (IO grant series S3): every probe,
//! folder and file goes `Effect::issue` → `perform` → `ArtifactSink` through
//! the run's [`Performer`], under the one stamp admission gave the person's
//! `run_output_job` (ADR-0006, "The effect contract (N10)", the temporary
//! deviation). Nothing here touches the file system itself, and nothing is
//! asked of the sink outside the run's write bound (`person_package.rs`):
//! the project folder is never probed, it is known by its bound root key.
//! A place counts only when the sink places it under that very root key:
//! containment is decided on keys, never on a path rebuilt from a key's
//! text, and links at a place are the adapter's confine to refuse.

use std::fmt;
use std::path::{Path, PathBuf};

use signex_i18n::{Translatable, ids};
use signex_io::{ArtifactWrite, Failure, PlaceKind, Placement, StoreKey};

use super::disk::{PackageDisk, io_failed, outside_project, read_failed};
use crate::app::core::ports::effect::{Effect, EffectResult, NotPerformed, Performer};
use crate::app::handlers::menu::export::job_outputs::JobFile;
use crate::app::root_binding::folder_key;
use crate::app::state::untranslated;

/// The sink, reached through one admitted run's performer.
pub(super) struct SinkDisk<'p, 'a> {
    performer: &'p Performer<'a>,
    /// The project folder, and the root key it is bound under.
    project: PathBuf,
    project_key: Option<StoreKey>,
    /// The folder every probe, folder and file of the run lies in.
    bound: PathBuf,
}

impl<'p, 'a> SinkDisk<'p, 'a> {
    pub(super) fn new(performer: &'p Performer<'a>, project: &Path, bound: &Path) -> Self {
        Self {
            performer,
            project: project.to_path_buf(),
            project_key: folder_key(project),
            bound: bound.to_path_buf(),
        }
    }

    /// `Err` unless the run's bound lies under the project folder bound as
    /// a root of its own: a run whose project folder is not bound writes
    /// nothing (Hakan 2026-12-17, round 7: an operation whose root is not
    /// bound yet is refused safely).
    pub(super) fn require_bound(&self) -> Result<(), Translatable> {
        match self.placement(&self.bound) {
            Ok(_) => Ok(()),
            Err(_) => Err(untranslated(format!(
                "the project folder {} is not bound for writing, so nothing was written; open the project again",
                self.project.display()
            ))),
        }
    }

    /// Where `path` really lies and what is there, as the sink's probe says,
    /// only when the sink places it under the project's own root key; a
    /// place outside the run's bound is not asked.
    fn placement(&self, path: &Path) -> Result<Placement, NotPlaced> {
        if !path.starts_with(&self.bound) {
            return Err(NotPlaced::Why(format!(
                "it lies outside {}, the folder this run writes",
                self.bound.display()
            )));
        }
        let key = folder_key(path).ok_or_else(|| NotPlaced::Why(unnamed()))?;
        let placed = match self.performer.perform(Effect::ProbeArtifact(key)) {
            Ok(EffectResult::ArtifactProbed(answer)) => {
                answer.map_err(|f| NotPlaced::Why(failure_text(&f)))?
            }
            other => return Err(NotPlaced::Why(not_done(other))),
        };
        match Some(&placed.root) == self.project_key.as_ref() {
            true => Ok(placed),
            false => Err(NotPlaced::OtherRoot(placed.root)),
        }
    }

    /// Issue a write-side effect; why it did not land.
    fn land(&self, effect: Effect) -> Result<(), String> {
        match self.performer.perform(effect) {
            Ok(EffectResult::ArtifactWritten(answer)) => answer.map_err(|f| failure_text(&f)),
            other => Err(not_done(other)),
        }
    }
}

/// Why the sink's placement of a place does not count.
#[derive(Debug)]
enum NotPlaced {
    /// The sink placed it under a bound root other than the project's.
    OtherRoot(StoreKey),
    /// The run may not ask, or the sink could not name it.
    Why(String),
}

impl fmt::Display for NotPlaced {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OtherRoot(root) => write!(
                f,
                "it lies under {root}, a bound folder other than the project's"
            ),
            Self::Why(why) => f.write_str(why),
        }
    }
}

/// The names of `placed` below the project's root, links followed.
fn below_of(placed: &Placement) -> PathBuf {
    placed
        .below
        .iter()
        .map(|name| String::from_utf8_lossy(name).into_owned())
        .collect()
}

impl PackageDisk for SinkDisk<'_, '_> {
    /// The sink places `path` under the project's own root key, so its names
    /// below that root are the answer; `project` is this run's own.
    fn real_below(&self, path: &Path, project: &Path) -> Option<PathBuf> {
        if project != self.project {
            return None;
        }
        self.placement(path).ok().map(|placed| below_of(&placed))
    }

    fn confined(&self, folder: &Path, project: &Path) -> Result<(), Translatable> {
        match self.real_below(folder, project) {
            Some(_) => Ok(()),
            None => Err(outside_project(folder, project)),
        }
    }

    fn free(&self, candidates: Vec<PathBuf>) -> Option<PathBuf> {
        // As `exists()` answers: a place that cannot be named (a dangling
        // link) counts as free; making the folder there is refused on its own.
        // A place under another root is never free.
        candidates
            .into_iter()
            .find(|candidate| match self.placement(candidate) {
                Ok(placed) => placed.kind == PlaceKind::Nothing,
                Err(NotPlaced::Why(_)) => true,
                Err(NotPlaced::OtherRoot(_)) => false,
            })
    }

    fn real_name(&self, path: &Path) -> Result<Option<PathBuf>, Translatable> {
        match self.placement(path) {
            Ok(placed) if placed.kind == PlaceKind::Nothing => Ok(None),
            Ok(placed) => Ok(Some(self.project.join(below_of(&placed)))),
            Err(why) => Err(read_failed(path, &why)),
        }
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.placement(path)
            .is_ok_and(|placed| placed.kind == PlaceKind::Folder)
    }

    fn make_folders(&self, folder: &Path) -> Result<(), Translatable> {
        let failed = |why: String| io_failed(ids::OUTPUT_JOB_PACKAGE_FOLDER_FAILED, folder, &why);
        let key = folder_key(folder).ok_or_else(|| failed(unnamed()))?;
        self.land(Effect::MakeArtifactFolder(key)).map_err(failed)
    }

    fn write(&self, path: &Path, file: &JobFile) -> Result<(), Translatable> {
        let failed = |why: String| io_failed(ids::OUTPUT_JOB_PACKAGE_WRITE_FAILED, path, &why);
        let key = folder_key(path).ok_or_else(|| failed(unnamed()))?;
        self.land(Effect::WriteArtifact(ArtifactWrite {
            key,
            bytes: file.bytes.clone(),
        }))
        .map_err(failed)
    }
}

#[cfg(test)]
#[path = "sink_disk_tests.rs"]
mod tests;

fn unnamed() -> String {
    "this platform cannot name it".to_string()
}

/// Why the performer did not bring the sink's answer back.
fn not_done(answer: Result<EffectResult, NotPerformed>) -> String {
    match answer {
        Ok(EffectResult::Unsupported(_)) => "no artifact sink is installed".into(),
        Ok(_) => "the sink answered something else".into(),
        Err(NotPerformed::Refused(refused)) => refused.to_string(),
        Err(NotPerformed::Lost) => "the sink lost the request".into(),
        Err(NotPerformed::Overdue) => "the sink did not answer in time".into(),
    }
}

/// Why the sink did not write an output or name its place, in the words of a
/// Messages line.
fn failure_text(failure: &Failure) -> String {
    match failure {
        Failure::NotFound => "it is not there".into(),
        Failure::MissingParentDir => "its folder is not there".into(),
        Failure::PermissionNeeded(cause) => format!("permission is needed ({cause})"),
        Failure::ReadOnly(cause) => format!("it is read-only ({cause})"),
        Failure::UnsupportedKey => unnamed(),
        Failure::RefusedReference => {
            "it lies outside the project folders this run may write (refused reference)".into()
        }
        Failure::LinkAtName => {
            "a link sits at its name, so the output was not written there and the file the link leads to is untouched".into()
        }
        Failure::TimedOut => "the sink did not answer in time".into(),
        Failure::Io(cause) => cause.clone(),
        other => format!("{other:?}"),
    }
}
