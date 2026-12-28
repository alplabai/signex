//! Board strings in the project's fonts (#4383), drawn as the app draws
//! them: the project's font files read through the file port, and which
//! faces a file gives and which one a string takes shared with the app
//! (`pcb_geom::project_faces`, `pcb_geom::project_face_lookup`), so both
//! pick the same face. A family the project does not carry draws in the
//! stroke font and a note says so. Rules: `docs/PCB_TOOLS.md`, "Fonts and
//! inverted strings".

use std::collections::BTreeMap;
use std::sync::Arc;

use pcb_geom::{FaceLookup, ListedFile, ProjectFace, glyph_work, put_glyphs};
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

/// Glyph passes a board may take: each draws at least one string, so a
/// board with more strings than this keeps the rest in the stroke font.
const MAX_GLYPH_PASSES: usize = 64;

/// A listed font file: its faces and the families (lower case) the
/// project lists it under.
type Listed = (Vec<ProjectFace>, Vec<String>);

/// Give `board`'s strings in a project font their glyphs; `notes` say
/// which families draw in the stroke font, and which strings drew none.
/// The app spreads the work over updates; here the passes run until none
/// is owed.
pub(crate) fn fill_board_glyphs(
    files: &dyn ProjectFiles,
    project: &Project,
    board: &mut PcbBoard,
    notes: &mut Vec<String>,
) {
    let listed = project_files(files, project);
    // Each pass looks every string up again, so the same note would come
    // from every pass: each is said once, in the order first met.
    let mut said: Vec<String> = Vec::new();
    let mut say = |note: String| {
        if !said.contains(&note) {
            said.push(note);
        }
    };
    let mut owed = false;
    for _ in 0..MAX_GLYPH_PASSES {
        let work = glyph_work(board, |wanted| -> FaceLookup<'_> {
            let of = (listed.values()).map(|(faces, names)| ListedFile {
                faces,
                listed: names,
            });
            pcb_geom::project_face_lookup(of, wanted)
        });
        for wanted in &work.missing {
            let family = spelled(board, &wanted.family);
            say(format!(
                "signex-batch: board strings in {family} are drawn in the stroke font: the font is not in the project's fonts"
            ));
        }
        for (id, fault) in &work.faults {
            say(format!(
                "signex-batch: board string {id} is drawn in the stroke font: its font drew no glyphs ({fault})"
            ));
        }
        owed = work.deferred;
        put_glyphs(board, work.updates);
        if !owed {
            break;
        }
    }
    notes.extend(said);
    if owed {
        notes.push(format!(
            "signex-batch: board strings past {MAX_GLYPH_PASSES} glyph passes are drawn in the stroke font"
        ));
    }
}

/// The project's listed font files, by path, read within the same caps as
/// the app's read. A file that cannot be read or is no font gives no
/// faces: its families are then missing.
fn project_files(files: &dyn ProjectFiles, project: &Project) -> BTreeMap<String, Listed> {
    let fonts = project.data.project_fonts().unwrap_or_default();
    let mut listed: BTreeMap<String, Listed> = BTreeMap::new();
    let (mut count, mut total) = (0usize, 0u64);
    for family in &fonts {
        for file in &family.files {
            let name = pcb_geom::listed_family(&family.family);
            if let Some((_, names)) = listed.get_mut(&file.path) {
                names.push(name);
                continue;
            }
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
                return listed;
            }
            let faces = pcb_geom::project_faces(&file.path, Arc::new(bytes));
            listed.insert(file.path.clone(), (faces, vec![name]));
        }
    }
    listed
}

/// `family` (lower case) as a string on `board` spells it.
fn spelled(board: &PcbBoard, family: &str) -> String {
    (board.texts.iter())
        .filter_map(|text| text.face.family())
        .find(|named| named.to_lowercase() == family)
        .unwrap_or(family)
        .to_string()
}
