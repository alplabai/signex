//! The commands that edit a project's sheet order and the license of a font
//! it carries. The Project tab builds the same engine commands. Shapes:
//! `docs/PROJECT_TAB.md`, "Commands".

use serde_json::{Value, json};
use signex_engine::{ProjectFontCommand, ProjectSectionCommand};
use signex_i18n_ids::{Translatable, ids};
use signex_types::project::ListMove;

use super::project_data::{ProjectAnswer, ProjectEdit, given};
use super::{CommandCall, CommandPlan, PlanRefusal, ProjectPlan};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::{DocumentState, LoadedProject};

/// The sheets of `project` in page order. `file` is as the project stores it;
/// `path` is the project folder joined with it, as the app opens the sheet,
/// `..` and all: a command client judges it where the OS takes it, links
/// before `..` (#4187).
pub(crate) fn sheets_block(_: &DocumentState, project: &LoadedProject) -> Value {
    let dir = project.dir();
    let sheets: Vec<Value> = (project.data.sheets.iter().enumerate())
        .map(|(index, sheet)| {
            let path = dir.join(&sheet.filename);
            json!({
                "page": index + 1,
                "name": sheet.name,
                "file": sheet.filename,
                "path": path.display().to_string(),
            })
        })
        .collect();
    json!({ "sheets": sheets })
}

/// The fonts of `project` as stored, and whether the list can be read.
pub(crate) fn fonts_block(_: &DocumentState, project: &LoadedProject) -> Value {
    let data = &project.data;
    json!({
        "fonts": data.project_fonts_raw().cloned().unwrap_or_else(|| json!([])),
        "fonts_unreadable": data.project_fonts().is_err(),
    })
}

/// The step the operand `direction` names.
pub(crate) fn list_move(direction: Option<&str>) -> Result<ListMove, String> {
    direction
        .and_then(ListMove::parse)
        .ok_or_else(|| "`direction` is up or down".to_string())
}

impl DocumentState {
    /// `project_move_sheet document= sheet= direction=`. A project that is not
    /// open lists no sheet either.
    pub(super) fn plan_project_move_sheet(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let filename = given(operands, "sheet")
            .ok_or_else(|| "needs the operand `sheet`: a sheet file of the project".to_string())?;
        let step = list_move(given(operands, "direction").as_deref())?;
        let is_listed = (self.project_of_call(call, operands))
            .is_ok_and(|project| project.data.sheets.iter().any(|s| s.filename == filename));
        if !is_listed {
            return Err(format!("the project lists no sheet `{filename}`").into());
        }
        let command = ProjectSectionCommand::MoveSheet { filename, step };
        self.plan_section(call, operands, command, sheets_block)
    }

    /// `project_set_font_license document= family= value=`; an empty value
    /// clears it.
    pub(super) fn plan_project_set_font_license(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let project = (self.project_of_call(call, operands))
            .map_err(|_| no_fonts_project(operands))?
            .id;
        let command = ProjectFontCommand::SetLicense {
            family: given(operands, "family").unwrap_or_default(),
            license: given(operands, "value").unwrap_or_default(),
        };
        Ok(CommandPlan::Project(ProjectPlan {
            project,
            edit: Some(ProjectEdit::Font(command)),
            answer: ProjectAnswer::Read(fonts_block),
        }))
    }
}

/// The refusal of a font command whose `document` names no open project.
fn no_fonts_project(operands: &OperandValues) -> PlanRefusal {
    let document = match operands.get("document") {
        Some(OperandValue::Document(target)) => target.to_string(),
        _ => String::new(),
    };
    PlanRefusal::Named(Translatable::new(ids::PROJECT_FONTS_NO_PROJECT).arg("document", document))
}
