//! The commands that edit the items of a project's design checklist (#1291),
//! and the words of a refused checklist edit. Each answers with the checklist
//! as `project_checklist` reads it. The Design Checklist tab builds the same
//! engine commands. Shapes: `docs/DESIGN_CHECKLIST.md`, "Commands".

use signex_engine::ProjectChecklistCommand;
use signex_i18n_ids::{MessageId, Translatable, ids};
use signex_types::project::{ChecklistField, ChecklistProblem, ItemState};

use super::project_data::{ProjectAnswer, ProjectEdit, given};
use super::{CommandCall, CommandPlan, PlanRefusal, ProjectPlan, text};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::queries::project_reads::checklist_project_refusal;
use crate::app::state::{DocumentState, ProjectId, untranslated};

/// The text operand `name`, or why it is missing; `what` says what it takes.
pub(crate) fn required<'a>(
    operands: &'a OperandValues,
    name: &'static str,
    what: MessageId,
) -> Result<&'a str, Translatable> {
    text(operands, name).ok().ok_or_else(|| {
        Translatable::new(ids::CHECKLIST_REFUSAL_NEEDS_OPERAND)
            .arg("name", name)
            .arg("what", Translatable::new(what))
    })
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
