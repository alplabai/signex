//! A part's fit in the active variant from the canvas (#3137, mockup rows
//! 208 and 209), one step of the General history through the section
//! commands the Variant Manager's fit cells run.
//!
//! - In variant ▸ Fitted / Not fitted on a sheet that is not repeated set
//!   the one selected part.
//! - `toggle_part_fit` (`Shift+N` in Signex Standard) toggles every selected
//!   part: all of them leave the variant, unless every one is already not
//!   fitted, when all come back (Caner, 2026-11-30). On a repeated sheet each
//!   part's copies are the ones its first Not fitted row sets: the shown
//!   channel's, or every channel's on Editor. On a board it toggles the
//!   parts of the selected footprints (`board_fit`, #3371).
//!
//! In Base, off a project, without a part selected or before a compile on a
//! repeated sheet nothing changes and Messages says why; so too while the
//! project is not of one state after a branch switch.

use std::path::{Path, PathBuf};

use iced::Task;
use signex_engine::ProjectSectionCommand;
use signex_i18n::{MessageId, RenderTranslatable as _, menu_ids, t};
use signex_types::project::{PartRef, VariantSettings, is_base_variant};
use signex_types::schematic::{InstancePath, SchematicSheet, SelectedKind, Symbol};

use super::open::placed_part_ref;
use crate::app::handlers::placed_part::selected_placed_symbol;
use crate::app::state::ProjectId;
use crate::app::state::reads::ProjectReads;
use crate::app::{Message, Signex};
use crate::panels::compiled_design::ChannelStripView;

/// Where a fit edit from a window lands: the window, the sheet it shows,
/// the sheet's project and that project's active variant (never Base).
struct FitTarget {
    window: iced::window::Id,
    path: PathBuf,
    project: ProjectId,
    variant: String,
}

impl Signex {
    /// The part selected in `window` (`None`: the main window) fitted or
    /// not in the active variant; a refusal is a Messages line.
    pub(crate) fn fit_selected_part(
        &mut self,
        fitted: bool,
        window: Option<iced::window::Id>,
    ) -> Task<Message> {
        let done = self.set_selected_part_fit(fitted, window);
        self.report_fit(done)
    }

    /// Every part selected in `window` (`None`: the main window) toggled in
    /// the active variant; a refusal is a Messages line.
    pub(crate) fn toggle_selected_parts_fit(
        &mut self,
        window: Option<iced::window::Id>,
    ) -> Task<Message> {
        let done = self.toggle_selection_fit(window);
        self.report_fit(done)
    }

    fn report_fit(&mut self, done: Result<(), String>) -> Task<Message> {
        if let Err(why) = done {
            let line = t!(
                self.ui_state.i18n,
                menu_ids::CTX_IN_VARIANT_FIT_REFUSED,
                "why" => why
            );
            crate::diagnostics::log_worded_warning(line.into_string());
        }
        // The menu dispatcher runs no `finish_update`: show the line now.
        self.sync_diagnostics_panel_ctx();
        Task::none()
    }

    fn said(&self, id: MessageId) -> String {
        self.ui_state.i18n.message_plain(id, &[])
    }

    /// Where a fit edit in `window` lands, or why it cannot.
    fn fit_target(&self, window: Option<iced::window::Id>) -> Result<FitTarget, String> {
        let no_project = || self.said(menu_ids::CTX_IN_VARIANT_NO_PROJECT);
        let window = window
            .or(self.ui_state.main_window_id)
            .ok_or_else(no_project)?;
        let path = self
            .document_state
            .sheet_path_for_window(window, &self.ui_state)
            .cloned()
            .ok_or_else(no_project)?;
        let (project, variant) = self.fit_project_of(&path)?;
        Ok(FitTarget {
            window,
            path,
            project,
            variant,
        })
    }

    /// The project of the document at `path` and its active variant, or
    /// why a fit cannot be set there (no project, or Base).
    pub(super) fn fit_project_of(&self, path: &Path) -> Result<(ProjectId, String), String> {
        let project = self
            .document_state
            .document_project(path)
            .ok_or_else(|| self.said(menu_ids::CTX_IN_VARIANT_NO_PROJECT))?;
        let variant = project.data.active_variant_name().to_string();
        if is_base_variant(&variant) {
            return Err(self.said(menu_ids::CTX_IN_VARIANT_IN_BASE));
        }
        Ok((project.id, variant))
    }

    /// Set the fit of the one selected part, or say why it cannot be set.
    fn set_selected_part_fit(
        &mut self,
        fitted: bool,
        window: Option<iced::window::Id>,
    ) -> Result<(), String> {
        let target = self.fit_target(window)?;
        // These rows set a plain sheet's part; a repeated sheet's copies are
        // set through its channel rows.
        if !self.sheet_channels(&target.path).is_empty() {
            return Err(self.copies_not_listed(&target.path));
        }
        let placement = self
            .shown_placement(&target.path)
            .unwrap_or_else(InstancePath::root);
        let engine = self
            .document_state
            .engine_for_window(target.window, &self.ui_state);
        let canvas = self.interaction_state.canvas_for_window(target.window);
        let Some(part) = engine.and_then(|engine| {
            let symbol = selected_placed_symbol(engine, canvas)?;
            Some(placed_part_ref(engine.document(), symbol, &placement))
        }) else {
            return Err(self.said(menu_ids::CTX_IN_VARIANT_ONE_PART));
        };
        let command = ProjectSectionCommand::SetVariantPartFit {
            variant: target.variant,
            designator: part.designator,
            part: part.part,
            fitted: Some(fitted),
        };
        self.apply_fit(target.project, &command, ProjectReads::Sheets)
    }

    /// Toggle every selected part as one step: mixed or all fitted leave the
    /// variant, all not fitted come back.
    fn toggle_selection_fit(&mut self, window: Option<iced::window::Id>) -> Result<(), String> {
        if let Some(selection) = self.board_selection_in(window) {
            let (project, variant) = self.fit_project_of(&selection.path)?;
            let fits = self.board_part_fits(&selection);
            if fits.is_empty() {
                return Err(self.said(menu_ids::CTX_IN_VARIANT_NO_PART));
            }
            // The parts are those of the board's footprints, so a board left
            // behind a branch switch refuses too.
            return self.apply_toggle(project, variant, fits, ProjectReads::SheetsAndBoards);
        }
        let target = self.fit_target(window)?;
        let fits = self.selected_part_fits(&target)?;
        self.apply_toggle(target.project, target.variant, fits, ProjectReads::Sheets)
    }

    /// Toggle `fits` in `variant` as one step: all fitted or mixed leave the
    /// variant, all not fitted come back. `reads`: the documents the
    /// selection rests on.
    fn apply_toggle(
        &mut self,
        project: ProjectId,
        variant: String,
        fits: Vec<(PartRef, bool)>,
        reads: ProjectReads,
    ) -> Result<(), String> {
        let fitted = fits.iter().all(|(_, is_fitted)| !is_fitted);
        let command = ProjectSectionCommand::SetVariantPartsFit {
            variant,
            parts: fits.into_iter().map(|(part, _)| part).collect(),
            fitted: Some(fitted),
        };
        self.apply_fit(project, &command, reads)
    }

    fn apply_fit(
        &mut self,
        project: ProjectId,
        command: &ProjectSectionCommand,
        reads: ProjectReads,
    ) -> Result<(), String> {
        (self.document_state.refuse_unsettled_edit_by(project, reads))
            .map_err(|why| why.localized(&self.ui_state.i18n).into_string())?;
        self.apply_project_section(project, command)
            .map(|_| ())
            .map_err(|problem| problem.to_string())
    }

    /// Each part selected in the target's window, once, with whether the
    /// variant fits it now: on a repeated sheet the copies the key sets, else
    /// the part on the sheet.
    fn selected_part_fits(&self, target: &FitTarget) -> Result<Vec<(PartRef, bool)>, String> {
        let no_part = || self.said(menu_ids::CTX_IN_VARIANT_NO_PART);
        let not_listed = || self.copies_not_listed(&target.path);
        let project = self
            .document_state
            .project_by_id(target.project)
            .ok_or_else(|| self.said(menu_ids::CTX_IN_VARIANT_NO_PROJECT))?;
        let settings = &project.data.variant_settings;
        let variant = Some(target.variant.as_str());
        let engine = self
            .document_state
            .engine_for_window(target.window, &self.ui_state)
            .ok_or_else(no_part)?;
        let sheet = engine.document();
        let canvas = self.interaction_state.canvas_for_window(target.window);
        let strip = self
            .document_view
            .panel_ctx
            .compiled_design
            .strip
            .as_ref()
            .filter(|strip| strip.sheet == target.path);
        // On Editor the key sets every channel's copy, which a compile that
        // could not read a sheet may not list (#4221).
        if strip.is_some_and(|strip| strip.active.is_none()) && self.compile_left_sheets_unread() {
            return Err(self.said(menu_ids::CTX_IN_VARIANT_SHEETS_UNREAD));
        }
        // The strip describes only the main window's sheet: a repeated sheet
        // in another window or pane has no copies to set (#3137).
        let is_repeated = strip.is_some() || !self.sheet_channels(&target.path).is_empty();
        let placement = self
            .shown_placement(&target.path)
            .unwrap_or_else(InstancePath::root);
        let mut fits: Vec<(PartRef, bool)> = Vec::new();
        let selected = canvas
            .selected
            .iter()
            .filter(|item| item.kind == SelectedKind::Symbol);
        for item in selected {
            let Some(symbol) = sheet
                .symbols
                .iter()
                .find(|symbol| symbol.uuid == item.uuid && !symbol.is_power)
            else {
                continue;
            };
            let found = match strip {
                Some(strip) => copy_fits(strip, symbol, settings, variant),
                None if is_repeated => None,
                None => {
                    let fit = plain_fit(sheet, symbol, &placement, settings, variant);
                    Some(vec![fit])
                }
            };
            for (part, is_fitted) in found.ok_or_else(not_listed)? {
                if !fits.iter().any(|(known, _)| *known == part) {
                    fits.push((part, is_fitted));
                }
            }
        }
        if fits.is_empty() {
            return Err(no_part());
        }
        Ok(fits)
    }

    /// Why no copy of the repeated sheet at `path` can be set: before a
    /// compile when the main window's channel strip describes the sheet,
    /// else because only that strip lists the copies (an undocked window or
    /// another pane).
    fn copies_not_listed(&self, path: &Path) -> String {
        let strip = self.document_view.panel_ctx.compiled_design.strip.as_ref();
        if strip.is_some_and(|strip| strip.sheet == path) {
            self.said(menu_ids::CTX_IN_VARIANT_COMPILE_FIRST)
        } else {
            self.said(menu_ids::CTX_IN_VARIANT_MAIN_WINDOW)
        }
    }
}

/// The part `symbol` belongs to on a sheet that is not repeated, with
/// whether `variant` fits it, as the BOM decides it.
fn plain_fit(
    sheet: &SchematicSheet,
    symbol: &Symbol,
    placement: &InstancePath,
    settings: &VariantSettings,
    variant: Option<&str>,
) -> (PartRef, bool) {
    let part = placed_part_ref(sheet, symbol, placement);
    let units: Vec<&Symbol> = part.part.as_ref().map_or_else(Vec::new, |link| {
        sheet
            .symbols
            .iter()
            .filter(|unit| link.units.contains(&unit.uuid))
            .collect()
    });
    let is_fitted = signex_output::placed_part_fitted(settings, variant, part.placed(), &units);
    (part, is_fitted)
}

/// The copies of `symbol` the key sets on a repeated sheet (the shown
/// channel's, or every channel's on Editor), each with whether `variant`
/// fits it: the variant's own fit, else the one the strip lists. `None`
/// before a compile, when the strip lists no copies.
fn copy_fits(
    strip: &ChannelStripView,
    symbol: &Symbol,
    settings: &VariantSettings,
    variant: Option<&str>,
) -> Option<Vec<(PartRef, bool)>> {
    let copies = strip.copies_of(symbol.uuid);
    if copies.all.is_empty() {
        return None;
    }
    let parts = match copies.shown {
        Some((_, shown)) => vec![shown],
        None => copies.all,
    };
    let fits = parts
        .into_iter()
        .map(|part| {
            let own = settings
                .part(variant, part.placed())
                .and_then(|own| own.fitted);
            let listed = strip
                .tabs
                .iter()
                .flat_map(|tab| &tab.fits)
                .find(|fit| fit.part == part)
                .is_none_or(|fit| fit.is_fitted);
            (part, own.unwrap_or(listed))
        })
        .collect();
    Some(fits)
}
