//! In variant ▸ Fitted / Not fitted on a sheet and `set_part_not_fitted`
//! (#3137, mockup rows 208 and 209): the part selected on the sheet fitted
//! or left out of its project's active variant, one step of the General
//! history, the section command the Variant Manager's fit cell runs. On a
//! repeated sheet it sets the copy the channel tab shows, or every channel's
//! copy on Editor, through the channel fit (`pick_channel_fit`). In Base,
//! off a project, without one part selected or before a compile on a
//! repeated sheet nothing changes and Messages says why.

use iced::Task;
use signex_engine::ProjectSectionCommand;
use signex_i18n::{MessageId, menu_ids, t};
use signex_types::project::is_base_variant;
use signex_types::schematic::InstancePath;

use super::open::placed_part_ref;
use crate::app::handlers::placed_part::selected_placed_symbol;
use crate::app::{Message, Signex};

impl Signex {
    /// The part selected in `window` (`None`: the main window) fitted or
    /// not in the active variant; a refusal is a Messages line.
    pub(crate) fn fit_selected_part(
        &mut self,
        fitted: bool,
        window: Option<iced::window::Id>,
    ) -> Task<Message> {
        if let Err(why) = self.set_selected_part_fit(fitted, window) {
            let line = t!(
                self.ui_state.i18n,
                menu_ids::CTX_IN_VARIANT_FIT_REFUSED,
                "why" => why
            );
            crate::diagnostics::log_warning(line.into_string());
        }
        // The menu dispatcher runs no `finish_update`: show the line now.
        self.sync_diagnostics_panel_ctx();
        Task::none()
    }

    /// Set the fit, or say why it cannot be set.
    fn set_selected_part_fit(
        &mut self,
        fitted: bool,
        window: Option<iced::window::Id>,
    ) -> Result<(), String> {
        let said = |app: &Self, id: MessageId| app.ui_state.i18n.message_plain(id, &[]);
        let Some(window_id) = window.or(self.ui_state.main_window_id) else {
            return Ok(());
        };
        let path = self
            .document_state
            .sheet_path_for_window(window_id, &self.ui_state)
            .cloned();
        let Some(project) = path
            .as_deref()
            .and_then(|path| self.document_state.document_project(path))
        else {
            return Err(said(self, menu_ids::CTX_IN_VARIANT_NO_PROJECT));
        };
        let project_id = project.id;
        let variant = project.data.active_variant_name().to_string();
        if is_base_variant(&variant) {
            return Err(said(self, menu_ids::CTX_IN_VARIANT_IN_BASE));
        }
        if let Some(copies) = self.canvas_menu_channel_copies(window_id) {
            let parts = match copies.shown {
                Some((_, shown)) => vec![shown],
                None => copies.all,
            };
            if parts.is_empty() {
                return Err(said(self, menu_ids::CTX_IN_VARIANT_COMPILE_FIRST));
            }
            self.pick_channel_fit(parts, Some(fitted));
            return Ok(());
        }
        let placement = path
            .as_deref()
            .and_then(|path| self.shown_placement(path))
            .unwrap_or_else(InstancePath::root);
        let engine = self
            .document_state
            .engine_for_window(window_id, &self.ui_state);
        let canvas = self.interaction_state.canvas_for_window(window_id);
        let Some(part) = engine.and_then(|engine| {
            let symbol = selected_placed_symbol(engine, canvas)?;
            Some(placed_part_ref(engine.document(), symbol, &placement))
        }) else {
            return Err(said(self, menu_ids::CTX_IN_VARIANT_ONE_PART));
        };
        let command = ProjectSectionCommand::SetVariantPartFit {
            variant,
            designator: part.designator,
            part: part.part,
            fitted: Some(fitted),
        };
        self.apply_project_section(project_id, &command)
            .map(|_| ())
            .map_err(|problem| problem.to_string())
    }
}
