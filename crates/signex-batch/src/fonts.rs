//! Board strings in the project's fonts (#4383), drawn as the app draws
//! them: the project's font files read through the file port, the glyph
//! work and the face pick shared with the app (`pcb_geom::glyph_work`,
//! `pcb_geom::pick_face`). A family the project does not carry draws in the
//! stroke font and a note says so. Rules: `docs/PCB_TOOLS.md`, "Board text
//! fonts".

use std::sync::Arc;

use pcb_geom::{FaceBytes, FaceLookup, glyph_work, pick_face, put_glyphs};
use signex_types::pcb::PcbBoard;
use signex_types::project::{
    MAX_PROJECT_FONT_BYTES, MAX_PROJECT_FONT_FILES, MAX_PROJECT_FONT_TOTAL_BYTES,
    is_project_font_asset_path,
};

use crate::files::ProjectFiles;
use crate::project::Project;

#[cfg(test)]
#[path = "fonts_tests.rs"]
mod tests;

/// Give `board`'s strings in a project font their glyphs; `notes` say
/// which families draw in the stroke font, and which strings drew none.
pub(crate) fn fill_board_glyphs(
    files: &dyn ProjectFiles,
    project: &Project,
    board: &mut PcbBoard,
    notes: &mut Vec<String>,
) {
    let faces = project_faces(files, project);
    let work = glyph_work(board, |wanted| {
        let of: Vec<&FaceBytes> = (faces.iter())
            .filter(|(family, _)| *family == wanted.family)
            .map(|(_, face)| face)
            .collect();
        pick_face(&of, wanted).map_or(FaceLookup::Missing, FaceLookup::Ready)
    });
    for wanted in &work.missing {
        let family = spelled(board, &wanted.family);
        notes.push(format!(
            "signex-batch: board strings in {family} are drawn in the stroke font: the font is not in the project's fonts"
        ));
    }
    for (id, fault) in &work.faults {
        notes.push(format!(
            "signex-batch: board string {id} is drawn in the stroke font: its font drew no glyphs ({fault})"
        ));
    }
    put_glyphs(board, work.updates);
}

/// The faces of the project's font files, by family (lower case), read
/// within the same caps as the app's read. A file that cannot be read or
/// is no font is left out: its family is then missing.
fn project_faces(files: &dyn ProjectFiles, project: &Project) -> Vec<(String, FaceBytes)> {
    let fonts = project.data.project_fonts().unwrap_or_default();
    let mut faces = Vec::new();
    let (mut count, mut total) = (0usize, 0u64);
    for family in &fonts {
        for file in &family.files {
            if !is_project_font_asset_path(&file.path) || count >= MAX_PROJECT_FONT_FILES {
                continue;
            }
            let path = project.dir.join(&file.path);
            if files.escapes_through_symlink(&project.dir, &path) {
                continue;
            }
            let Ok(bytes) = files.read_capped(&path, MAX_PROJECT_FONT_BYTES) else {
                continue;
            };
            count += 1;
            total += bytes.len() as u64;
            if total > MAX_PROJECT_FONT_TOTAL_BYTES {
                return faces;
            }
            if let Ok(face) = FaceBytes::checked(Arc::from(bytes), 0) {
                faces.push((family.family.trim().to_lowercase(), face));
            }
        }
    }
    faces
}

/// `family` (lower case) as a string on `board` spells it.
fn spelled(board: &PcbBoard, family: &str) -> String {
    (board.texts.iter())
        .filter_map(|text| text.face.family())
        .find(|named| named.to_lowercase() == family)
        .unwrap_or(family)
        .to_string()
}
