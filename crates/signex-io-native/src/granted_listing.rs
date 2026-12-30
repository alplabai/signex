//! A granted folder's listing (#4306, #4344): a folder the person picked or
//! a command named, which no root store bound, reached as the folder write by
//! path reaches it. One level, names and kinds only, no file read, and where
//! the folder really lies, so the caller judges the folder the write reaches
//! and not the text that named it.

use std::path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf};

use signex_io::{
    EffectScope, Failure, FolderListOutcome, FolderListing, Listed, ListedKind, StoreKey,
};

use crate::folder_by_path::{climbs, io_failure, reaches, still_to_make};
use crate::scoped_fs::path_of;

/// List `folder`, which `scope` must reach. The folder is resolved first,
/// links and `..` followed, and the resolved folder is the one listed.
pub(crate) fn list_now(scope: &EffectScope, folder: &StoreKey) -> FolderListOutcome {
    let path = path_of(folder).ok_or(Failure::UnsupportedKey)?;
    if !reaches(scope.confine().write(), folder, &path) {
        return Err(Failure::RefusedReference);
    }
    // Only the folder missing is `NotFound`, so the write that makes it may
    // follow; an entry that fails, even one removed while the folder is
    // read, fails the listing.
    let resolved = std::fs::canonicalize(&path).map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => missing(&path),
        _ => io_failure(&error),
    })?;
    let resolved = plain_spelling(resolved).ok_or(Failure::UnsupportedKey)?;
    let entries = std::fs::read_dir(&resolved).map_err(|error| io_failure(&error))?;
    let entries = entries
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
        .collect::<Result<Vec<_>, Failure>>()?;
    let resolved = key_of(&resolved).ok_or(Failure::UnsupportedKey)?;
    Ok(FolderListing { entries, resolved })
}

/// Why `path`, which is not there, is not listed: `NotFound`, so the write
/// may make it, only when the folders still to be made below its deepest
/// part that is there hold no `..`. `/p/missing/../ln/..` is refused: once
/// the write made `/p/missing`, `ln/..` would lead wherever the link goes.
fn missing(path: &Path) -> Failure {
    let (_, made) = still_to_make(path);
    if climbs(made) {
        Failure::Io(
            "it is not there, and a `..` among the folders still to be made could lead \
             anywhere once they are made"
                .to_string(),
        )
    } else {
        Failure::NotFound
    }
}

/// `path` without the Windows verbatim prefix `canonicalize` gives, so it
/// is spelled as the person and the app spell it: `\\?\C:\x` as `C:\x`, and
/// `\\?\UNC\server\share\x` as `\\server\share\x`. A path with no such
/// prefix is kept. `None` for any other verbatim or device form
/// (`\\?\GLOBALROOT\Device\...`, `\\?\Volume{...}\x`, `\\.\...`), which has no
/// plain spelling to compare with: the listing is refused.
pub(crate) fn plain_spelling(path: PathBuf) -> Option<PathBuf> {
    let Some(text) = path.to_str() else {
        return Some(path);
    };
    if let Some(share) = text.strip_prefix(r"\\?\UNC\") {
        return Some(PathBuf::from(format!(r"\\{share}")));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        let drive = rest.as_bytes();
        let on_a_drive = drive.len() >= 2 && drive[0].is_ascii_alphabetic() && drive[1] == b':';
        return on_a_drive.then(|| PathBuf::from(rest));
    }
    (!text.starts_with(r"\\.\")).then_some(path)
}

/// The store key of the absolute, resolved `path`, built as the app builds
/// a folder's key: its prefix and root as the key's root, each name after.
fn key_of(path: &Path) -> Option<StoreKey> {
    let mut root = Vec::new();
    let mut names = Vec::new();
    for part in path.components() {
        match part {
            Component::Prefix(prefix) => root.extend(prefix.as_os_str().as_encoded_bytes()),
            Component::RootDir => root.extend(MAIN_SEPARATOR_STR.as_bytes()),
            Component::Normal(name) => names.push(name.as_encoded_bytes()),
            Component::CurDir | Component::ParentDir => return None,
        }
    }
    let root = StoreKey::root(root).ok()?;
    names
        .into_iter()
        .try_fold(root, |key, name| key.join(name).ok())
}
