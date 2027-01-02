//! Sheet Variables edits from the Properties panel (#1987). A value commits
//! on Enter as one undoable edit, the one the `set_sheet_variable` command
//! makes (`state/commands/sheet_variables.rs`), so the panel, the CLI and a
//! command client end in one behaviour.

use super::super::super::*;
use super::row_edit::row_edit_reporting;
use crate::app::command::RunShown;
use crate::app::projector::log_notices;
use crate::app::state::commands::sheet_variables::{VariableEdit, VariableRefusal};
use crate::panels::SheetVariableMsg;

impl Signex {
    pub(crate) fn edit_sheet_variables(&mut self, edit: SheetVariableMsg) {
        edit_sheet_variables(self, edit)
    }

    /// Add the name typed in the Add row with an empty value. A name that is
    /// not an identifier, or that the sheet already has, is refused in
    /// Messages and stays typed.
    fn add_sheet_variable(&mut self, sheet: &std::path::Path) {
        add_sheet_variable(self, sheet)
    }

    /// A panel edit: [`Self::set_sheet_variable`], its refusal in Messages.
    fn set_sheet_variable_from_panel(&mut self, name: &str, value: Option<String>) {
        set_sheet_variable_from_panel(self, name, value)
    }

    /// Set the variable `name` of the sheet an edit acts on to `value`, or
    /// remove it (`None`), as one undo step; then its variables that do not
    /// evaluate are reported. `Ok(changed)`, or why nothing was.
    pub(crate) fn set_sheet_variable(
        &mut self,
        name: &str,
        value: Option<String>,
    ) -> Result<bool, String> {
        set_sheet_variable(self, name, value)
    }

    /// Commit the pending sheet-variable values of the sheets `matches`
    /// picks, as a save, an export or a close commits title-block drafts.
    pub(crate) fn commit_sheet_variable_drafts_where(
        &mut self,
        matches: impl Fn(&std::path::Path) -> bool,
    ) {
        commit_sheet_variable_drafts_where(self, matches)
    }
}

fn edit_sheet_variables(app: &mut Signex, edit: SheetVariableMsg) {
    let Some(sheet) = app.sheet_in_view().map(std::path::Path::to_path_buf) else {
        return;
    };
    let drafts = &app.document_view.drafts;
    match edit {
        SheetVariableMsg::ValueTyped { name, text } => {
            drafts.set_sheet_variable(&sheet, Some(name.as_str()), &text);
        }
        SheetVariableMsg::ValueSubmitted(name) => {
            if let Some(draft) = drafts.take_sheet_variable(&sheet, Some(name.as_str())) {
                let value = Some(draft.text.trim().to_string());
                app.set_sheet_variable_from_panel(&name, value);
            }
        }
        SheetVariableMsg::Removed(name) => {
            // A half-typed value of a removed variable has nothing to
            // commit to.
            drafts.take_sheet_variable(&sheet, Some(name.as_str()));
            app.set_sheet_variable_from_panel(&name, None);
        }
        SheetVariableMsg::NewNameTyped(text) => {
            drafts.set_sheet_variable(&sheet, None, &text);
        }
        SheetVariableMsg::Added => app.add_sheet_variable(&sheet),
    }
}

fn add_sheet_variable(app: &mut Signex, sheet: &std::path::Path) {
    let drafts = &app.document_view.drafts;
    let name = drafts
        .sheet_variable_text(sheet, None)
        .unwrap_or_default()
        .trim()
        .to_string();
    if name.is_empty() {
        return;
    }
    let exists = app
        .document_state
        .engines
        .get(sheet)
        .is_some_and(|engine| engine.document().variables.contains_key(&name));
    if exists {
        crate::diagnostics::log_warning(format!(
            "Sheet variable '{name}' was not added: the sheet already has it."
        ));
        return;
    }
    match app.set_sheet_variable(&name, Some(String::new())) {
        Ok(_) => {
            app.document_view.drafts.take_sheet_variable(sheet, None);
        }
        Err(why) => {
            crate::diagnostics::log_warning(format!("Sheet variable '{name}' was not added: {why}"))
        }
    }
}

fn set_sheet_variable_from_panel(app: &mut Signex, name: &str, value: Option<String>) {
    if let Err(why) = app.set_sheet_variable(name, value) {
        crate::diagnostics::log_warning(format!("Sheet variable '{name}': {why}"));
    }
}

fn set_sheet_variable(app: &mut Signex, name: &str, value: Option<String>) -> Result<bool, String> {
    let docs = &app.document_state;
    let sheet = docs.edit_path().ok_or("no schematic is open")?;
    let edit = docs.sheet_variable_edit(sheet, name, value);
    let VariableEdit { command, issues } = edit.map_err(|refusal| match refusal {
        VariableRefusal::Text(reason) => reason,
        // A refusal and a Messages line: plain text, no isolation marks.
        VariableRefusal::Reserved(reason) => reason.render(&app.ui_state.i18n),
    })?;
    let changed = row_edit_reporting(app, RunShown::PLACED, vec![command])?;
    if changed {
        log_notices(&app.ui_state.i18n, &issues);
    }
    Ok(changed)
}

fn commit_sheet_variable_drafts_where(
    app: &mut Signex,
    matches: impl Fn(&std::path::Path) -> bool,
) {
    let picked = app.document_view.drafts.take_sheet_variables_where(matches);
    let active = app.sheet_in_view().map(std::path::Path::to_path_buf);
    for draft in picked {
        let Some(name) = draft.name else {
            continue;
        };
        let value = Some(draft.text.trim().to_string());
        if Some(&draft.sheet) == active.as_ref() {
            app.set_sheet_variable_from_panel(&name, value);
        } else {
            app.apply_command_to_sheet(
                &draft.sheet,
                signex_engine::Command::SetSheetVariable { name, value },
            );
        }
    }
}
