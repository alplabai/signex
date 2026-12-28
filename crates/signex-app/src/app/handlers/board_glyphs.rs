//! The TrueType glyphs of the open boards' strings (#4383), worked out at
//! the end of every update that changed a board or the project fonts. The
//! faces come from the project fonts the project's own font read kept
//! (`state/board_faces.rs`), so nothing here reads a file. A family the
//! project does not carry draws in the stroke font, said once per board
//! in Messages. Rules: `docs/PCB_TOOLS.md`, "Board text fonts".

use std::path::{Path, PathBuf};

use pcb_geom::{FaceLookup, glyph_work};
use signex_i18n::{ids, t};

use crate::app::Signex;

impl Signex {
    /// Work out the glyphs every open board owes.
    pub(crate) fn sync_board_glyphs(&mut self) {
        sync_board_glyphs(self)
    }
}

fn sync_board_glyphs(app: &mut Signex) {
    let paths: Vec<PathBuf> = app.document_state.boards.keys().cloned().collect();
    for path in paths {
        sync_board(app, &path);
    }
}

fn sync_board(app: &mut Signex, path: &Path) {
    let docs = &app.document_state;
    let Some(engine) = docs.board_engine(path) else {
        return;
    };
    let revision = engine.revision();
    if !docs.board_faces.is_due(path, revision) {
        return;
    }
    // A board in no project, or in one that lists no fonts, has none to
    // wait for: its families are missing at once.
    let project = docs.board_project(path, None);
    let lists_fonts = |p: &&crate::app::state::LoadedProject| {
        !p.data.project_fonts().unwrap_or_default().is_empty()
    };
    let project_dir = project.filter(lists_fonts).map(|p| p.dir().to_path_buf());
    let faces = &docs.board_faces;
    let work = glyph_work(engine.board(), |wanted| -> FaceLookup<'_> {
        faces.lookup(project_dir.as_deref(), wanted)
    });
    let families: Vec<String> = (engine.board().texts.iter())
        .filter_map(|text| text.face.family().map(str::to_string))
        .collect();
    let faults: Vec<(String, String, String)> = (work.faults.iter())
        .map(|(id, fault)| {
            let family = (engine.board().texts.iter())
                .find(|text| text.uuid == *id)
                .and_then(|text| text.face.family())
                .unwrap_or_default();
            (id.to_string(), family.to_string(), fault.to_string())
        })
        .collect();
    app.document_state.set_board_glyphs(path, work.updates);
    let revision = (app.document_state.board_engine(path)).map_or(revision, |e| e.revision());
    app.document_state.board_faces.note_synced(path, revision);
    for wanted in &work.missing {
        // Said in the family's own spelling, as the string names it.
        let family = (families.iter())
            .find(|f| f.trim().to_lowercase() == wanted.family)
            .cloned()
            .unwrap_or_else(|| wanted.family.clone());
        say_missing(app, path, &family);
    }
    for (id, family, why) in faults {
        say_failed(app, path, &id, &family, &why);
    }
}

fn say_missing(app: &mut Signex, board: &Path, family: &str) {
    let key = family.trim().to_lowercase();
    if !app
        .document_state
        .board_faces
        .first_missing_note(board, &key)
    {
        return;
    }
    let i18n = &app.ui_state.i18n;
    let line = t!(i18n, ids::PCB_BOARD_TEXT_FONT_MISSING, "family" => family.to_string());
    crate::diagnostics::log_warning(line.into_string());
}

fn say_failed(app: &mut Signex, board: &Path, id: &str, family: &str, why: &str) {
    if !app.document_state.board_faces.first_missing_note(board, id) {
        return;
    }
    let i18n = &app.ui_state.i18n;
    let line = t!(
        i18n,
        ids::PCB_BOARD_TEXT_FONT_FAILED,
        "id" => id.to_string(),
        "family" => family.to_string(),
        "why" => why.to_string()
    );
    crate::diagnostics::log_warning(line.into_string());
}

#[cfg(test)]
#[path = "board_glyphs_tests.rs"]
mod tests;
