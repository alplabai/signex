//! A Page Options zone count typed without Enter is written with its sheet
//! (#2637): by a save, a tab or project close, an exclude or an export, and
//! when the undocked window that holds it closes. Text that is not a count
//! is never written; it stays in its field, marked, and Messages says so.

use std::path::{Path, PathBuf};

use super::super::super::*;
use crate::panels::SheetFrameEdit;
use signex_i18n::{ids, t};

impl Signex {
    /// Write the typed zone counts of the sheets `matches` picks, from the
    /// main window's Properties and every undocked window's.
    pub(crate) fn commit_zone_drafts_where(&mut self, matches: &dyn Fn(&Path) -> bool) {
        let docs = &mut self.document_view;
        let windows = docs.window_panel_ctx.values_mut();
        let taken: Vec<_> = std::iter::once(&mut docs.panel_ctx.document_options)
            .chain(windows.map(|ctx| &mut ctx.document_options))
            .filter_map(|ui| ui.take_zone_edit(matches))
            .collect();
        for result in taken {
            match result {
                Ok((sheet, edit)) => self.write_zone_edit(&sheet, edit),
                Err((sheet, text)) => self.say_zone_not_written(&sheet, &text),
            }
        }
    }

    /// The sheets with a zone count typed and not written yet, in the main
    /// window's Properties and every undocked window's: a scope (a project,
    /// an export, an exclude) adds them to the sheets it commits.
    pub(crate) fn zone_draft_sheets(&self) -> Vec<PathBuf> {
        let docs = &self.document_view;
        std::iter::once(&docs.panel_ctx)
            .chain(docs.window_panel_ctx.values())
            .filter_map(|ctx| ctx.document_options.zone_draft_sheet())
            .map(Path::to_path_buf)
            .collect()
    }

    /// Write the zone count typed in the Properties of `window`, whose
    /// context is going away (the window closed or was put back). Text that
    /// is not a count moves to the main window's field when that one is
    /// free, so it is not lost with the context.
    pub(crate) fn commit_zone_draft_of_window(&mut self, window: iced::window::Id) {
        let Some(ctx) = self.document_view.window_panel_ctx.get_mut(&window) else {
            return;
        };
        match ctx.document_options.take_zone_edit(&|_| true) {
            Some(Ok((sheet, edit))) => self.write_zone_edit(&sheet, edit),
            Some(Err((sheet, text))) => {
                let kept = ctx.document_options.zone_draft.take();
                self.say_zone_not_written(&sheet, &text);
                let main = &mut self.document_view.panel_ctx.document_options;
                if main.zone_draft.is_none() {
                    main.zone_draft = kept;
                }
            }
            None => {}
        }
    }

    /// One frame edit on `sheet`: the active sheet's through the mutation
    /// gateway, another open sheet's on its own engine. Either is one undo
    /// step there and marks the sheet modified.
    fn write_zone_edit(&mut self, sheet: &Path, edit: SheetFrameEdit) {
        let engine = self.document_state.engines.get(sheet);
        let Some(frame) = engine.map(|e| e.document().frame) else {
            // The shared path says the edit was dropped with the sheet.
            let settings = edit.apply(Default::default());
            self.apply_command_to_sheet(sheet, signex_engine::Command::SetSheetFrame { settings });
            return;
        };
        let command = signex_engine::Command::SetSheetFrame {
            settings: edit.apply(frame),
        };
        if self.document_state.active_path.as_deref() == Some(sheet) {
            self.apply_engine_command(command, false, false);
        } else {
            self.apply_command_to_sheet(sheet, command);
        }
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
}
