//! Sheet Variables edits from the Properties panel (#1987). A value commits
//! on Enter as one undoable `SetSheetVariable` through
//! [`Signex::set_sheet_variable`], the same call the `set_sheet_variable`
//! command runs from operands, so the panel, the CLI and an agent end in one
//! behaviour. A variable whose expression does not evaluate (a cycle, an
//! unknown name) is reported in Messages.

use super::super::super::*;
use crate::app::mutation_gateway::MutationOutcome;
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
    /// evaluate are reported. A new name must be an identifier (letters,
    /// digits and `_`, not starting with a digit) and not a constant of
    /// expressions (`pi`); removing names one the sheet has. `Ok(changed)`,
    /// or why nothing was.
    pub(crate) fn set_sheet_variable(
        &mut self,
        name: &str,
        value: Option<String>,
    ) -> Result<bool, String> {
        set_sheet_variable(self, name, value)
    }

    /// Write the issues of the edited sheet's variables to Messages.
    fn report_sheet_variable_issues(&self) {
        report_sheet_variable_issues(self)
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
    let Some(sheet) = app.document_state.active_path.clone() else {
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
    let name = name.trim();
    let engine = app
        .document_state
        .edit_engine()
        .ok_or("no schematic is open")?;
    let exists = engine.document().variables.contains_key(name);
    if value.is_none() && !exists {
        return Err(format!("the sheet has no variable `{name}`"));
    }
    if !exists && !signex_types::variables::is_variable_name(name) {
        return Err(format!(
            "`{name}` is not a variable name: a name is letters, digits and _, \
                 and does not start with a digit"
        ));
    }
    // A new `pi` would never be read (#2684); one the file has stays.
    if !exists && signex_types::variables::is_reserved_variable_name(name) {
        let id = signex_i18n::ids::PROPERTIES_SHEET_VARIABLE_NAME_RESERVED;
        // A refusal and a Messages line: plain text, no isolation marks.
        let name = signex_i18n::Arg::from(name.to_string());
        return Err(app.ui_state.i18n.message_plain(id, &[("name", name)]));
    }
    let command = signex_engine::Command::SetSheetVariable {
        name: name.to_string(),
        value,
    };
    let (outcome, refusal) = app.apply_engine_command_reporting(command, false, false);
    if let Some(reason) = refusal {
        return Err(reason);
    }
    match outcome {
        MutationOutcome::Failed => Err("the edit was refused".to_string()),
        MutationOutcome::Unchanged => Ok(false),
        MutationOutcome::Changed => {
            app.report_sheet_variable_issues();
            Ok(true)
        }
    }
}

fn report_sheet_variable_issues(app: &Signex) {
    let Some(path) = app.document_state.edit_path() else {
        return;
    };
    let Some(engine) = app.document_state.engines.get(path) else {
        return;
    };
    let no_project = std::collections::BTreeMap::new();
    let project = app
        .document_state
        .document_project(path)
        .map_or(&no_project, |project| &project.data.parameters);
    let variables = &engine.document().variables;
    for issue in signex_types::variables::sheet_variable_issues(variables, project) {
        crate::diagnostics::log_warning(format!("{}: {issue}", path.display()));
    }
}

fn commit_sheet_variable_drafts_where(
    app: &mut Signex,
    matches: impl Fn(&std::path::Path) -> bool,
) {
    let picked = app.document_view.drafts.take_sheet_variables_where(matches);
    let active = app.document_state.active_path.clone();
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
