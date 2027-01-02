//! `set_sheet_variable` (#1987). The Sheet Variables rows in Properties make
//! the same edit here ([`DocumentState::sheet_variable_edit`]), so the panel,
//! the CLI and a command client end in one behaviour. A variable whose
//! expression does not evaluate (a cycle, an unknown name) is reported in
//! Messages.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::json;
use signex_engine::Command;
use signex_i18n_ids::{Translatable, ids};
use signex_types::variables::{is_reserved_variable_name, is_variable_name, sheet_variable_issues};

use super::edit_sheet::plan_on_edit_sheet;
use super::{
    AskedAs, CommandCall, CommandPlan, PlanRefusal, ReadSheet, RunShown, SheetAnswer, SheetPlan,
    text,
};
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::DocumentState;

/// One variable of a sheet set or removed.
#[derive(Debug)]
pub(crate) struct VariableEdit {
    pub(crate) command: Command,
    /// The sheet's variables that do not evaluate once the edit has run, for
    /// Messages when it changed the sheet.
    pub(crate) issues: Vec<Notice>,
}

/// Why a variable is not set or removed.
#[derive(Debug)]
pub(crate) enum VariableRefusal {
    /// English without a catalog id yet (#2644).
    Text(String),
    /// A new name that is a constant of expressions.
    Reserved(Translatable),
}

impl From<VariableRefusal> for PlanRefusal {
    fn from(refusal: VariableRefusal) -> Self {
        match refusal {
            VariableRefusal::Text(reason) => Self::Text(reason),
            VariableRefusal::Reserved(reason) => Self::Named(reason),
        }
    }
}

impl DocumentState {
    /// `set_sheet_variable name=.. [value=..] [remove=true] [document=..]`.
    /// Answers the variable as stored and the sheet's variables.
    pub(super) fn plan_set_sheet_variable(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(call, operands, |sheet| {
            let name = text(operands, "name")?.trim().to_string();
            let remove = matches!(operands.get("remove"), Some(OperandValue::Bool(true)));
            let value = match (remove, operands.get("value")) {
                (true, Some(_)) => {
                    return Err("`remove=true` takes no `value`".to_string().into());
                }
                (true, None) => None,
                (false, _) => {
                    let value = text(operands, "value").unwrap_or_default();
                    Some(value.trim().to_string())
                }
            };
            let VariableEdit { command, issues } = self.sheet_variable_edit(sheet, &name, value)?;
            Ok(SheetPlan {
                sheet: sheet.to_path_buf(),
                commands: vec![command],
                answer: SheetAnswer::Read(ReadSheet(Box::new(move |sheet, _, _| {
                    let variables = &sheet.variables;
                    json!({
                        "name": name,
                        "value": variables.get(&name),
                        "variables": variables,
                    })
                }))),
                shown: RunShown::PLACED,
                asked: AskedAs::Operands,
                notices: issues,
            })
        })
    }

    /// The edit that sets the variable `name` of the open sheet at `sheet` to
    /// `value`, or removes it (`None`). A new name must be an identifier
    /// (letters, digits and `_`, not starting with a digit) and not a
    /// constant of expressions (`pi`); removing names one the sheet has.
    pub(crate) fn sheet_variable_edit(
        &self,
        sheet: &Path,
        name: &str,
        value: Option<String>,
    ) -> Result<VariableEdit, VariableRefusal> {
        let name = name.trim();
        let refused = |reason: String| Err(VariableRefusal::Text(reason));
        let Some(engine) = self.engines.get(sheet) else {
            return refused("no schematic is open".to_string());
        };
        let variables = &engine.document().variables;
        let exists = variables.contains_key(name);
        if value.is_none() && !exists {
            return refused(format!("the sheet has no variable `{name}`"));
        }
        if !exists && !is_variable_name(name) {
            return refused(format!(
                "`{name}` is not a variable name: a name is letters, digits and _, \
                 and does not start with a digit"
            ));
        }
        // A new `pi` would never be read (#2684); one the file has stays.
        if !exists && is_reserved_variable_name(name) {
            let reserved = Translatable::new(ids::PROPERTIES_SHEET_VARIABLE_NAME_RESERVED);
            return Err(VariableRefusal::Reserved(
                reserved.arg("name", name.to_string()),
            ));
        }
        let mut after = variables.clone();
        match &value {
            Some(value) => after.insert(name.to_string(), value.clone()),
            None => after.remove(name),
        };
        Ok(VariableEdit {
            command: Command::SetSheetVariable {
                name: name.to_string(),
                value,
            },
            issues: self.variable_issues(sheet, &after),
        })
    }

    /// A Messages line for each of `variables`, of the sheet at `sheet`, that
    /// does not evaluate.
    fn variable_issues(&self, sheet: &Path, variables: &BTreeMap<String, String>) -> Vec<Notice> {
        let no_project = BTreeMap::new();
        let project = self
            .document_project(sheet)
            .map_or(&no_project, |project| &project.data.parameters);
        sheet_variable_issues(variables, project)
            .into_iter()
            .map(|issue| {
                let line = Translatable::new(ids::PROPERTIES_SHEET_VARIABLE_ISSUE)
                    .arg("sheet", sheet.display().to_string())
                    .arg("issue", issue.to_string());
                Notice::new(NoticeLevel::Warning, line)
            })
            .collect()
    }
}
