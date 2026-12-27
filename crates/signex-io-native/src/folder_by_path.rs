//! An export's files written by their paths, for a folder no root is held
//! for: one a command named outside every open project, or a picked one whose
//! volume keeps no stable identity (write-ledger.md, "A command's export").
//! Reached only through `ArtifactSink::write_folder_by_path`; no other write
//! of this crate falls back to it. The same reach lists such a folder's
//! names for `ArtifactSink::list_folder` (#4306).

use std::io;
use std::path::{Component, Path};

use signex_io::{
    ArtifactWrite, EffectScope, Failure, ListOutcome, Listed, ListedKind, NotLanded,
    PickedFolderOutcome, PickedFolderWrite, StoreKey,
};
use signex_types::atomic_io::{atomic_write, atomic_write_new};

use crate::picked_folder::{nothing_landed, place_of};
use crate::scoped_fs::path_of;

/// Land the files of `write` in its folder, which `scope` must reach.
pub(crate) fn write_now(scope: &EffectScope, write: &PickedFolderWrite) -> PickedFolderOutcome {
    let folder = &write.folder;
    let refused = |failure| nothing_landed(folder, failure);
    let path = path_of(folder).ok_or_else(|| refused(Failure::UnsupportedKey))?;
    if !reaches(scope, folder, &path) {
        return Err(refused(Failure::RefusedReference));
    }
    // Every name and place is checked before anything is made.
    let places = write
        .files
        .iter()
        .map(|file| place_of(folder, file))
        .collect::<Result<Vec<_>, _>>()?;
    for file in &write.files {
        refuse_link_on_way(folder, file)?;
    }
    std::fs::create_dir_all(&path).map_err(|error| refused(io_failure(&error)))?;
    for (landed, (file, place)) in write.files.iter().zip(&places).enumerate() {
        // Both make the folders on the file's way.
        let land = if file.replace {
            atomic_write
        } else {
            atomic_write_new
        };
        land(place, &file.bytes).map_err(|error| NotLanded {
            at: file.key.clone(),
            failure: io_failure(&error),
            landed,
        })?;
    }
    Ok(())
}

/// The names and kinds of what `folder` holds, one level, reached as
/// [`write_now`] reaches it (#4306). Reads no file; an entry's kind is its
/// own, a link read as `Other`.
pub(crate) fn list_now(scope: &EffectScope, folder: &StoreKey) -> ListOutcome {
    let path = path_of(folder).ok_or(Failure::UnsupportedKey)?;
    if !reaches(scope, folder, &path) {
        return Err(Failure::RefusedReference);
    }
    let entries = std::fs::read_dir(&path).map_err(|error| list_failure(&error))?;
    // Only the folder itself missing is `NotFound`: an entry that fails,
    // even one removed while the folder is read, fails the listing.
    entries
        .map(|entry| {
            let entry = entry.map_err(|error| io_failure(&error))?;
            let kind = entry.file_type().map_err(|error| io_failure(&error))?;
            Ok(Listed {
                name: entry.file_name().to_string_lossy().into_owned(),
                kind: if kind.is_file() {
                    ListedKind::File
                } else if kind.is_dir() {
                    ListedKind::Folder
                } else {
                    ListedKind::Other
                },
            })
        })
        .collect()
}

/// The folder not there when it is opened is `NotFound`, so the write that
/// makes it may follow; any other failure in the system's words.
fn list_failure(error: &io::Error) -> Failure {
    match error.kind() {
        io::ErrorKind::NotFound => Failure::NotFound,
        _ => io_failure(error),
    }
}

/// The system's own words: these writes always failed with them.
fn io_failure(error: &io::Error) -> Failure {
    Failure::Io(error.to_string())
}

/// Whether `scope` may write in `folder`, at `path`: its confine names that
/// very folder, or `path` lies on the disk in a folder it names.
fn reaches(scope: &EffectScope, folder: &StoreKey, path: &Path) -> bool {
    let roots = scope.confine().write();
    roots.contains(folder)
        || roots
            .iter()
            .filter_map(path_of)
            .any(|root| lies_within(&root, path))
}

/// Whether `target` lies in `root` with links followed. Its deepest part
/// that is there must resolve inside, what is still to be made may not climb
/// (`..`), and a link at `target` itself is refused.
fn lies_within(root: &Path, target: &Path) -> bool {
    let Ok(root) = std::fs::canonicalize(root) else {
        return false;
    };
    let Some(existing) = target
        .ancestors()
        .find(|part| std::fs::symlink_metadata(part).is_ok())
    else {
        return false;
    };
    let made_plainly = target.strip_prefix(existing).is_ok_and(|made| {
        !made
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    });
    made_plainly
        && !is_link(target)
        && std::fs::canonicalize(existing).is_ok_and(|resolved| resolved.starts_with(&root))
}

/// Refuse a link at the place of `file` or on its way below `folder`
/// (#2983): a committed `<name>-odb` link would carry the files out.
fn refuse_link_on_way(folder: &StoreKey, file: &ArtifactWrite) -> Result<(), NotLanded> {
    let mut at = folder.clone();
    for name in file.key.names().skip(folder.names().len()) {
        at = at
            .join(name)
            .map_err(|_| nothing_landed(&file.key, Failure::UnsupportedKey))?;
        let path = path_of(&at).ok_or_else(|| nothing_landed(&at, Failure::UnsupportedKey))?;
        if is_link(&path) {
            return Err(nothing_landed(&at, Failure::LinkAtName));
        }
    }
    Ok(())
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}
