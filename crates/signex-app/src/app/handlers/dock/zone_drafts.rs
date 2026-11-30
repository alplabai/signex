//! A Page Options zone count typed without Enter is written with its sheet
//! (#2637): by a save, a tab or project close, an exclude or an export, and
//! when the undocked window that holds it closes. Text that is not a count
//! is never written; it stays in its field, marked, and Messages says so.

use std::path::{Path, PathBuf};

use super::super::super::*;
use crate::panels::{DocumentOptionsUi, SheetFrameEdit, ZoneTake};
use signex_i18n::{ids, t};

impl Signex {
    /// Write the typed zone counts of the sheets `matches` picks, from the
    /// main window's Properties and every undocked window's.
    ///
    /// Run inside `run_in_window`, the main window's context sits in a local
    /// and is not seen here: main's count for another sheet waits for a
    /// commit run outside the window. Main's count for the window's own
    /// sheet moved to the window when its context was made.
    pub(crate) fn commit_zone_drafts_where(&mut self, matches: &dyn Fn(&Path) -> bool) {
        let docs = &mut self.document_view;
        let windows = docs.window_panel_ctx.values_mut();
        let taken: Vec<_> = std::iter::once(&mut docs.panel_ctx.document_options)
            .chain(windows.map(|ctx| &mut ctx.document_options))
            .filter_map(|ui| ui.take_zone_edit(matches))
            .collect();
        for result in taken {
            self.write_zone_take(result);
        }
    }

    /// The sheets with a zone count typed and not written yet, in the main
    /// window's Properties and every undocked window's: a scope (a project,
    /// an export) adds them to the sheets it commits, so text that is not a
    /// count is said in Messages.
    pub(crate) fn zone_draft_sheets(&self) -> Vec<PathBuf> {
        self.zone_sheets_by(DocumentOptionsUi::zone_draft_sheet)
    }

    /// [`Self::zone_draft_sheets`] for the counts a save could write only:
    /// the sheets an unsaved-edits prompt lists. Text that is not a count
    /// is not an edit a save keeps.
    pub(crate) fn writable_zone_draft_sheets(&self) -> Vec<PathBuf> {
        self.zone_sheets_by(DocumentOptionsUi::writable_zone_draft_sheet)
    }

    fn zone_sheets_by(&self, sheet_of: fn(&DocumentOptionsUi) -> Option<&Path>) -> Vec<PathBuf> {
        let docs = &self.document_view;
        std::iter::once(&docs.panel_ctx)
            .chain(docs.window_panel_ctx.values())
            .filter_map(|ctx| sheet_of(&ctx.document_options))
            .map(Path::to_path_buf)
            .collect()
    }

    /// The Document Options of the main window's Properties and every
    /// undocked window's.
    fn zone_options_mut(&mut self) -> impl Iterator<Item = &mut DocumentOptionsUi> {
        let docs = &mut self.document_view;
        std::iter::once(&mut docs.panel_ctx.document_options).chain(
            docs.window_panel_ctx
                .values_mut()
                .map(|c| &mut c.document_options),
        )
    }

    /// Drop the zone counts typed on the sheets `matches` picks, unwritten:
    /// a discard throws them away with the sheet's other edits (#3301).
    pub(crate) fn drop_zone_drafts_where(&mut self, matches: &dyn Fn(&Path) -> bool) {
        for options in self.zone_options_mut() {
            options.drop_zone_draft(matches);
        }
    }

    /// Drop the zone counts typed on sheets no engine holds any more: a tab
    /// close or a Discard All took the sheet, so a count left behind would
    /// be logged as dropped by a later Save All, or written into the sheet
    /// when it is opened again (#3320). A parked dirty sheet keeps its count.
    /// Part of [`Self::drop_drafts_of_closed_sheets`].
    pub(super) fn drop_zone_drafts_of_closed_sheets(&mut self) {
        let engines = &self.document_state.engines;
        let closed = |sheet: &Path| !engines.contains_key(sheet);
        let docs = &mut self.document_view;
        let windows = docs.window_panel_ctx.values_mut();
        std::iter::once(&mut docs.panel_ctx.document_options)
            .chain(windows.map(|ctx| &mut ctx.document_options))
            .for_each(|options| options.drop_zone_draft(&closed));
    }

    /// A sheet was renamed or moved: the counts typed on it follow, so its
    /// save writes them (#3301).
    pub(crate) fn rekey_zone_drafts(&mut self, old: &Path, new: &Path) {
        for options in self.zone_options_mut() {
            options.rekey_zone_sheet(old, new);
        }
    }

    /// Write the zone count typed in the Properties of `window`, whose
    /// context is going away (the window closed or was put back).
    pub(crate) fn commit_zone_draft_of_window(&mut self, window: iced::window::Id) {
        let Some(ctx) = self.document_view.window_panel_ctx.get_mut(&window) else {
            return;
        };
        let mut options = std::mem::take(&mut ctx.document_options);
        self.commit_zone_draft_of(&mut options);
        // Put back while the context is still the window's, so the refresh
        // that followed the edit kept the rest of its view state.
        if let Some(ctx) = self.document_view.window_panel_ctx.get_mut(&window) {
            ctx.document_options = options;
        }
    }

    /// Write the zone count typed in `options`, the Properties of a window
    /// context that is going away. Text that is not a count moves to the
    /// main window's field when that one is free, so it is not lost with
    /// the context; text for a sheet that has closed goes with it, as the
    /// close already said it was not written.
    pub(crate) fn commit_zone_draft_of(&mut self, options: &mut DocumentOptionsUi) {
        let Some(result) = options.take_zone_edit(&|_| true) else {
            return;
        };
        let invalid_on = result.as_ref().err().map(|(sheet, _)| sheet.clone());
        let Some(sheet) = invalid_on else {
            self.write_zone_take(result);
            return;
        };
        let kept = options.zone_draft.take();
        if !self.document_state.engines.contains_key(&sheet) {
            return;
        }
        self.write_zone_take(result);
        let main = &mut self.document_view.panel_ctx.document_options;
        if main.zone_draft.is_none() {
            main.zone_draft = kept;
        }
    }

    /// Write one taken count, saying a clamp; or say the text that is not a
    /// count was not written.
    fn write_zone_take(&mut self, result: ZoneTake) {
        match result {
            Ok((sheet, edit, clamped)) => {
                if clamped {
                    self.say_zone_clamped(&sheet);
                }
                self.write_zone_edit(&sheet, edit);
            }
            Err((sheet, text)) => self.say_zone_not_written(&sheet, &text),
        }
    }

    /// One frame edit on `sheet`: the active sheet's through the mutation
    /// gateway, another open sheet's on its own engine. Either is one undo
    /// step there and marks the sheet modified.
    fn write_zone_edit(&mut self, sheet: &Path, edit: SheetFrameEdit) {
        let Some(engine) = self.document_state.engines.get(sheet) else {
            self.say_zone_dropped(sheet);
            return;
        };
        if self.document_state.active_path.as_deref() == Some(sheet) {
            self.apply_sheet_frame_edit(edit);
            return;
        }
        let settings = edit.apply(engine.document().frame);
        self.apply_command_to_sheet(sheet, signex_engine::Command::SetSheetFrame { settings });
    }

    fn say_zone_not_written(&self, sheet: &Path, text: &str) {
        let shown = sheet.display().to_string();
        crate::diagnostics::log_warning(
            t!(self.ui_state.i18n, ids::PROPERTIES_ZONES_NOT_WRITTEN,
                "sheet" => shown.as_str(),
                "text" => text)
            .into_string(),
        );
    }

    /// A clamped count is always the most zones a border has.
    fn say_zone_clamped(&self, sheet: &Path) {
        let shown = sheet.display().to_string();
        let max = signex_types::schematic::MAX_ZONES;
        crate::diagnostics::log_warning(
            t!(self.ui_state.i18n, ids::PROPERTIES_ZONES_CLAMPED_WRITTEN,
                "sheet" => shown.as_str(),
                "max" => i64::from(max),
                "used" => i64::from(max))
            .into_string(),
        );
    }

    fn say_zone_dropped(&self, sheet: &Path) {
        let shown = sheet.display().to_string();
        crate::diagnostics::log_warning(
            t!(self.ui_state.i18n, ids::PROPERTIES_ZONES_DROPPED,
                "sheet" => shown.as_str())
            .into_string(),
        );
    }
}
