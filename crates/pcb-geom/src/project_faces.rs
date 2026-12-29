//! The faces of a project's font files that board strings are drawn in
//! (#4383): one rule, read by the app and by `signex-batch`, so both pick
//! the same face for the same project. A board string draws from the
//! project's own file even when the same family is installed, bundled or
//! held by another open project (maintainer decision of 2026-12-28);
//! schematic text keeps the fonts tab's own checks. Rules:
//! `docs/PCB_TOOLS.md`, "Fonts and inverted strings".

use std::sync::Arc;

use signex_types::project::is_named_by_content_hash;

use crate::board_text_glyphs::{FaceBytes, FaceLookup, FaceWanted, pick_face};

/// Most faces of one font collection board strings read.
pub const MAX_FACES_PER_FILE: u32 = 64;

/// One face of a project font file, with the family names it registers.
#[derive(Debug, Clone)]
pub struct ProjectFace {
    /// The family names the face itself registers, trimmed, lower case.
    pub families: Vec<String>,
    pub face: FaceBytes,
}

/// The faces of the font file at `path` (relative to the project, as its
/// font list names it) that board strings may be drawn in. None when the
/// file is not named by the hash of its `bytes`; a face that is no font,
/// or registers no family name, is left out. One without TrueType outlines
/// is kept, so a string asking for it is told why it is not drawn. Every
/// face of a collection is read, each at its own index; a collection whose
/// header counts more faces than the file holds gives none.
pub fn project_faces(path: &str, bytes: Arc<Vec<u8>>) -> Vec<ProjectFace> {
    if !is_named_by_content_hash(path, &bytes) || !crate::font_face::collection_offsets_fit(&bytes)
    {
        return Vec::new();
    }
    let count = ttf_parser::fonts_in_collection(&bytes)
        .unwrap_or(1)
        .min(MAX_FACES_PER_FILE);
    (0..count)
        .filter_map(|index| {
            let families = registered_families(&bytes, index);
            if families.is_empty() {
                return None;
            }
            let face = FaceBytes::read(path, Arc::clone(&bytes), index).ok()?;
            Some(ProjectFace { families, face })
        })
        .collect()
}

/// The family names the face at `index` of `bytes` registers: its family
/// and typographic family names, in every language the file carries.
fn registered_families(bytes: &[u8], index: u32) -> Vec<String> {
    let Some(face) = crate::font_face::parse_face(bytes, index) else {
        return Vec::new();
    };
    let family_ids = [
        ttf_parser::name_id::FAMILY,
        ttf_parser::name_id::TYPOGRAPHIC_FAMILY,
    ];
    // Bounded for a hostile file: only short records are decoded, and a
    // face keeps a handful of distinct names.
    let mut names = std::collections::BTreeSet::new();
    let records = (face.names().into_iter())
        .filter(|name| family_ids.contains(&name.name_id))
        .filter(|name| name.name.len() <= MAX_NAME_RECORD_BYTES)
        .take(MAX_NAME_RECORDS);
    for record in records {
        let Some(name) = record.to_string() else {
            continue;
        };
        let name = name.trim().to_lowercase();
        if !name.is_empty() {
            names.insert(name);
        }
        if names.len() >= MAX_FAMILY_NAMES {
            break;
        }
    }
    names.into_iter().collect()
}

/// The longest family name record read, bytes (UTF-16: 128 characters).
const MAX_NAME_RECORD_BYTES: usize = 256;
/// The family name records read per face.
const MAX_NAME_RECORDS: usize = 256;
/// The distinct family names kept per face.
const MAX_FAMILY_NAMES: usize = 32;

/// One font file of a project's list as board strings read it.
#[derive(Debug, Clone, Copy)]
pub struct ListedFile<'a> {
    /// The file's faces ([`project_faces`]).
    pub faces: &'a [ProjectFace],
    /// The families the project lists the file under, trimmed, lower case.
    pub listed: &'a [String],
}

/// The face a `wanted` string is drawn in from the project's `files`: a
/// face the project lists for its family that registers the family itself,
/// as [`pick_face`] chooses by slant and weight, between equals the first
/// by file and index. Missing when no file has one.
pub fn project_face_lookup<'a>(
    files: impl IntoIterator<Item = ListedFile<'a>>,
    wanted: &FaceWanted,
) -> FaceLookup<'a> {
    let mut faces: Vec<&FaceBytes> = (files.into_iter())
        .filter(|file| file.listed.contains(&wanted.family))
        .flat_map(|file| file.faces.iter())
        .filter(|face| face.families.contains(&wanted.family))
        .map(|face| &face.face)
        .collect();
    // The order the files were found in decides nothing.
    faces.sort_by(|a, b| a.id().cmp(b.id()));
    faces.dedup_by(|a, b| a.id() == b.id());
    pick_face(&faces, wanted).map_or(FaceLookup::Missing, FaceLookup::Ready)
}

/// `family` as a project font list key: trimmed, lower case.
pub fn listed_family(family: &str) -> String {
    family.trim().to_lowercase()
}

#[cfg(test)]
#[path = "project_faces_tests.rs"]
mod tests;
