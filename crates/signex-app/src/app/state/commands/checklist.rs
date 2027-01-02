//! The commands that edit the items of a project's design checklist (#1291),
//! and the words of a refused checklist edit. Each answers with the checklist
//! as `project_checklist` reads it. The Design Checklist tab builds the same
//! engine commands. What the shell runs beside an edit is a
//! [`ChecklistPlan`]. Shapes: `docs/DESIGN_CHECKLIST.md`, "Commands".

use std::path::PathBuf;

use signex_engine::ProjectChecklistCommand;
use signex_i18n_ids::{MessageId, Translatable, ids};
use signex_types::project::{ChecklistField, ChecklistProblem, ItemState, TemplateRef};

use super::project_data::{ProjectAnswer, ProjectEdit, given};
use super::{CommandCall, CommandPlan, PlanRefusal, ProjectPlan, text};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::queries::project_reads::checklist_project_refusal;
use crate::app::state::{DocumentState, ProjectId, untranslated};

/// A command on the checklist of `project` that the shell runs.
#[derive(Debug, PartialEq)]
pub(crate) enum ChecklistPlan {
    /// The checklist started from `template`, or reset from it. The shell
    /// words the items of a built-in one and reads the file of a saved one.
    FromTemplate {
        project: ProjectId,
        template: TemplateRef,
        reset: bool,
    },
    /// The checks the items link to, or those of `item` alone.
    Run {
        project: ProjectId,
        item: Option<String>,
    },
    /// The items written to `path` as CSV; `replace` lets it replace a file.
    ExportCsv {
        project: ProjectId,
        path: PathBuf,
        replace: bool,
    },
}

/// The text operand `name`, or why it is missing; `what` says what it takes.
pub(crate) fn required<'a>(
    operands: &'a OperandValues,
    name: &'static str,
    what: MessageId,
) -> Result<&'a str, Translatable> {
    text(operands, name)
        .ok()
        .ok_or_else(|| needs_operand(name, what))
}

/// The refusal of a command without its operand `name`; `what` says what it
/// takes.
pub(crate) fn needs_operand(name: &'static str, what: MessageId) -> Translatable {
    Translatable::new(ids::CHECKLIST_REFUSAL_NEEDS_OPERAND)
        .arg("name", name)
        .arg("what", Translatable::new(what))
}

/// The item the operand `item` names, by its id.
fn item(operands: &OperandValues) -> Result<String, PlanRefusal> {
    let item = required(operands, "item", ids::CHECKLIST_OPERAND_ITEM);
    Ok(item.map_err(PlanRefusal::Named)?.trim().to_string())
}

fn refused(problem: &ChecklistProblem) -> PlanRefusal {
    PlanRefusal::Named(problem_refusal(problem))
}

fn plan(call: &CommandCall, project: ProjectId, command: ProjectChecklistCommand) -> CommandPlan {
    let adds_item = matches!(command, ProjectChecklistCommand::AddItem { .. });
    CommandPlan::Project(ProjectPlan {
        project,
        edit: Some(ProjectEdit::Checklist(command)),
        answer: ProjectAnswer::Checklist {
            user: call.stamp.by.clone().unwrap_or_default(),
            adds_item,
        },
    })
}

impl DocumentState {
    /// The project whose checklist the call names.
    fn checklist_of_call(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<ProjectId, PlanRefusal> {
        match self.project_of_call(call, operands) {
            Ok(project) => Ok(project.id),
            Err(why) => Err(PlanRefusal::Named(checklist_project_refusal(why))),
        }
    }

    /// `project_add_checklist_item document= stage= text=`.
    pub(super) fn plan_project_add_checklist_item(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.checklist_of_call(call, operands)?;
        let stage = required(operands, "stage", ids::CHECKLIST_OPERAND_STAGE)
            .map_err(PlanRefusal::Named)?;
        let title =
            required(operands, "text", ids::CHECKLIST_OPERAND_TITLE).map_err(PlanRefusal::Named)?;
        let command = ProjectChecklistCommand::AddItem {
            stage: stage.to_string(),
            title: title.to_string(),
            stamp: call.stamp.clone(),
        };
        Ok(plan(call, project, command))
    }

    /// `project_set_checklist_item document= item= field= value=`.
    pub(super) fn plan_project_set_checklist_item(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.checklist_of_call(call, operands)?;
        let item = item(operands)?;
        let key = required(operands, "field", ids::CHECKLIST_OPERAND_FIELD)
            .map_err(PlanRefusal::Named)?
            .trim();
        let field = ChecklistField::parse(key)
            .ok_or_else(|| refused(&ChecklistProblem::UnknownField(key.to_string())))?;
        let command = ProjectChecklistCommand::SetField {
            item,
            field,
            text: given(operands, "value").unwrap_or_default(),
            stamp: call.stamp.clone(),
        };
        Ok(plan(call, project, command))
    }

    /// `project_set_checklist_state document= item= state= [reason=]`.
    pub(super) fn plan_project_set_checklist_state(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.checklist_of_call(call, operands)?;
        let item = item(operands)?;
        let key = required(operands, "state", ids::CHECKLIST_OPERAND_STATE)
            .map_err(PlanRefusal::Named)?
            .trim();
        let state = ItemState::parse(key)
            .ok_or_else(|| refused(&ChecklistProblem::UnknownState(key.to_string())))?;
        let command = ProjectChecklistCommand::SetState {
            item,
            state,
            reason: given(operands, "reason"),
            stamp: call.stamp.clone(),
        };
        Ok(plan(call, project, command))
    }

    /// `project_remove_checklist_item document= item=`.
    pub(super) fn plan_project_remove_checklist_item(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.checklist_of_call(call, operands)?;
        let item = item(operands)?;
        Ok(plan(
            call,
            project,
            ProjectChecklistCommand::RemoveItem { item },
        ))
    }

    /// `project_start_checklist document= template=`. A checklist started
    /// already is refused by the edit, after the project's hold is met.
    pub(super) fn plan_project_start_checklist(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.checklist_of_call(call, operands)?;
        let key = required(operands, "template", ids::CHECKLIST_OPERAND_TEMPLATE)
            .map_err(PlanRefusal::Named)?
            .trim();
        let template = TemplateRef::parse(key)
            .ok_or_else(|| refused(&ChecklistProblem::UnknownTemplate(key.to_string())))?;
        Ok(CommandPlan::Checklist(ChecklistPlan::FromTemplate {
            project,
            template,
            reset: false,
        }))
    }

    /// `project_reset_checklist document=`.
    pub(super) fn plan_project_reset_checklist(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.checklist_of_call(call, operands)?;
        let template = self.checklist_template(project);
        Ok(CommandPlan::Checklist(ChecklistPlan::FromTemplate {
            project,
            template: template.map_err(|problem| refused(&problem))?,
            reset: true,
        }))
    }

    /// The template the checklist of `project` started from. For the command
    /// and for the tab's Reset from template.
    pub(crate) fn checklist_template(
        &self,
        project: ProjectId,
    ) -> Result<TemplateRef, ChecklistProblem> {
        self.project_by_id(project)
            .ok_or(ChecklistProblem::NotStarted)?
            .data
            .design_checklist()?
            .ok_or(ChecklistProblem::NotStarted)?
            .template
            .as_deref()
            .and_then(TemplateRef::parse)
            .ok_or(ChecklistProblem::NoTemplate)
    }

    /// `project_run_checklist document= [item=]`.
    pub(super) fn plan_project_run_checklist(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.checklist_of_call(call, operands)?;
        let item = (text(operands, "item").ok()).map(|item| item.trim().to_string());
        if let Some(item) = &item
            && !self.has_checklist_item(project, item)
        {
            return Err(refused(&ChecklistProblem::UnknownItem(item.clone())));
        }
        Ok(CommandPlan::Checklist(ChecklistPlan::Run { project, item }))
    }

    /// Does the checklist of `project` hold `item`? Not when it cannot be
    /// read.
    fn has_checklist_item(&self, project: ProjectId, item: &str) -> bool {
        (self.project_by_id(project))
            .and_then(|project| project.data.design_checklist().ok().flatten())
            .is_some_and(|checklist| checklist.item(item).is_some())
    }

    /// `project_export_checklist_csv document= path= [overwrite=]`.
    pub(super) fn plan_project_export_checklist_csv(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.checklist_of_call(call, operands)?;
        let Some(OperandValue::Path(path)) = operands.get("path") else {
            let why = needs_operand("path", ids::CHECKLIST_OPERAND_CSV);
            return Err(PlanRefusal::Named(why));
        };
        Ok(CommandPlan::Checklist(ChecklistPlan::ExportCsv {
            project,
            path: PathBuf::from(path),
            replace: matches!(operands.get("overwrite"), Some(OperandValue::Bool(true))),
        }))
    }

    /// The checklist of `project` as CSV, with its number of items; refused
    /// without one. For the command and for the tab's Export CSV….
    pub(crate) fn checklist_csv(
        &self,
        project: ProjectId,
    ) -> Result<(usize, Vec<u8>), ChecklistProblem> {
        self.project_by_id(project)
            .ok_or(ChecklistProblem::NotStarted)?
            .data
            .design_checklist()?
            .map(|checklist| (checklist.items.len(), checklist.to_csv().into_bytes()))
            .ok_or(ChecklistProblem::NotStarted)
    }
}

/// Why a checklist command was refused, as an agent or the CLI reads it:
/// the problem in the command's words (backquoted values, the choices).
pub(crate) fn problem_refusal(problem: &ChecklistProblem) -> Translatable {
    use ChecklistProblem as P;
    match problem {
        P::Unreadable => Translatable::new(ids::CHECKLIST_REFUSAL_UNREADABLE),
        P::AlreadyStarted => Translatable::new(ids::CHECKLIST_REFUSAL_ALREADY_STARTED),
        P::NotStarted => Translatable::new(ids::CHECKLIST_REFUSAL_NOT_STARTED),
        P::NoTemplate => Translatable::new(ids::CHECKLIST_REFUSAL_NO_TEMPLATE),
        P::UnknownTemplate(text) => {
            Translatable::new(ids::CHECKLIST_REFUSAL_UNKNOWN_TEMPLATE).arg("text", text.as_str())
        }
        P::UnknownSavedTemplate(name) => {
            Translatable::new(ids::CHECKLIST_REFUSAL_UNKNOWN_SAVED_TEMPLATE)
                .arg("name", name.as_str())
        }
        P::EmptyName => Translatable::new(ids::CHECKLIST_REFUSAL_EMPTY_NAME),
        P::UnknownItem(id) => {
            Translatable::new(ids::CHECKLIST_REFUSAL_UNKNOWN_ITEM).arg("id", id.as_str())
        }
        P::UnknownStage(text) => {
            Translatable::new(ids::CHECKLIST_REFUSAL_UNKNOWN_STAGE).arg("text", text.as_str())
        }
        P::UnknownState(text) => {
            Translatable::new(ids::CHECKLIST_REFUSAL_UNKNOWN_STATE).arg("text", text.as_str())
        }
        P::UnknownField(text) => {
            Translatable::new(ids::CHECKLIST_REFUSAL_UNKNOWN_FIELD).arg("text", text.as_str())
        }
        P::UnknownLink(text) => {
            Translatable::new(ids::CHECKLIST_REFUSAL_UNKNOWN_LINK).arg("text", text.as_str())
        }
        P::EmptyTitle => Translatable::new(ids::CHECKLIST_REFUSAL_EMPTY_TITLE),
        P::NeedsReason => Translatable::new(ids::CHECKLIST_REFUSAL_NEEDS_REASON),
        P::NotStored(reason) => {
            Translatable::new(ids::CHECKLIST_REFUSAL_NOT_STORED).arg("reason", reason.as_str())
        }
        P::Held(line) => untranslated(line.as_str()),
    }
}

#[cfg(test)]
#[path = "checklist_tests.rs"]
mod tests;
