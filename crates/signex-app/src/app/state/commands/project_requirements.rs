//! The commands that edit a project's requirements (#2339). Each names an
//! entry by its `requirement` id and answers with the list. The Requirements
//! section builds the same engine commands. Shapes: `docs/PROJECT_TAB.md`,
//! "Commands".

use serde_json::{Value, json};
use signex_engine::ProjectRequirementCommand;
use signex_types::project::{RequirementEntry, RequirementField};

use super::project_data::{ProjectAnswer, ProjectEdit, given};
use super::{CommandCall, CommandPlan, PlanRefusal, ProjectPlan};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::{DocumentState, LoadedProject, ProjectId};

/// The requirements of `project` as stored, and why an entry cannot be read.
pub(crate) fn requirements_block(_: &DocumentState, project: &LoadedProject) -> Value {
    let data = &project.data;
    let list: Vec<&Value> = data.requirements.iter().map(|e| e.raw()).collect();
    let unreadable: Vec<Value> = data
        .requirements
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| match entry {
            RequirementEntry::Unreadable { reason, .. } => {
                Some(json!({ "index": index, "reason": reason }))
            }
            _ => None,
        })
        .collect();
    json!({
        "requirements": list,
        "unreadable": unreadable,
        "list_unreadable": data.has_unreadable_requirements(),
    })
}

fn plan(project: ProjectId, command: ProjectRequirementCommand) -> CommandPlan {
    CommandPlan::Project(ProjectPlan {
        project,
        edit: Some(ProjectEdit::Requirement(command)),
        answer: ProjectAnswer::Read(requirements_block),
    })
}

impl DocumentState {
    /// The project the call names and the place of the requirement it names.
    fn requirement_of_call(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<(ProjectId, usize), String> {
        let project = self.project_of_call(call, operands)?;
        let requirement = given(operands, "requirement")
            .ok_or_else(|| "needs the operand `requirement`: a requirement id".to_string())?;
        let index = (project.data.requirement_index(&requirement))
            .map_err(|problem| problem.to_string())?;
        Ok((project.id, index))
    }

    /// `project_add_requirement document= kind= [id=]`.
    pub(super) fn plan_project_add_requirement(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = self.project_of_call(call, operands)?.id;
        let kind = given(operands, "kind")
            .ok_or_else(|| "needs the operand `kind`: a requirement kind".to_string())?;
        let command = ProjectRequirementCommand::Add {
            kind: kind.trim().to_string(),
            id: given(operands, "id"),
        };
        Ok(plan(project, command))
    }

    /// `project_set_requirement document= requirement= field= [value=]`.
    pub(super) fn plan_project_set_requirement(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (project, index) = self.requirement_of_call(call, operands)?;
        let key = given(operands, "field")
            .ok_or_else(|| "needs the operand `field`: a field of the requirement".to_string())?;
        let field = RequirementField::parse(key.trim())
            .ok_or_else(|| format!("`{key}` is no requirement field"))?;
        let command = ProjectRequirementCommand::SetField {
            index,
            field,
            text: given(operands, "value").unwrap_or_default(),
        };
        Ok(plan(project, command))
    }

    /// `project_remove_requirement document= requirement=`.
    pub(super) fn plan_project_remove_requirement(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let (project, index) = self.requirement_of_call(call, operands)?;
        Ok(plan(project, ProjectRequirementCommand::Remove { index }))
    }

    /// `project_enable_requirement document= requirement= on=`.
    pub(super) fn plan_project_enable_requirement(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let Some(&OperandValue::Bool(on)) = operands.get("on") else {
            return Err("needs the operand `on`".to_string().into());
        };
        let (project, index) = self.requirement_of_call(call, operands)?;
        let command = ProjectRequirementCommand::SetEnabled { index, on };
        Ok(plan(project, command))
    }
}
