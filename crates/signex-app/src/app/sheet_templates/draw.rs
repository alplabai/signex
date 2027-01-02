//! The sheet's template on the canvas and in a PDF (#3510), and the one
//! Messages line for a template nothing has. Rules: `docs/SHEET_TEMPLATES.md`,
//! "Drawing and printing".

use std::collections::HashMap;
use std::path::PathBuf;

use signex_i18n::{ids, t};
use signex_output::ExportContext;
use signex_output::template::Template;

use crate::app::Signex;

impl Signex {
    /// The template of each printed page of `ctx` that names one, for its
    /// PDF or print preview; a page not listed prints the standard frame.
    pub(crate) fn pdf_sheet_templates(&self, ctx: &ExportContext) -> HashMap<PathBuf, Template> {
        let templates = &self.ui_state.sheet_templates;
        (ctx.sheets.iter())
            .filter(|sheet| sheet.schematic.page_template.is_some())
            .map(|sheet| {
                let template = templates.for_sheet(&sheet.schematic).into_owned();
                (sheet.path.clone(), template)
            })
            .collect()
    }

    /// Say once in Messages that the sheet in view names a template no open
    /// library or project holds: the default frame is drawn, and the id is
    /// kept. Runs in `update`, once the listing of the folders in view
    /// landed; a view never logs.
    pub(super) fn note_missing_sheet_template(&mut self) {
        let Some(path) = self.sheet_in_view().map(std::path::Path::to_path_buf) else {
            return;
        };
        let Some(id) = (self.document_state.engines.get(&path))
            .and_then(|engine| engine.document().page_template.clone())
        else {
            return;
        };
        if !self.ui_state.sheet_templates.take_missing_note(&id) {
            return;
        }
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let line = t!(
            self.ui_state.i18n,
            ids::PANELS_PAGE_TEMPLATE_NOT_FOUND,
            "file" => file.to_string(),
            "id" => id.as_str()
        );
        crate::diagnostics::log_worded_warning(line.into_string());
    }
}
