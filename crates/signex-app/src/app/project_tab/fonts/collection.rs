//! Loading a font collection (`.ttc`) face by face (#3453). The font system
//! takes whole files, and a whole collection would register every family in
//! it, listed or not. So each face the project lists is cut out as a
//! standalone single-face font, and only those reach the font system. The
//! cut and the names it reads are `signex_output::project_font_check`'s,
//! shared with `signex-batch` (#4480); what the font system already holds
//! is read here. Rules: `docs/PROJECT_TAB.md`, "Fonts".

pub(super) use signex_output::project_font_check::collection::is_collection;
#[cfg(test)]
pub(super) use signex_output::project_font_check::collection::{
    CutRefusal, FaceFile, MAX_COLLECTION_ENTRIES, MAX_FACES_PER_COLLECTION, faces_to_load,
    header_fits, listed_face_names, registered_families, single_face,
};
use signex_output::project_font_check::collection::{is_listed, names_listed};

use crate::fonts::project_fonts::{LoadedContent, LoadedFace};

/// Whether a file already in the font system lacks a family the project
/// lists for it: another project loaded a collection for other families, so
/// it is read again and the missing faces are loaded (#3453). Decided on the
/// names, not the extension: Add font file keeps the source's extension, so
/// a collection may be stored as `.ttf`.
pub(super) fn lacks_listed_face(listed: &[&str], content: &LoadedContent) -> bool {
    listed.iter().any(|family| {
        !content
            .families
            .iter()
            .any(|name| is_listed(&[*family], name))
    })
}

/// The bytes of the faces in `faces` that were cut out of a collection and
/// name a family in `listed`: what a project listing them is charged on top
/// of the file, whichever read cut them.
pub(super) fn listed_cut_bytes(faces: &[LoadedFace], listed: &[&str]) -> u64 {
    (faces.iter())
        .filter(|face| names_listed(&face.families, listed))
        .map(|face| face.cut_bytes)
        .sum()
}
