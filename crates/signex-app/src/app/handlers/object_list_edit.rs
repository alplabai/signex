//! The Object List's cell editor (#2953): open a cell with the text it
//! stores, keep the draft, and on Enter write it through
//! `Signex::set_object_text`, the edit the Properties rows and
//! `set_object_text` send, as one undo step. A cell that cannot be edited
//! here (another sheet than the one in view, or a cell with no single text)
//! zooms to its object, as a double click on the row does.

use iced::Task;

use super::super::*;
use crate::panels::object_list::cell_edit::{
    CELL_INPUT_ID, CellEditMsg, CellEditing, ObjectColumn, editable_text,
};
use crate::panels::{ObjectListMsg, ObjectRef, PanelMsg};

impl Signex {
    pub(crate) fn handle_object_list_cell_edit(&mut self, msg: CellEditMsg) -> Task<Message> {
        handle_object_list_cell_edit(self, msg)
    }

    /// Esc while a cell is open puts its text back. `false` when none is.
    pub(crate) fn cancel_object_list_cell_edit(&mut self) -> bool {
        cancel_object_list_cell_edit(self)
    }

    /// Open the `column` cell of the object `target` with its stored text,
    /// and focus it.
    fn open_object_list_cell(&mut self, target: ObjectRef, column: ObjectColumn) -> Task<Message> {
        open_object_list_cell(self, target, column)
    }

    /// Enter: write the draft as one edit and close the cell. A draft equal
    /// to the stored text writes nothing; a refusal says why in Messages.
    fn commit_object_list_cell(&mut self) {
        commit_object_list_cell(self)
    }

    /// Write the open cell's draft as Enter does, and close the cell. A
    /// refusal is said in Messages and keeps the cell open with its draft:
    /// the reason. No cell or an unchanged draft is `Ok`.
    pub(crate) fn write_object_list_cell(&mut self) -> Result<(), String> {
        write_object_list_cell(self)
    }
}

fn handle_object_list_cell_edit(app: &mut Signex, msg: CellEditMsg) -> Task<Message> {
    match msg {
        CellEditMsg::Opened { target, column } => app.open_object_list_cell(target, column),
        CellEditMsg::DraftChanged(text) => {
            if let Some(editing) = app.ui_state.object_list.editing.as_mut() {
                editing.draft = text;
            }
            Task::none()
        }
        CellEditMsg::Committed => {
            app.commit_object_list_cell();
            Task::none()
        }
        CellEditMsg::Cancelled => {
            app.ui_state.object_list.editing = None;
            Task::none()
        }
    }
}

fn cancel_object_list_cell_edit(app: &mut Signex) -> bool {
    app.ui_state.object_list.editing.take().is_some()
}

fn open_object_list_cell(
    app: &mut Signex,
    target: ObjectRef,
    column: ObjectColumn,
) -> Task<Message> {
    let on_sheet = app.document_state.active_path.as_deref() == Some(target.sheet.as_path());
    let text = app
        .ui_state
        .object_list
        .source
        .rows
        .iter()
        .find(|row| row.target == target)
        .and_then(|row| editable_text(row, column))
        .filter(|_| on_sheet);
    let original = text.and_then(|text| app.stored_object_text(text));
    let (Some(text), Some(original)) = (text, original) else {
        return Task::done(Message::Dock(crate::dock::DockMessage::Panel(
            PanelMsg::ObjectList(ObjectListMsg::RowDoubleClicked(target)),
        )));
    };
    app.ui_state.object_list.editing = Some(CellEditing {
        target,
        column,
        text,
        draft: original.clone(),
        original,
    });
    iced::widget::operation::focus(iced::widget::Id::new(CELL_INPUT_ID))
}

fn commit_object_list_cell(app: &mut Signex) {
    // Enter closes the cell whatever the outcome; a refusal is in Messages.
    let _said_in_messages: Result<(), String> = app.write_object_list_cell();
    app.ui_state.object_list.editing = None;
}

fn write_object_list_cell(app: &mut Signex) -> Result<(), String> {
    let Some(editing) = app.ui_state.object_list.editing.clone() else {
        return Ok(());
    };
    if editing.draft == editing.original {
        app.ui_state.object_list.editing = None;
        return Ok(());
    }
    let on_sheet =
        app.document_state.active_path.as_deref() == Some(editing.target.sheet.as_path());
    if !on_sheet {
        crate::diagnostics::log_warning(format!(
            "Object List: the text typed into {} was not applied, its sheet is no longer \
                 in view. The text was: {}",
            editing.target.sheet.display(),
            editing.draft
        ));
        return Err("its sheet is no longer in view".to_string());
    }
    // A person's rename that joins or splits nets is applied, and said (#4068).
    let regroup = app.rename_regroup_warning(editing.text, &editing.draft);
    if let Err(refusal) = app.set_object_text(editing.target.item, editing.text, &editing.draft) {
        if !refusal.logged {
            crate::diagnostics::log_warning(format!("Object List: {}", refusal.reason));
        }
        return Err(refusal.reason);
    }
    if let Some(warning) = regroup {
        crate::diagnostics::log_warning(warning);
    }
    app.ui_state.object_list.editing = None;
    Ok(())
}

#[cfg(test)]
#[path = "object_list_edit_tests.rs"]
mod tests;
