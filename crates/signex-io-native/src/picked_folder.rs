//! An export into a folder the person picked: the folder is opened for this
//! one export and never joins the held roots, every place is checked before
//! the first file lands, and no link below the folder is written through or
//! over (write-ledger.md, "A picked folder").

use std::path::{Path, PathBuf};

use signex_io::{
    ArtifactWrite, EffectScope, Failure, NotLanded, PickedFolderOutcome, PickedFolderWrite,
    StoreKey,
};
use signex_io_platform_fs::{ConfineError, Landing, PlaceKind, Root};

use crate::artifact_sink::{artifact_failure, land};
use crate::scoped_fs::{failure_of, path_of};

/// `failure` at `at`, before any file landed.
pub(crate) fn nothing_landed(at: &StoreKey, failure: Failure) -> NotLanded {
    NotLanded {
        at: at.clone(),
        failure,
        landed: 0,
    }
}

/// Land the files of `write` in the folder `scope` names.
pub(crate) fn write_now(scope: &EffectScope, write: &PickedFolderWrite) -> PickedFolderOutcome {
    let folder = &write.folder;
    if !scope.confine().write().contains(folder) {
        return Err(nothing_landed(folder, Failure::RefusedReference));
    }
    let path = path_of(folder).ok_or_else(|| nothing_landed(folder, Failure::UnsupportedKey))?;
    // Names are checked before the folder is made, places before a file is.
    let places = write
        .files
        .iter()
        .map(|file| place_of(folder, file))
        .collect::<Result<Vec<_>, _>>()?;
    let root =
        open_or_make(&path).map_err(|error| nothing_landed(folder, folder_failure(error)))?;
    for file in &write.files {
        check_place(&root, folder, file)?;
    }
    for (landed, (file, place)) in write.files.iter().zip(&places).enumerate() {
        make_way(&root, place)
            // The person may pick on a network volume that sets no modes.
            .and_then(|()| land(&root, place, file, Landing::ReplaceWhereModesAreFixed))
            .map_err(|failure| NotLanded {
                at: file.key.clone(),
                failure,
                landed,
            })?;
    }
    Ok(())
}

/// The path of `file`, whose key must lie below `folder`.
pub(crate) fn place_of(folder: &StoreKey, file: &ArtifactWrite) -> Result<PathBuf, NotLanded> {
    if file.key == *folder || !file.key.starts_with(folder) {
        return Err(nothing_landed(&file.key, Failure::RefusedReference));
    }
    path_of(&file.key).ok_or_else(|| nothing_landed(&file.key, Failure::UnsupportedKey))
}

/// Open the picked folder, or a picked file's, made below the nearest folder
/// that is there when it is missing.
pub(crate) fn open_or_make(folder: &Path) -> Result<Root, ConfineError> {
    match Root::open(folder) {
        Err(ConfineError::NotFound) => {}
        opened => return opened,
    }
    for above in folder.ancestors().skip(1) {
        match Root::open(above) {
            Err(ConfineError::NotFound) => {}
            Err(error) => return Err(error),
            Ok(held) => {
                held.create_folders(folder)?;
                return held.sub_root(folder);
            }
        }
    }
    Err(ConfineError::NotFound)
}

/// Refuse a link at the place of `file` or on its way below `folder`, and
/// anything but folders on the way and a file at its end.
fn check_place(root: &Root, folder: &StoreKey, file: &ArtifactWrite) -> Result<(), NotLanded> {
    let mut at = folder.clone();
    let mut names = file.key.names().skip(folder.names().len()).peekable();
    while let Some(name) = names.next() {
        at = at
            .join(name)
            .map_err(|_| nothing_landed(&file.key, Failure::UnsupportedKey))?;
        let refused = |failure| nothing_landed(&at, failure);
        let path = path_of(&at).ok_or_else(|| refused(Failure::UnsupportedKey))?;
        // The probe itself refuses a link out of the folder or to nothing.
        let probed = root
            .probe(&path)
            .map_err(|error| refused(failure_of(error)))?;
        if probed.link {
            return Err(refused(Failure::LinkAtName));
        }
        match (probed.kind, names.peek().is_some()) {
            (PlaceKind::Nothing, _) => return Ok(()),
            (PlaceKind::Folder, true) | (PlaceKind::File, false) => {}
            _ => return Err(refused(failure_of(ConfineError::NotAFile))),
        }
    }
    Ok(())
}

/// Make the folders on the way to `place`.
fn make_way(root: &Root, place: &Path) -> Result<(), Failure> {
    let parent = place.parent().ok_or(Failure::UnsupportedKey)?;
    root.create_folders(parent).map_err(artifact_failure)
}

/// Why a picked folder, or the folder of a picked file, cannot be opened.
pub(crate) fn folder_failure(error: ConfineError) -> Failure {
    match error {
        ConfineError::NotFound => Failure::MissingParentDir,
        ConfineError::NoStableIdentity => Failure::NoStableIdentity,
        other => failure_of(other),
    }
}
