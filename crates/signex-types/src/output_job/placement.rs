//! The name rules of Package (mockup row 114, #3247): which names a run may
//! write, which folders it never writes in, and the release folder's
//! suffixes. Pure: the disk checks that go with them stay with the caller.
//! A job file arrives with a cloned project, so every name it makes is
//! untrusted.

use std::path::{Component, Path, PathBuf};

/// The most release folders of one name a day takes (`-2`, `-3`, ...).
pub const MAX_SAME_DAY: usize = 99;

/// Folders of a project that hold its own content (placed images and fonts,
/// the notebook, libraries, reuse blocks): a run never writes or clears in
/// or below one.
pub const PROJECT_OWNED: [&str; 5] = ["assets", "notebook", "library", "libraries", "reuse-blocks"];

/// A name the run writes under its folder, `/`-separated, with every part a
/// plain name. A part ending in a dot or a space is not one: Windows drops
/// those, so `ProjectA.snxprj.` would write the project file (#3247).
pub fn plain_relative(name: &str) -> Option<PathBuf> {
    let mut path = PathBuf::new();
    for part in name.split('/') {
        let plain = !part.is_empty()
            && part != "."
            && part != ".."
            && !part.ends_with(['.', ' '])
            && !part.contains(['\\', ':'])
            && Path::new(part)
                .components()
                .all(|c| matches!(c, Component::Normal(_)));
        if !plain {
            return None;
        }
        path.push(part);
    }
    Some(path)
}

/// A Signex document (`.snx*`), which Clear never deletes.
pub fn is_design_file(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            ext.get(..3)
                .is_some_and(|head| head.eq_ignore_ascii_case("snx"))
        })
}

/// Whether a folder or file name is one Clear leaves alone: a dot name
/// (`.git`, `.signex`, `.gitignore`) or a Signex document (`.snx*`).
pub fn is_kept(name: &str) -> bool {
    name.starts_with('.') || is_design_file(name)
}

/// Whether a folder name below the project holds the project's own files: a
/// dot folder (`.git`, `.signex`) or one of [`PROJECT_OWNED`].
pub fn is_owned_folder(name: &str) -> bool {
    name.starts_with('.') || PROJECT_OWNED.iter().any(|o| name.eq_ignore_ascii_case(o))
}

/// How a folder's path makes it a Signex document's place (#4287).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentFolder {
    /// Its own name is a document's (`Board.snxpcb`).
    Named,
    /// A folder above it is named as one (`Board.snxpcb/out`).
    Below,
}

/// Whether `folder`, its `..` already taken out, is named as a Signex
/// document or lies below such a name. A document's name has one of the
/// closed list of extensions (`project_vcs_files::is_document_extension`,
/// any case), so `out.snx_backup` is not one. Only the path is read.
pub fn document_folder(folder: &Path) -> Option<DocumentFolder> {
    let is_document = |path: &Path| {
        (path.extension().and_then(|ext| ext.to_str()))
            .is_some_and(crate::project_vcs_files::is_document_extension)
    };
    if is_document(folder) {
        return Some(DocumentFolder::Named);
    }
    let below = (folder.ancestors().skip(1))
        .filter(|up| matches!(up.components().next_back(), Some(Component::Normal(_))))
        .any(is_document);
    below.then_some(DocumentFolder::Below)
}

/// Why a file name cannot be placed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceRefusal {
    /// Not a name inside the folder (the name as the output gave it).
    NotAFileName(String),
    /// A part Clear keeps: a dot name or a `.snx*` document (the shown
    /// name).
    KeptName(String),
}

/// A file placed below the run's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlacedName {
    /// Below the folder.
    pub relative: PathBuf,
    /// `relative`, `/`-separated.
    pub shown: String,
}

/// Where the file `file` of an output goes below the folder: inside the
/// group's folder when the run groups. `Err` for a name that is not inside
/// the folder and for one with a part Clear keeps ([`is_kept`]): a `.git`
/// gitfile or a `.snx*` document would be replaced by an export (#3247).
pub fn place_name(file: &str, group: Option<&str>) -> Result<PlacedName, PlaceRefusal> {
    let inner = plain_relative(file).ok_or_else(|| PlaceRefusal::NotAFileName(file.to_string()))?;
    let relative = match group {
        Some(group) => Path::new(group).join(inner),
        None => inner,
    };
    let shown = relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/");
    if relative
        .components()
        .any(|part| is_kept(&part.as_os_str().to_string_lossy()))
    {
        return Err(PlaceRefusal::KeptName(shown));
    }
    Ok(PlacedName { relative, shown })
}

/// The names a release folder `name` may take, in order: `name`, then
/// `name-2` up to `name-99` ([`MAX_SAME_DAY`]). The first one not taken is
/// the folder, so a second run on the same day never writes into the first
/// one's folder.
pub fn release_candidates(name: &str) -> impl Iterator<Item = String> + '_ {
    std::iter::once(name.to_string()).chain((2..=MAX_SAME_DAY).map(move |n| format!("{name}-{n}")))
}

/// The first of [`release_candidates`] that `is_taken` does not say is
/// taken; `None` when all of them are.
pub fn free_release_name(name: &str, is_taken: impl Fn(&str) -> bool) -> Option<String> {
    release_candidates(name).find(|candidate| !is_taken(candidate))
}

#[cfg(test)]
#[path = "placement_tests.rs"]
mod tests;
