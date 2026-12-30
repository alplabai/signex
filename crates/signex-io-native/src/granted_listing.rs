//! A granted folder's listing (#4306, #4344): a folder the person picked or
//! a command named, which no root store bound, reached as the folder write by
//! path reaches it. One level, names and kinds only, no file read, and where
//! the folder really lies, so the caller judges the folder the write reaches
//! and not the text that named it. A folder that is not there is listed at
//! its deepest part that is there, where the write makes it, and the folders
//! above are asked one name each (#4348).

use std::path::{Component, MAIN_SEPARATOR_STR, Path, PathBuf};

use signex_io::{
    EffectScope, Failure, FolderListAsk, FolderListOutcome, FolderListing, Listed, StoreKey,
};

use crate::artifact_sink::CaseProbe;
use crate::folder_by_path::{climbs, io_failure, listed, reaches, still_to_make};
use crate::scoped_fs::path_of;

/// List `ask.folder`, which `scope` must reach. The folder is resolved
/// first, links and `..` followed, and the resolved folder is the one
/// listed; `probe`, when there is one, says its volume's case rule.
pub(crate) fn list_now(
    scope: &EffectScope,
    ask: &FolderListAsk,
    probe: Option<CaseProbe>,
) -> FolderListOutcome {
    let folder = &ask.folder;
    let path = path_of(folder).ok_or(Failure::UnsupportedKey)?;
    if !reaches(scope.confine().write(), folder, &path) {
        return Err(Failure::RefusedReference);
    }
    let (at, made) = resolve(&path)?;
    let entries = entries_of(&at)?;
    let named_after = folders_named_after(&at, &ask.named_after)?;
    let key = |path: &Path| key_of(path).ok_or(Failure::UnsupportedKey);
    Ok(FolderListing {
        entries,
        resolved: key(&at.join(made))?,
        listed: key(&at)?,
        named_after: named_after
            .iter()
            .map(|folder| key(folder))
            .collect::<Result<_, _>>()?,
        ignores_case: case_rule(probe, &at)?,
    })
}

/// What `probe`, when there is one, says of the case rule of `folder`'s
/// volume. A probe that fails fails the listing, as any other failure does,
/// with why: a guessed rule could let `X/Symbols` pass as no kind folder.
fn case_rule(probe: Option<CaseProbe>, folder: &Path) -> Result<Option<bool>, Failure> {
    let Some(probe) = probe else {
        return Ok(None);
    };
    probe(folder)
        .map_err(|why| Failure::Io(format!("the case rule of its volume is not known: {why}")))
}

/// Where the write reaches `path`: the folder resolved and plainly spelled,
/// and nothing below it; for a folder that is not there, its deepest part
/// that is there, resolved, and the plain names still to be made below.
fn resolve(path: &Path) -> Result<(PathBuf, PathBuf), Failure> {
    let plain = |resolved: PathBuf| plain_spelling(resolved).ok_or(Failure::UnsupportedKey);
    match std::fs::canonicalize(path) {
        Ok(resolved) => Ok((plain(resolved)?, PathBuf::new())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let (existing, made) = deepest_part(path)?;
            // A link there that leads nowhere fails here, as any other
            // failure does: only a plain missing tail is made.
            let resolved = std::fs::canonicalize(existing).map_err(|error| io_failure(&error))?;
            Ok((plain(resolved)?, made.to_path_buf()))
        }
        Err(error) => Err(io_failure(&error)),
    }
}

/// The deepest part of `path`, which is not there, that is there, and what
/// the write must still make below it, which may not hold a `..`:
/// `/p/missing/../ln/..` is refused, since once the write made `/p/missing`,
/// `ln/..` would lead wherever the link goes. No part there is `NotFound`.
fn deepest_part(path: &Path) -> Result<(&Path, &Path), Failure> {
    match still_to_make(path) {
        (_, made) if climbs(made) => Err(Failure::Io(
            "it is not there, and a `..` among the folders still to be made could lead \
             anywhere once they are made"
                .to_string(),
        )),
        (Some(existing), made) => Ok((existing, made)),
        (None, _) => Err(Failure::NotFound),
    }
}

/// What `folder` holds, each entry as it is itself. An entry that fails,
/// even one removed while the folder is read, fails the listing.
fn entries_of(folder: &Path) -> Result<Vec<Listed>, Failure> {
    std::fs::read_dir(folder)
        .and_then(|entries| entries.map(listed).collect())
        .map_err(|error| io_failure(&error))
}

/// Each folder from `folder` up to its volume's root that holds anything
/// but a folder named `<its name>.<extension>`, nearest first. One name is
/// looked up in each, nothing else there is listed or read; a lookup that
/// fails for another reason than the name not being there fails them all.
fn folders_named_after(folder: &Path, extension: &str) -> Result<Vec<PathBuf>, Failure> {
    if extension.is_empty() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for above in folder.ancestors() {
        if holds_named_after(above, extension)? {
            found.push(above.to_path_buf());
        }
    }
    Ok(found)
}

/// Whether `folder` holds anything but a folder named after it with
/// `extension`, as the file system finds the name.
fn holds_named_after(folder: &Path, extension: &str) -> Result<bool, Failure> {
    let Some(name) = folder.file_name() else {
        return Ok(false);
    };
    let mut file = name.to_os_string();
    file.push(".");
    file.push(extension);
    match std::fs::symlink_metadata(folder.join(file)) {
        Ok(meta) => Ok(!meta.is_dir()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(io_failure(&error)),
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
