//! The active sheet's frame and title block for the canvas (#1079).
//!
//! Lowered with `signex_output::template::lower_sheet_frame`, the lowering
//! the PDF export uses, from the sheet's own template (#3510) and with the
//! same title-block values, so the canvas shows the sheet as it prints.

use crate::canvas::SpecialStrings;
use signex_output::template::{FramePrimitive, lower_sheet_frame};

use super::super::*;

impl Signex {
    /// Re-lower the active canvas's frame for its current paper, clearing the
    /// background cache only when the frame changed.
    pub(crate) fn refresh_canvas_sheet_frame(&mut self) {
        refresh_canvas_sheet_frame(self)
    }

    /// Frame + title block for the active schematic on a `w` × `h` mm sheet.
    /// Empty when no schematic is active.
    pub(crate) fn sheet_frame_for_active(&self, w_mm: f32, h_mm: f32) -> Vec<FramePrimitive> {
        sheet_frame_for_active(self, w_mm, h_mm)
    }

    /// What `${TOKEN}` special strings resolve to on the schematic at `path`;
    /// `None` when `path` has no open engine. The title block and every text
    /// item of the canvas read this, as the PDF and SVG read the same values.
    pub(crate) fn special_strings_for_path(
        &self,
        path: &std::path::Path,
    ) -> Option<SpecialStrings> {
        special_strings_for_path(self, path)
    }

    /// The sheet's title block with its uncommitted drafts laid over it, so
    /// a field shows on the canvas while it is typed (#2027). An empty draft
    /// clears the field, as its commit would.
    fn title_block_with_drafts(
        &self,
        path: &std::path::Path,
        engine: &signex_engine::Engine,
    ) -> std::collections::HashMap<String, String> {
        title_block_with_drafts(self, path, engine)
    }

    /// Frame + title block for the schematic at `path` on a `w` × `h` mm
    /// sheet. Empty when `path` has no open engine.
    pub(crate) fn sheet_frame_for_path(
        &self,
        path: &std::path::Path,
        w_mm: f32,
        h_mm: f32,
    ) -> Vec<FramePrimitive> {
        sheet_frame_for_path(self, path, w_mm, h_mm)
    }
}

fn refresh_canvas_sheet_frame(app: &mut Signex) {
    let canvas = app.interaction_state.active_canvas();
    let (w, h) = (canvas.paper_width_mm, canvas.paper_height_mm);
    let mut frame = app.sheet_frame_for_active(w, h);
    // The off-sheet cross references (#1273) draw with the frame.
    if let Some(path) = app.sheet_in_view() {
        frame.extend(app.cross_ref_frame_text(path));
    }
    let special = app
        .sheet_in_view()
        .and_then(|path| app.special_strings_for_path(path));
    let canvas = app.interaction_state.active_canvas_mut();
    if canvas.sheet_frame != frame {
        canvas.sheet_frame = frame;
        canvas.clear_bg_cache();
    }
    // Text notes draw from the content scene, so a change of what the
    // tokens resolve to redraws it.
    if canvas.special_strings != special {
        canvas.special_strings = special;
        canvas.clear_content_cache();
    }
}

fn sheet_frame_for_active(app: &Signex, w_mm: f32, h_mm: f32) -> Vec<FramePrimitive> {
    match app.sheet_in_view() {
        Some(path) => app.sheet_frame_for_path(path, w_mm, h_mm),
        None => Vec::new(),
    }
}

fn special_strings_for_path(app: &Signex, path: &std::path::Path) -> Option<SpecialStrings> {
    let document_state = &app.document_state;
    let engine = document_state.engines.get(path)?;
    let project = document_state.document_project(path);
    let (sheet_number, sheet_count) = match project {
        Some(project) => project_sheet_position(project, path),
        None => loose_sheet_position(document_state, path, app.sheet_in_view()),
    };
    let mut metadata = crate::app::handlers::menu::export::export_metadata_with(
        project,
        &app.title_block_with_drafts(path, engine),
    );
    // The sheet's variables shadow the project's (#1987).
    metadata.sheet_variables = engine.document().variables.clone();
    // The clock and file times the computed tokens show, as kept in state.
    metadata.document_facts = document_state.times.facts();
    Some(SpecialStrings::of_file(
        metadata,
        path,
        sheet_number,
        sheet_count,
    ))
}

fn title_block_with_drafts(
    app: &Signex,
    path: &std::path::Path,
    engine: &signex_engine::Engine,
) -> std::collections::HashMap<String, String> {
    let mut title_block = engine.document().title_block.clone();
    for draft in app.document_view.drafts.title_blocks() {
        if draft.sheet == path {
            title_block.insert(draft.field.key().to_string(), draft.text.trim().to_string());
        }
    }
    title_block
}

fn sheet_frame_for_path(
    app: &Signex,
    path: &std::path::Path,
    w_mm: f32,
    h_mm: f32,
) -> Vec<FramePrimitive> {
    let (Some(engine), Some(special)) = (
        app.document_state.engines.get(path),
        app.special_strings_for_path(path),
    ) else {
        return Vec::new();
    };
    // The sheet's template (#3510), as the PDF prints it.
    let sheet = engine.document();
    let template = app.ui_state.sheet_templates.for_sheet(sheet);
    let (frame, title_block) = template.sheet_frame(&sheet.frame);
    lower_sheet_frame(
        f64::from(w_mm),
        f64::from(h_mm),
        &frame,
        title_block,
        |text| special.resolve(text),
    )
}

/// `(number, count)` of the sheet at `path` in its project's sheet list,
/// numbered as the PDF export numbers its pages. `None` when the sheet is
/// not in that list (a hierarchical child, say): the export has no page
/// number for it either, and a guess would be another sheet's number.
fn project_sheet_position(
    project: &crate::app::state::LoadedProject,
    path: &std::path::Path,
) -> (Option<usize>, usize) {
    let fold = crate::app::state::project_case::fold_of(Some(project));
    let key = crate::app::state::scope::path_key_with(path, fold);
    let dir = project.path.parent().unwrap_or(std::path::Path::new(""));
    let sheets = &project.data.sheets;
    let number = sheets
        .iter()
        .position(|s| crate::app::state::scope::path_key_with(&dir.join(&s.filename), fold) == key)
        .map(|i| i + 1);
    (number, sheets.len().max(1))
}

/// `(number, count)` of a loose sheet among the open loose sheets, in the
/// order the PDF export prints them: `in_view` first, the rest by path.
fn loose_sheet_position(
    document_state: &crate::app::state::DocumentState,
    path: &std::path::Path,
    in_view: Option<&std::path::Path>,
) -> (Option<usize>, usize) {
    let mut paths = document_state.unowned_engine_paths();
    paths.sort_by_key(|p| Some(p.as_path()) != in_view);
    let number = paths.iter().position(|p| p == path).map(|i| i + 1);
    (number, paths.len().max(1))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::loose_sheet_position;
    use crate::app::handlers::menu::export::tests::{app_workspace, open_with, sheet_with_net};

    #[test]
    fn loose_sheets_are_numbered_from_the_one_in_view() {
        let mut app = app_workspace("/w/listed", &["top.snxsch"]);
        let (a, b) = (
            Path::new("/w/loose/a.snxsch"),
            Path::new("/w/loose/b.snxsch"),
        );
        for path in [a, b] {
            open_with(
                &mut app.document_state,
                path,
                sheet_with_net("R1", "N", &[]),
            );
        }
        let number = |of: &Path, in_view| loose_sheet_position(&app.document_state, of, in_view);

        assert_eq!(number(a, Some(b)), (Some(2), 2));
        assert_eq!(number(b, Some(b)), (Some(1), 2));
        assert_eq!(number(a, None), (Some(1), 2), "by path without one");
    }
}
