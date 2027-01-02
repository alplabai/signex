//! The Properties form of a multi-selection (#1258): one edit, every object
//! of the group, one undo step.

use super::super::super::*;
use super::row_edit::row_batch;
use crate::app::command::RunShown;
use crate::app::sheet_in_view::engine_in_view;
use crate::panels::{MultiEditMsg, multi_edit_from_text};
use iced::Task;

impl Signex {
    pub(super) fn handle_dock_multi_edit_message(
        &mut self,
        panel_msg: &crate::panels::PanelMsg,
    ) -> bool {
        handle_dock_multi_edit_message(self, panel_msg)
    }

    /// `edit` on every selected object of its kind, as one history entry.
    pub(crate) fn apply_multi_edit(&mut self, edit: &signex_engine::MultiEdit) {
        apply_multi_edit(self, edit)
    }

    /// The sheet in view was edited: read the selected object's rows in
    /// Properties again, so they neither show nor write back a value from
    /// before the edit. After an agent's edit, what the person is typing
    /// stays and is never written by this; text whose object the edit removed
    /// is dropped, and Messages quotes it.
    pub(crate) fn refill_selection_after_edit(&mut self) {
        refill_selection_after_edit(self)
    }
}

fn refill_selection_after_edit(app: &mut Signex) {
    if !app.agent.origin.is_agent() {
        app.update_selection_info();
        return;
    }
    app.drop_lost_name_draft();
    let ctx = &mut app.document_view.panel_ctx;
    let (counted, typed) = (ctx.multi_groups.counted(), ctx.multi_draft.take());
    app.update_selection_info();
    let Some((field, text)) = typed else {
        return;
    };
    let ctx = &mut app.document_view.panel_ctx;
    if ctx.multi_groups.counted() >= counted {
        ctx.multi_draft = Some((field, text));
        return;
    }
    let line = signex_i18n::t!(
        app.ui_state.i18n,
        signex_i18n::ids::PANELS_MULTI_TEXT_NOT_APPLIED,
        "text" => text.as_str()
    );
    crate::diagnostics::log_worded_warning_for_person(line.into_string());
}

fn handle_dock_multi_edit_message(app: &mut Signex, panel_msg: &crate::panels::PanelMsg) -> bool {
    let crate::panels::PanelMsg::MultiEdit(msg) = panel_msg else {
        return false;
    };
    match msg {
        MultiEditMsg::DraftChanged(field, text) => {
            app.document_view.panel_ctx.multi_draft = Some((field.clone(), text.clone()));
        }
        MultiEditMsg::DraftSubmitted(field) => {
            let Some((_, typed)) = app
                .document_view
                .panel_ctx
                .multi_draft
                .clone()
                .filter(|(f, _)| f == field)
            else {
                return true;
            };
            // A typed length is in the panel's unit.
            match multi_edit_from_text(field, &typed, app.ui_state.unit) {
                Ok(edit) => app.apply_multi_edit(&edit),
                // The draft stays, so the user can fix the text.
                Err(why) => crate::diagnostics::log_warning(why),
            }
        }
        MultiEditMsg::Picked(edit) => app.apply_multi_edit(edit),
        MultiEditMsg::FootprintPicked(binding) => {
            app.document_view.panel_ctx.multi_draft = None;
            app.apply_common_footprint(binding);
        }
    }
    true
}

fn apply_multi_edit(app: &mut Signex, edit: &signex_engine::MultiEdit) {
    let items = app.interaction_state.active_canvas().selected.clone();
    let Some(engine) = engine_in_view(app) else {
        return;
    };
    let commands = signex_engine::multi_edit_commands(engine.document(), &items, edit);
    if commands.is_empty() {
        crate::diagnostics::log_warning(
            "Properties: no selected object has that field, nothing was changed",
        );
        return;
    }
    // A refusal is already in Messages.
    row_batch(app, RunShown::COMMAND, commands);
}

impl Signex {
    /// The selection forms' own messages (#1699): view state is kept in the
    /// panel context; Browse… beside a sheet symbol's File asks for a file
    /// off the update thread. A No-ERC "All rules" edit also ends the
    /// directive's rule picking, and an emptied Line Width commits the default
    /// width; both then go on to their own handlers (`None`).
    pub(super) fn handle_dock_selection_form_message(
        &mut self,
        panel_msg: &crate::panels::PanelMsg,
    ) -> Option<Task<Message>> {
        handle_dock_selection_form_message(self, panel_msg)
    }
}

fn handle_dock_selection_form_message(
    app: &mut Signex,
    panel_msg: &crate::panels::PanelMsg,
) -> Option<Task<Message>> {
    use crate::panels::{NoErcRuleEdit, PanelMsg, SelectionFormMsg};
    // An emptied Line Width box sets the default width back (mockup row 46).
    if let PanelMsg::CommitChildSheetStrokeWidth(_) = panel_msg {
        let buf = &mut app.document_view.panel_ctx.child_sheet_stroke_width_buf;
        if buf.as_deref().is_some_and(|text| text.trim().is_empty()) {
            *buf = Some("0".to_string());
        }
        return None;
    }
    let form = &mut app.document_view.panel_ctx.selection_form;
    if let PanelMsg::EditNoErcRules(id, NoErcRuleEdit::AllRules) = panel_msg {
        if form.picking_rules_of == Some(*id) {
            form.picking_rules_of = None;
        }
        return None;
    }
    let PanelMsg::SelectionForm(msg) = panel_msg else {
        return None;
    };
    if form.update(msg) {
        return Some(Task::none());
    }
    Some(match msg {
        SelectionFormMsg::SheetFileBrowseClicked(id) => app.browse_child_sheet_file(*id),
        SelectionFormMsg::SheetFileBrowsed {
            sheet,
            symbol,
            picked,
        } => {
            app.child_sheet_file_browsed(*sheet, *symbol, picked.as_deref());
            Task::none()
        }
        SelectionFormMsg::DeviceSheetUpdateClicked(id) => {
            app.dispatch_device_sheet(crate::app::DeviceSheetMsg::UpdateFromLibraryRequested(*id))
        }
        // `SelectionForm::update` took every other message.
        _ => Task::none(),
    })
}
