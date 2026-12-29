//! A package written as one operation (`ArtifactSink::write_package`): every
//! place is checked before anything is made, the files land in their order
//! and the zip last, each through the handle of its folder, opened inside
//! where the run's folder really lies. The name rules are
//! `signex_types::output_job::placement`'s. Rules: docs/OUTPUT_JOBS.md,
//! "Package"; write-ledger.md, "`ArtifactSink`: scope and timing".

use std::path::{Path, PathBuf};

use signex_io::{
    ArtifactWrite, ClearRefusal, EffectScope, Failure, PackageClear, PackageFile, PackageStep,
    PackageStop, PackageWrite, PackageWritten, PackageZip, PlaceKind, Placement, StoreKey,
};
use signex_io_platform_fs::{ConfineError, Landing, Root};
use signex_types::output_job::{is_kept, is_owned_folder};

use crate::NativeArtifactSink;
use crate::artifact_sink::{artifact_failure, land};
use crate::old_outputs;
use crate::scoped_fs::path_of;

/// Write `write`, as far as it goes.
pub(crate) fn write_now(
    sink: &NativeArtifactSink,
    scope: &EffectScope,
    write: PackageWrite,
) -> PackageWritten {
    let mut done = PackageWritten::nothing(write.folder.clone());
    done.stop = write_into(sink, scope, write, &mut done).err();
    done
}

/// Write `write`, noting in `done` what it did as it goes.
fn write_into(
    sink: &NativeArtifactSink,
    scope: &EffectScope,
    write: PackageWrite,
    done: &mut PackageWritten,
) -> Result<(), PackageStop> {
    let beside = write.zip.as_ref().and_then(|zip| zip.beside.as_ref());
    let run = Run::open(sink, scope, &write.project, &write.folder, beside)?;
    let folder = run.folder_for(&write.folder, &write.release)?;
    done.folder = folder.clone();
    if write.is_check_only {
        return Ok(());
    }
    if let Some(clear) = &write.clear {
        run.may_clear(&folder, clear)?;
    }
    run.writable(&folder)?;
    let zip = write
        .zip
        .map(|zip| Placed::zip(zip, &write.folder, &folder, &write.files));
    let files = write
        .files
        .into_iter()
        .map(|file| Placed::file(file, &folder))
        .collect::<Result<Vec<_>, _>>()?;
    for file in &files {
        run.check(file)?;
    }
    let zip = zip.transpose()?;
    if let Some(zip) = &zip {
        run.check(zip)?;
    }
    let held = run.hold(&folder)?;
    for file in &files {
        run.land(&held, file)?;
        done.landed += 1;
    }
    if let Some(clear) = &write.clear {
        let written = files.iter().chain(&zip).map(|placed| &placed.write.key);
        done.listed_below = old_outputs::listed_below(&held, &clear.listed);
        done.old = old_outputs::find(&held, &folder, &done.listed_below, &written.collect())?;
    }
    if let Some(zip) = &zip {
        run.land(&run.hold(&zip.folder)?, zip)?;
        done.is_zip_written = true;
    }
    Ok(())
}

/// One file of the package and the folder it goes in.
struct Placed {
    folder: StoreKey,
    write: ArtifactWrite,
}

impl Placed {
    /// `file` below `folder`, its name split at `/`.
    fn file(file: PackageFile, folder: &StoreKey) -> Result<Self, PackageStop> {
        let (parents, name) = match file.name.rsplit_once('/') {
            Some((parents, name)) => (Some(parents), name),
            None => (None, file.name.as_str()),
        };
        let own = parents
            .into_iter()
            .flat_map(|parents| parents.split('/'))
            .try_fold(folder.clone(), |at, name| joined(&at, name))?;
        let key = joined(&own, name)?;
        Ok(Self::at(own, key, file.bytes))
    }

    /// The `zip` of `folder`: beside the package's own folder `own` when it
    /// says so, else inside `own`, where no file may have its name.
    fn zip(
        zip: PackageZip,
        own: &StoreKey,
        folder: &StoreKey,
        files: &[PackageFile],
    ) -> Result<Self, PackageStop> {
        if folder == own
            && let Some(key) = zip.beside
        {
            let above = above(&key).ok_or_else(|| unnamed(&key))?;
            return Ok(Self::at(above, key, zip.bytes));
        }
        let last = folder.names().last().ok_or_else(|| unnamed(folder))?;
        let name = format!("{}.zip", String::from_utf8_lossy(last));
        let is_taken = |file: &PackageFile| file.name.eq_ignore_ascii_case(&name);
        if folder == own && files.iter().any(is_taken) {
            return Err(PackageStop::ZipClash);
        }
        let key = joined(own, &name)?;
        Ok(Self::at(own.clone(), key, zip.bytes))
    }

    fn at(folder: StoreKey, key: StoreKey, bytes: Vec<u8>) -> Self {
        let write = ArtifactWrite {
            key,
            bytes,
            replace: true,
        };
        Self { folder, write }
    }
}

/// A folder of the run as named, and where it really lies below the root.
struct Fence {
    at: StoreKey,
    below: Vec<Vec<u8>>,
}

/// One package's folders, looked up once: every later place must really lie
/// where they do.
struct Run<'a> {
    sink: &'a NativeArtifactSink,
    scope: &'a EffectScope,
    project: &'a StoreKey,
    folder: Fence,
    /// The folder a zip beside the package's folder goes in.
    above: Option<Fence>,
}

impl<'a> Run<'a> {
    fn open(
        sink: &'a NativeArtifactSink,
        scope: &'a EffectScope,
        project: &'a StoreKey,
        folder: &StoreKey,
        zip_beside: Option<&StoreKey>,
    ) -> Result<Self, PackageStop> {
        let fence = |at: StoreKey| {
            let placed = sink
                .probe_now(scope, &at)
                .map_err(|failure| failed(PackageStep::Reach, &at, failure))?;
            if placed.root != *project {
                return Err(PackageStop::OutsideProject(at));
            }
            let below = placed.below;
            Ok(Fence { at, below })
        };
        let above = zip_beside
            .map(|zip| above(zip).ok_or_else(|| unnamed(zip)).and_then(&fence))
            .transpose()?;
        Ok(Self {
            sink,
            scope,
            project,
            folder: fence(folder.clone())?,
            above,
        })
    }

    fn probe(&self, at: &StoreKey) -> Result<Placement, Failure> {
        self.sink.probe_now(self.scope, at)
    }

    /// The folder `at` is held to.
    fn fence_of(&self, at: &StoreKey) -> &Fence {
        match &self.above {
            Some(above) if !at.starts_with(&self.folder.at) => above,
            _ => &self.folder,
        }
    }

    /// Why `placed`, where `at` really lies, does not count.
    fn misplaced(&self, at: &StoreKey, placed: &Placement) -> Option<PackageStop> {
        let fence = self.fence_of(at);
        if placed.root != *self.project {
            return Some(PackageStop::OutsideProject(at.clone()));
        }
        (!placed.below.starts_with(&fence.below)).then(|| PackageStop::OutsideRun {
            at: at.clone(),
            within: fence.at.clone(),
        })
    }

    /// The folder the files go in: `folder`, or the first of `release` in it
    /// where nothing is. A place the store refuses is taken.
    fn folder_for(&self, folder: &StoreKey, release: &[String]) -> Result<StoreKey, PackageStop> {
        if release.is_empty() {
            return Ok(folder.clone());
        }
        let is_free = |at: &StoreKey| {
            self.probe(at).is_ok_and(|placed| {
                placed.kind == PlaceKind::Nothing
                    && !placed.link
                    && self.misplaced(at, &placed).is_none()
            })
        };
        release
            .iter()
            .filter_map(|name| joined(folder, name).ok())
            .find(is_free)
            .ok_or(PackageStop::NoFreeFolder)
    }

    /// Where the folder `at` really lies, inside the run's folder. Whatever
    /// else the store answers, a folder it cannot place is not the project's.
    fn confined(&self, at: &StoreKey) -> Result<Placement, PackageStop> {
        let placed = self
            .probe(at)
            .map_err(|_| PackageStop::OutsideProject(at.clone()))?;
        match self.misplaced(at, &placed) {
            Some(stop) => Err(stop),
            None => Ok(placed),
        }
    }

    /// `Err` unless the folder `at` lies inside the run's folder and in no
    /// folder of the project's own files.
    fn writable(&self, at: &StoreKey) -> Result<(), PackageStop> {
        let placed = self.confined(at)?;
        match placed.below.iter().any(|name| is_owned(name)) {
            true => Err(PackageStop::OwnedFolder(at.clone())),
            false => Ok(()),
        }
    }

    /// `Err` unless the file can go where it is placed: into a folder of the
    /// run, over nothing or over a file that is no link and no kept name.
    fn check(&self, file: &Placed) -> Result<(), PackageStop> {
        self.writable(&file.folder)?;
        let at = &file.write.key;
        let placed = self
            .probe(at)
            .map_err(|failure| failed(PackageStep::Look, at, failure))?;
        let misplaced = self.misplaced(at, &placed);
        if misplaced.is_none() && placed.kind == PlaceKind::Folder {
            return Err(PackageStop::IsAFolder(at.clone()));
        }
        if placed.link {
            return Err(failed(PackageStep::Write, at, Failure::LinkAtName));
        }
        if let Some(stop) = misplaced {
            return Err(stop);
        }
        let is_kept_there = || {
            let real = placed.below.last();
            real.is_none_or(|name| is_kept(&String::from_utf8_lossy(name)))
        };
        if placed.kind != PlaceKind::Nothing && is_kept_there() {
            let below = placed.below;
            return Err(PackageStop::KeptOnDisk {
                at: at.clone(),
                below,
            });
        }
        Ok(())
    }

    /// `Err` when nothing may be cleared in `folder`: it is the project's or
    /// the job file's own folder, holds the project's own files, or holds a
    /// repository or a project.
    fn may_clear(&self, folder: &StoreKey, clear: &PackageClear) -> Result<(), PackageStop> {
        let refused = |why| {
            let folder = folder.clone();
            Err(PackageStop::ClearRefused { folder, why })
        };
        let placed = self.confined(folder)?;
        if placed.below.is_empty() {
            return refused(ClearRefusal::ProjectFolder);
        }
        let job = self.probe(&clear.job_folder);
        if job.is_ok_and(|job| job.root == placed.root && job.below == placed.below) {
            return refused(ClearRefusal::JobFolder);
        }
        if placed.below.iter().any(|name| is_owned(name)) {
            return refused(ClearRefusal::OwnedFolder);
        }
        if placed.kind == PlaceKind::Folder && self.holds_project(folder) {
            return refused(ClearRefusal::Repository);
        }
        Ok(())
    }

    /// Whether a repository or a project file is in `folder`; one that cannot
    /// be listed says none, and the find then says why it cannot.
    fn holds_project(&self, folder: &StoreKey) -> bool {
        let listed = self
            .root_of(folder)
            .ok()
            .and_then(|(scoped, path)| scoped.root().list(&path).ok());
        listed.is_some_and(|entries| {
            entries.iter().any(|(name, _)| {
                let is_project = Path::new(name)
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("snxprj"));
                name.eq_ignore_ascii_case(".git") || is_project
            })
        })
    }

    /// The bound root `folder` may be written under, and its path.
    fn root_of(&self, folder: &StoreKey) -> Result<(crate::Scoped, PathBuf), PackageStop> {
        let scoped = self
            .sink
            .scoped_for_write(self.scope, folder)
            .map_err(|failure| failed(PackageStep::MakeFolder, folder, failure))?;
        let path = scoped.path().to_path_buf();
        Ok((scoped, path))
    }

    /// Make `folder` and open it as a root of its own, once it is certain
    /// that the folder opened lies where the run's does.
    fn hold(&self, folder: &StoreKey) -> Result<Root, PackageStop> {
        let (scoped, path) = self.root_of(folder)?;
        let not_made =
            |error: ConfineError| failed(PackageStep::MakeFolder, folder, artifact_failure(error));
        scoped.root().create_folders(&path).map_err(not_made)?;
        self.writable(folder)?;
        let held = scoped.root().sub_root(&path).map_err(not_made)?;
        let fence = self.fence_of(folder);
        match lies_within(scoped.root(), &held, &fence.below) {
            true => Ok(held),
            false => Err(PackageStop::OutsideRun {
                at: folder.clone(),
                within: fence.at.clone(),
            }),
        }
    }

    /// Land `file` through `held`, its own folder or one above it.
    fn land(&self, held: &Root, file: &Placed) -> Result<(), PackageStop> {
        let folder = path_of(&file.folder).ok_or_else(|| unnamed(&file.folder))?;
        held.create_folders(&folder).map_err(|error| {
            failed(
                PackageStep::MakeFolder,
                &file.folder,
                artifact_failure(error),
            )
        })?;
        self.check(file)?;
        let at = &file.write.key;
        let path = path_of(at).ok_or_else(|| unnamed(at))?;
        land(held, &path, &file.write, Landing::Replace)
            .map_err(|failure| failed(PackageStep::Write, at, failure))
    }
}

/// Whether `held`, a folder found through `root`, lies at or under `below`.
fn lies_within(root: &Root, held: &Root, below: &[Vec<u8>]) -> bool {
    held.path().strip_prefix(root.path()).is_ok_and(|place| {
        let names: Vec<Vec<u8>> = place
            .components()
            .map(|part| part.as_os_str().as_encoded_bytes().to_vec())
            .collect();
        names.starts_with(below)
    })
}

fn is_owned(name: &[u8]) -> bool {
    is_owned_folder(&String::from_utf8_lossy(name))
}

/// The folder `key` lies in.
fn above(key: &StoreKey) -> Option<StoreKey> {
    let names = key.names();
    let parents = names.len().checked_sub(1)?;
    let root = StoreKey::root(key.root_bytes()).ok()?;
    names
        .take(parents)
        .try_fold(root, |at, name| at.join(name).ok())
}

fn joined(at: &StoreKey, name: &str) -> Result<StoreKey, PackageStop> {
    at.join(name).map_err(|_| unnamed(at))
}

/// This platform cannot name a place at or below `at`.
fn unnamed(at: &StoreKey) -> PackageStop {
    failed(PackageStep::Look, at, Failure::UnsupportedKey)
}

pub(crate) fn failed(step: PackageStep, at: &StoreKey, failure: Failure) -> PackageStop {
    PackageStop::Failed {
        step,
        at: at.clone(),
        failure,
    }
}
