//! What the project's font list and a read of it say together (#3358):
//! the files the list names, the families it gives each, the families that
//! can draw, and the listing board strings draw from (#4383).

use std::collections::HashSet;

use signex_types::font::BUNDLED_DEFAULT_FAMILY;
use signex_types::project::ProjectFontFamily;

use crate::app::core::board_faces::{ListedRead, Listing};
use crate::fonts::catalog::FontCatalog;

use super::ProjectFontRead;

/// Per listed font file this read did not find gone, the families
/// (trimmed, lower case) the project lists it under and how this read saw
/// it: what the board faces need to tell which files board strings may
/// draw from (#4383).
pub(in crate::app::project_tab::fonts) fn board_listing(
    fonts: &[ProjectFontFamily],
    read: &ProjectFontRead,
) -> Listing {
    (listed_paths(fonts).into_iter())
        .filter(|path| !read.missing.contains(path))
        .map(|path| {
            let listed = (families_listing(fonts, &path).into_iter())
                .map(pcb_geom::listed_family)
                .collect();
            // A file read in this pass is judged by that read, even when the
            // fonts tab also keeps it (a loaded file read again for this
            // project), so it is verified once and then trusted.
            let seen = if read.board_faces.iter().any(|(file, _)| *file == path) {
                ListedRead::Verified
            } else if read.board_faceless.contains(&path) {
                ListedRead::Faceless
            } else if read.kept.contains(&path) {
                ListedRead::Kept
            } else {
                ListedRead::Unread
            };
            (path, (listed, seen))
        })
        .collect()
}

/// Every file the list names, each once, in list order.
pub(in crate::app::project_tab::fonts) fn listed_paths(fonts: &[ProjectFontFamily]) -> Vec<String> {
    let mut seen = HashSet::new();
    fonts
        .iter()
        .flat_map(|family| family.files.iter())
        .filter(|file| seen.insert(file.path.clone()))
        .map(|file| file.path.clone())
        .collect()
}

/// Whether a project font may not take `family`: it is the bundled default or
/// a family the machine has.
pub(in crate::app::project_tab::fonts) fn is_reserved_family(
    catalog: &FontCatalog,
    family: &str,
) -> bool {
    family.trim().eq_ignore_ascii_case(BUNDLED_DEFAULT_FAMILY) || catalog.has(family)
}

/// The families the list gives `path`.
pub(super) fn families_listing<'a>(fonts: &'a [ProjectFontFamily], path: &str) -> Vec<&'a str> {
    fonts
        .iter()
        .filter(|family| family.files.iter().any(|file| file.path == path))
        .map(|family| family.family.as_str())
        .collect()
}

/// The listed families with at least one accepted file on disk that really
/// contains that family name: the ones that can draw. A listed name the file
/// does not hold is left out. Each once, as the list spells it.
#[cfg(test)]
pub(in crate::app::project_tab::fonts) fn present_families(
    fonts: &[ProjectFontFamily],
    read: &ProjectFontRead,
) -> Vec<String> {
    present_sources(fonts, read)
        .into_iter()
        .map(|(family, _)| family)
        .collect()
}

/// [`present_families`], each with the accepted files it is registered from.
pub(in crate::app::project_tab::fonts) fn present_sources(
    fonts: &[ProjectFontFamily],
    read: &ProjectFontRead,
) -> Vec<(String, Vec<String>)> {
    let present = read.loaded_paths();
    let holds = |path: &str, family: &str| {
        read.names.get(path).is_some_and(|names| {
            names
                .iter()
                .any(|name| name.trim().eq_ignore_ascii_case(family.trim()))
        })
    };
    fonts
        .iter()
        .filter_map(|family| {
            let files: Vec<String> = family
                .files
                .iter()
                .filter(|file| present.contains(&file.path) && holds(&file.path, &family.family))
                .map(|file| file.path.clone())
                .collect();
            (!files.is_empty()).then(|| (family.family.clone(), files))
        })
        .collect()
}

/// Whether the family has a listed file that is gone from disk.
pub(in crate::app::project_tab::fonts) fn family_file_missing(
    family: &ProjectFontFamily,
    missing: &[String],
) -> bool {
    family.files.iter().any(|file| missing.contains(&file.path))
}
