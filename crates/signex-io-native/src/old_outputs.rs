//! The files earlier runs of a job wrote in its folder (#3275): found while
//! the package is written, deleted later under a permission of their own
//! (`ArtifactSink::clear_outputs`), and only while each is still the file
//! that was found. Rules: docs/OUTPUT_JOBS.md, "Package".

use std::collections::BTreeSet;
use std::fs::{DirEntry, Metadata};
use std::path::{Path, PathBuf};

use signex_io::{
    ClearOutputs, EffectScope, Failure, NotCleared, OldFile, OutputsCleared, PackageStep,
    PackageStop, PlaceKind, StoreKey,
};
use signex_io_platform_fs::Root;
use signex_types::output_job::is_kept;

use crate::NativeArtifactSink;
use crate::package::failed;
use crate::scoped_fs::path_of;

/// The places of `listed`, links followed, that lie below the folder open as
/// `held`, whether a file is there or not.
pub(crate) fn listed_below(held: &Root, listed: &BTreeSet<StoreKey>) -> BTreeSet<StoreKey> {
    let is_below = |place: &&StoreKey| path_of(place).is_some_and(|at| at.starts_with(held.path()));
    listed.iter().filter(is_below).cloned().collect()
}

/// The files below `folder`, open as `held`, whose real place is in `listed`
/// and that are not in `written`: in the folder itself, then in each folder
/// in it. Links, dot names and Signex documents are left out.
pub(crate) fn find(
    held: &Root,
    folder: &StoreKey,
    listed: &BTreeSet<StoreKey>,
    written: &BTreeSet<&StoreKey>,
) -> Result<Vec<OldFile>, PackageStop> {
    let listed: BTreeSet<PathBuf> = listed.iter().filter_map(path_of).collect();
    let mut old = Vec::new();
    let mut folders = Vec::new();
    for entry in entries_of(held.path(), folder)? {
        if entry.is_folder {
            folders.push(entry);
        } else {
            old.extend(entry.old_file(&listed, written));
        }
    }
    while let Some(inner) = folders.pop() {
        for entry in entries_of(&inner.path, &inner.key)? {
            old.extend(entry.old_file(&listed, written));
        }
    }
    Ok(old)
}

/// A file or a folder Clear may look at.
struct Entry {
    /// Its real place: the folder it was listed in is reached by no link.
    path: PathBuf,
    key: StoreKey,
    is_folder: bool,
    id: Option<u64>,
}

impl Entry {
    /// The file as an old one, when an earlier run wrote it.
    fn old_file(
        &self,
        listed: &BTreeSet<PathBuf>,
        written: &BTreeSet<&StoreKey>,
    ) -> Option<OldFile> {
        let is_old = !self.is_folder && listed.contains(&self.path) && !written.contains(&self.key);
        is_old.then(|| OldFile {
            key: self.key.clone(),
            id: self.id,
        })
    }
}

/// The files and folders in the folder `at`, at `path`.
fn entries_of(path: &Path, at: &StoreKey) -> Result<Vec<Entry>, PackageStop> {
    let unlisted = |error: &std::io::Error| failed(PackageStep::List, at, io_failure(error));
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(path).map_err(|error| unlisted(&error))? {
        entries.extend(entry_of(&entry.map_err(|error| unlisted(&error))?, at)?);
    }
    Ok(entries)
}

/// `entry` of the folder `at`; `None` for a name or a kind Clear leaves.
fn entry_of(entry: &DirEntry, at: &StoreKey) -> Result<Option<Entry>, PackageStop> {
    let name = entry.file_name();
    // A name no key holds is never one a run wrote.
    let Ok(key) = at.join(name.as_encoded_bytes()) else {
        return Ok(None);
    };
    let kind = entry
        .file_type()
        .map_err(|error| failed(PackageStep::Look, &key, io_failure(&error)))?;
    if is_kept(&name.to_string_lossy()) || !(kind.is_file() || kind.is_dir()) {
        return Ok(None);
    }
    Ok(Some(Entry {
        path: entry.path(),
        key,
        is_folder: kind.is_dir(),
        id: listed_id(entry),
    }))
}

/// Delete the files of `clear`, stopping at the first that cannot go.
pub(crate) fn clear_now(
    sink: &NativeArtifactSink,
    scope: &EffectScope,
    clear: ClearOutputs,
) -> OutputsCleared {
    let mut removed = Vec::new();
    for OldFile { key, id } in clear.files {
        match remove(sink, scope, &key, id) {
            Ok(true) => removed.push(key),
            Ok(false) => {}
            Err(failure) => {
                let stop = Some(NotCleared { at: key, failure });
                return OutputsCleared { removed, stop };
            }
        }
    }
    OutputsCleared {
        removed,
        stop: None,
    }
}

/// Remove the file at `key` when it is still the regular file `id`; whether
/// it was. Its place is resolved inside the bound root first, and the name
/// itself is never followed.
fn remove(
    sink: &NativeArtifactSink,
    scope: &EffectScope,
    key: &StoreKey,
    id: Option<u64>,
) -> Result<bool, Failure> {
    let placed = sink.probe_now(scope, key)?;
    if placed.link || placed.kind != PlaceKind::File {
        return Ok(false);
    }
    sink.scoped_for_write(scope, key)?;
    let path = path_of(key).ok_or(Failure::UnsupportedKey)?;
    let found = std::fs::symlink_metadata(&path).map_err(|error| io_failure(&error))?;
    if !found.is_file() || id_of(&found) != id {
        return Ok(false);
    }
    std::fs::remove_file(&path)
        .map(|()| true)
        .map_err(|error| io_failure(&error))
}

/// The system's own words, as Clear always said them.
fn io_failure(error: &std::io::Error) -> Failure {
    Failure::Io(error.to_string())
}

/// The identity a listing gives a file at no extra IO.
#[cfg(unix)]
fn listed_id(entry: &DirEntry) -> Option<u64> {
    use std::os::unix::fs::DirEntryExt as _;
    Some(entry.ino())
}

/// A Windows listing gives none.
#[cfg(not(unix))]
fn listed_id(_entry: &DirEntry) -> Option<u64> {
    None
}

/// The identity as [`listed_id`] gives it.
#[cfg(unix)]
fn id_of(file: &Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt as _;
    Some(file.ino())
}

#[cfg(not(unix))]
fn id_of(_file: &Metadata) -> Option<u64> {
    None
}
