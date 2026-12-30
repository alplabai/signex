//! An export's files written by their paths, for a folder no root is held
//! for: one a command named outside every open project, or a picked one whose
//! volume keeps no stable identity (write-ledger.md, "A command's export").
//! Reached only through `ArtifactSink::write_folder_by_path`; no other write
//! of this crate falls back to it. The listing of such a folder is here too
//! (`ArtifactSink::list_folder_by_path`); the same reach lists such a
//! folder's names for `ArtifactSink::list_folder` (`granted_listing`, #4306).

use std::collections::BTreeSet;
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
    if !reaches(scope.confine().write(), folder, &path) {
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

/// What `folder`, which `scope` must reach, holds.
pub(crate) fn list_now(scope: &EffectScope, folder: &StoreKey) -> ListOutcome {
    let path = path_of(folder).ok_or(Failure::UnsupportedKey)?;
    if !reaches(scope.confine().read(), folder, &path) {
        return Err(Failure::RefusedReference);
    }
    std::fs::read_dir(&path)
        .and_then(|entries| entries.map(listed).collect())
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => Failure::NotFound,
            _ => io_failure(&error),
        })
}

/// One entry as it is itself, a link not followed.
pub(crate) fn listed(entry: io::Result<std::fs::DirEntry>) -> io::Result<Listed> {
    let entry = entry?;
    let of = entry.file_type()?;
    let kind = if of.is_file() {
        ListedKind::File
    } else if of.is_dir() {
        ListedKind::Folder
    } else {
        ListedKind::Other
    };
    Ok(Listed {
        name: entry.file_name().to_string_lossy().into_owned(),
        kind,
    })
}

/// The system's own words: these writes always failed with them.
pub(crate) fn io_failure(error: &io::Error) -> Failure {
    Failure::Io(error.to_string())
}

/// Whether the confine's `roots` reach `folder`, at `path`: they name that
/// very folder, or `path` lies on the disk in a folder they name.
pub(crate) fn reaches(roots: &BTreeSet<StoreKey>, folder: &StoreKey, path: &Path) -> bool {
    roots.contains(folder)
        || roots
            .iter()
            .filter_map(path_of)
            .any(|root| lies_within(&root, path))
}

/// Whether `target` lies in `root` with links followed. Its deepest part
/// that is there must resolve inside, what is still to be made may not climb
/// (`..`), and a link at `target` itself is refused.
pub(crate) fn lies_within(root: &Path, target: &Path) -> bool {
    let Ok(root) = std::fs::canonicalize(root) else {
        return false;
    };
    let (Some(existing), made) = still_to_make(target) else {
        return false;
    };
    !climbs(made)
        && !is_link(target)
        && std::fs::canonicalize(existing).is_ok_and(|resolved| resolved.starts_with(&root))
}

/// The deepest part of `target` that is there, links not followed at it
/// (`None` when no part is), and what a write must still make below it, all
/// of `target` when no part is there. The write makes each part in turn, so
/// it reaches the existing part as the system resolves it, then plain new
/// folders below.
pub(crate) fn still_to_make(target: &Path) -> (Option<&Path>, &Path) {
    let existing = (target.ancestors()).find(|part| std::fs::symlink_metadata(part).is_ok());
    match existing {
        Some(existing) => (
            Some(existing),
            target.strip_prefix(existing).unwrap_or(target),
        ),
        None => (None, target),
    }
}

/// Whether `path` holds a `..`: below a folder still to be made, it could
/// lead anywhere once that folder is made.
pub(crate) fn climbs(path: &Path) -> bool {
    (path.components()).any(|part| matches!(part, Component::ParentDir))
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
