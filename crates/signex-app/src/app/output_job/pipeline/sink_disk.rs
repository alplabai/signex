//! The disk a package is written through (IO grant series S3): every probe,
//! folder and file goes `Effect::issue` → `perform` → `ArtifactSink` through
//! the run's [`Performer`], under the one stamp admission gave the run's
//! `run_output_job` (ADR-0006, "The effect contract (N10)", the temporary
//! deviation). Nothing here touches the file system itself, and nothing is
//! asked of the sink outside the run's write bound (`package_work.rs`):
//! the project folder is never probed, it is known by its bound root key.
//! A place counts only when the sink places it under that very root key,
//! and, links followed, inside where the run's folder really lies:
//! containment is decided on the names the sink answers below that root,
//! never on a path rebuilt from a key's text, and a link at an output's
//! name is refused before anything is written.

use std::fmt;
use std::path::{Path, PathBuf};

use signex_i18n::{Translatable, ids};
use signex_io::{ArtifactWrite, Failure, PlaceKind, Placement, StoreKey};
use signex_types::output_job::release_candidates;

use super::disk::{io_failed, is_a_folder, outside_project, owned_folder_refusal, read_failed};
use crate::app::core::ports::effect::{Effect, EffectResult, NotPerformed, Performer};
use crate::app::handlers::menu::export::job_outputs::JobFile;
use crate::app::root_binding::folder_key;
use crate::app::store_failure::{OVERDUE, failure_text as store_failure_text};

/// What a refused reference of the run is said to lie outside of.
const REACH: &str = "the project folders this run may write";

/// The sink, reached through one admitted run's performer.
pub(super) struct SinkDisk<'p, 'a> {
    performer: &'p Performer<'a>,
    /// The project folder, and the root key it is bound under.
    project: PathBuf,
    project_key: Option<StoreKey>,
    /// The run's output folder and where it really lies below the project
    /// root: every place under it must really lie under it too.
    folder: Fence,
    /// The folder every probe, folder and file of the run lies in (the
    /// output folder, or the folder above it for a zip beside it).
    bound: Fence,
}

/// A folder of the run as named and as the sink placed it.
struct Fence {
    path: PathBuf,
    below: Vec<Vec<u8>>,
}

impl<'p, 'a> SinkDisk<'p, 'a> {
    /// The run's disk: its bound and output folder probed once, so later
    /// places are held to where those really lie. `Err` with why the run
    /// writes nothing: the project folder not bound (Hakan 2026-12-17,
    /// round 7: an operation whose root is not bound yet is refused safely),
    /// a folder leading out of the project, or the sink's own failure.
    pub(super) fn open(
        performer: &'p Performer<'a>,
        project: &Path,
        folder: &Path,
        bound: &Path,
    ) -> Result<Self, Translatable> {
        let unfenced = |path: &Path| Fence {
            path: path.to_path_buf(),
            below: Vec::new(),
        };
        let disk = Self {
            performer,
            project: project.to_path_buf(),
            project_key: folder_key(project),
            folder: unfenced(folder),
            bound: unfenced(bound),
        };
        let bound_below = disk.fence_below(bound)?;
        let folder_below = disk.fence_below(folder)?;
        Ok(Self {
            folder: Fence {
                below: folder_below,
                ..disk.folder
            },
            bound: Fence {
                below: bound_below,
                ..disk.bound
            },
            ..disk
        })
    }

    /// Where `path`, a folder of the run, really lies below the project root.
    fn fence_below(&self, path: &Path) -> Result<Vec<Vec<u8>>, Translatable> {
        match self.placement(path) {
            Ok(placed) => Ok(placed.below),
            Err(NotPlaced::Failed(Failure::NotBound)) => {
                Err(Translatable::new(ids::OUTPUT_JOB_PACKAGE_ROOT_NOT_BOUND)
                    .arg("path", self.project.display().to_string()))
            }
            // Worded as the store's refusal, never as "not inside the
            // project": it says nothing of what is bound (Hakan 2026-12-20).
            Err(why @ NotPlaced::Failed(Failure::RefusedReference)) => {
                Err(Translatable::new(ids::OUTPUT_JOB_PACKAGE_OUTSIDE_RUN)
                    .arg("path", path.display().to_string())
                    .arg("why", why.to_string()))
            }
            Err(NotPlaced::OtherRoot(_) | NotPlaced::OutsideRun(_)) => {
                Err(outside_project(path, &self.project))
            }
            Err(why) => Err(read_failed(path, &why)),
        }
    }

    /// Where `path` really lies and what is there, as the sink's probe says,
    /// only when the sink places it under the project's own root key and
    /// inside where the run's folders really lie; a place outside the run's
    /// bound is not asked.
    fn placement(&self, path: &Path) -> Result<Placement, NotPlaced> {
        self.place(path, false)
    }

    /// [`Self::placement`] of an output's own name, where a link is refused
    /// as such wherever it leads.
    fn output_placement(&self, path: &Path) -> Result<Placement, NotPlaced> {
        self.place(path, true)
    }

    fn place(&self, path: &Path, output_name: bool) -> Result<Placement, NotPlaced> {
        let fence = match path.starts_with(&self.folder.path) {
            true => &self.folder,
            false => &self.bound,
        };
        if !path.starts_with(&self.bound.path) {
            return Err(NotPlaced::OutsideRun(self.bound.path.clone()));
        }
        let key = folder_key(path).ok_or_else(|| NotPlaced::NotDone(unnamed()))?;
        let placed = match self.performer.perform(Effect::ProbeArtifact(key)) {
            Ok(EffectResult::ArtifactProbed(answer)) => answer.map_err(NotPlaced::Failed)?,
            other => return Err(NotPlaced::NotDone(not_done(other))),
        };
        let in_project = Some(&placed.root) == self.project_key.as_ref();
        // Compared name by name: a link inside the run's folder that leads
        // elsewhere, even inside the project, is refused (fail closed).
        let in_fence = placed.below.starts_with(&fence.below);
        match (in_project, in_fence) {
            _ if output_name && placed.link => Err(NotPlaced::Failed(Failure::LinkAtName)),
            (true, true) => Ok(placed),
            (false, _) => Err(NotPlaced::OtherRoot(placed.root)),
            (true, false) => Err(NotPlaced::OutsideRun(fence.path.clone())),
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
    /// It lies, links followed, outside the run's folder named.
    OutsideRun(PathBuf),
    /// The sink could not name it.
    Failed(Failure),
    /// The performer did not bring an answer, or the key cannot be named.
    NotDone(String),
}

impl fmt::Display for NotPlaced {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OtherRoot(root) => write!(
                f,
                "it lies under {root}, a bound folder other than the project's"
            ),
            Self::OutsideRun(folder) => write!(
                f,
                "it leads outside {}, the folder this run writes",
                folder.display()
            ),
            Self::Failed(failure) => f.write_str(&failure_text(failure)),
            Self::NotDone(why) => f.write_str(why),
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

impl SinkDisk<'_, '_> {
    /// `path`, links followed, below the real project folder; `None` when
    /// it is not inside it. The sink places `path` under the project's own
    /// root key, so its names below that root are the answer; `project` is
    /// this run's own.
    pub(super) fn real_below(&self, path: &Path, project: &Path) -> Option<PathBuf> {
        if project != self.project {
            return None;
        }
        self.placement(path).ok().map(|placed| below_of(&placed))
    }

    /// `Err` unless `folder`, links followed, lies below the real project
    /// folder `project` and in no folder of its own content.
    pub(super) fn refuse_owned_folder(
        &self,
        folder: &Path,
        project: &Path,
    ) -> Result<(), Translatable> {
        owned_folder_refusal(folder, self.real_below(folder, project))
    }

    /// `Err` unless `folder`, links followed, is inside `project`.
    pub(super) fn confined(&self, folder: &Path, project: &Path) -> Result<(), Translatable> {
        if project != self.project {
            return Err(outside_project(folder, project));
        }
        match self.placement(folder) {
            Ok(_) => Ok(()),
            Err(why @ NotPlaced::OutsideRun(_)) => {
                Err(Translatable::new(ids::OUTPUT_JOB_PACKAGE_OUTSIDE_RUN)
                    .arg("path", folder.display().to_string())
                    .arg("why", why.to_string()))
            }
            Err(_) => Err(outside_project(folder, project)),
        }
    }

    /// The first release folder for `name` in `base` where nothing is.
    pub(super) fn first_free(&self, base: &Path, name: &str) -> Option<PathBuf> {
        // Free only where the sink names nothing: a place it refuses (a link
        // out of the project, a dangling link) is taken, and the next name
        // is tried.
        let mut candidates = release_candidates(name).map(|candidate| base.join(candidate));
        candidates.find(|candidate| {
            self.placement(candidate)
                .is_ok_and(|placed| placed.kind == PlaceKind::Nothing && !placed.link)
        })
    }

    /// The real place of what is at `path`, links followed; `None` when
    /// nothing is there. A link at the name is refused here, in the check
    /// before the first output is written, so a link found there writes no
    /// output at all (maintainer decision B, 2026-12-19).
    pub(super) fn real_name(&self, path: &Path) -> Result<Option<PathBuf>, Translatable> {
        match self.output_placement(path) {
            Err(NotPlaced::Failed(Failure::LinkAtName)) => Err(link_at_name(path)),
            Ok(placed) if placed.kind == PlaceKind::Nothing => Ok(None),
            Ok(placed) => Ok(Some(self.project.join(below_of(&placed)))),
            Err(why) => Err(read_failed(path, &why)),
        }
    }

    /// `Err` naming `path` when a folder is at it, links followed, where a
    /// file goes.
    pub(super) fn refuse_folder(&self, path: &Path) -> Result<(), Translatable> {
        if self
            .placement(path)
            .is_ok_and(|placed| placed.kind == PlaceKind::Folder)
        {
            return Err(is_a_folder(path));
        }
        Ok(())
    }

    /// Make `folder` and the missing folders above it.
    pub(super) fn make_folders(&self, folder: &Path) -> Result<(), Translatable> {
        let failed = |why: String| io_failed(ids::OUTPUT_JOB_PACKAGE_FOLDER_FAILED, folder, &why);
        let key = folder_key(folder).ok_or_else(|| failed(unnamed()))?;
        self.land(Effect::MakeArtifactFolder(key)).map_err(failed)
    }

    /// Write `file`'s bytes at `path` crash-safely, replacing a file there.
    pub(super) fn write(&self, path: &Path, file: &JobFile) -> Result<(), Translatable> {
        let failed = |why: String| io_failed(ids::OUTPUT_JOB_PACKAGE_WRITE_FAILED, path, &why);
        let key = folder_key(path).ok_or_else(|| failed(unnamed()))?;
        self.land(Effect::WriteArtifact(ArtifactWrite {
            key,
            bytes: file.bytes.clone(),
            replace: true,
        }))
        .map_err(failed)
    }
}

#[cfg(test)]
#[path = "sink_disk_tests.rs"]
mod tests;

/// The output at `path` is not written: a link sits at its name.
fn link_at_name(path: &Path) -> Translatable {
    io_failed(
        ids::OUTPUT_JOB_PACKAGE_WRITE_FAILED,
        path,
        &failure_text(&Failure::LinkAtName),
    )
}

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
        Err(NotPerformed::Overdue) => OVERDUE.into(),
    }
}

/// Why the sink did not write an output or name its place.
fn failure_text(failure: &Failure) -> String {
    store_failure_text(
        failure,
        REACH,
        "the store could not do it, for a reason this version cannot name",
    )
}
