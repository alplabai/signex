//! Whether a font file read from the project's folder may load (#3358):
//! its names, the names the project lists it under, and its file name.

use signex_i18n::{Translatable, ids};

use crate::app::project_tab::fonts::collection::names_listed;

/// Why a font whose faces register `faces` may not load for a file the
/// project lists under `listed`, if it may not. Any reserved name refuses it,
/// wherever in the name table it sits, in every face. At least one face must
/// name a family the project lists (a face may carry a style-qualified name
/// besides its family): a single-face file must name one, and a collection
/// listed under some of its families loads for those faces only, the others
/// skipped ([`listed_face_names`]; Caner, 2026-12-02, #3401 Q12).
///
/// [`listed_face_names`]: crate::app::project_tab::fonts::collection::listed_face_names
pub(super) fn judge(
    faces: &[Vec<String>],
    listed: &[&str],
    is_reserved: &dyn Fn(&str) -> bool,
) -> Option<Translatable> {
    if faces.is_empty() {
        return Some(Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_UNREADABLE));
    }
    if let Some(name) = faces.iter().flatten().find(|name| is_reserved(name)) {
        return Some(
            Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_RESERVED)
                .arg("family", name.trim().to_string()),
        );
    }
    if faces.iter().any(|face| names_listed(face, listed)) {
        return None;
    }
    Some(
        Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_WRONG_FAMILY)
            .arg("found", faces[0].first().cloned().unwrap_or_default()),
    )
}

/// Why a file whose family name records go past the bounds is refused: the
/// font system would register names the read never saw (#4393).
pub(super) fn names_cut_refusal() -> Translatable {
    Translatable::new(ids::PROJECT_FONTS_NOT_LOADED_NAMES_CUT)
        .arg("names", pcb_geom::MAX_FAMILY_NAMES)
        .arg("records", pcb_geom::MAX_NAME_RECORDS)
        .arg("bytes", pcb_geom::MAX_NAME_RECORD_BYTES)
}

/// Whether the file name of `path` is the SHA-256 of `bytes`.
pub(super) fn is_named_by_hash(path: &str, bytes: &[u8]) -> bool {
    signex_types::project::is_named_by_content_hash(path, bytes)
}
