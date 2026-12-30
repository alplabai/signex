//! `assign_net_class document=.. net_name=N [class=C]` (#661, #1934): put the
//! net in the class (or take it out of its listed one) of the project the
//! sheet belongs to. The pick lands on that sheet's timeline.

use std::path::PathBuf;

use super::{CommandCall, CommandPlan, PlanRefusal, named};
use crate::app::core::operand_value::{OperandValue, OperandValues};
use crate::app::state::{DocumentState, ProjectId};

/// A pick in a project's class table, one step on the timeline of `sheet`.
#[derive(Debug)]
pub(crate) struct ClassPickPlan {
    pub(crate) sheet: PathBuf,
    pub(crate) project: ProjectId,
    /// The net's name in the project netlist.
    pub(crate) net: String,
    /// `None` takes the net out of its listed class.
    pub(crate) class: Option<String>,
    /// Why the command is refused when the pick leaves the table as it was.
    pub(crate) unchanged: String,
}

impl DocumentState {
    pub(super) fn plan_assign_net_class(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let Some(OperandValue::Text(net)) = operands.get("net_name") else {
            let reason = "`assign_net_class` needs the operand `net_name`";
            return Err(reason.to_string().into());
        };
        let sheet = named(call)?.sheet("`assign_net_class`")?;
        let class = match operands.get("class") {
            Some(OperandValue::Text(class)) => Some(class.as_str()),
            _ => None,
        };
        if !self.engines.contains_key(sheet) {
            return Err(format!("{} is not an open sheet", sheet.display()).into());
        }
        let project = (self.document_project(sheet))
            .ok_or_else(|| "the sheet belongs to no project".to_string())?;
        let classes = &project.data.net_classes;
        if classes.is_empty() {
            return Err("the project has no net classes".to_string().into());
        }
        if let Some(class) = class
            && !classes.iter().any(|known| known.name == class)
        {
            return Err(format!("the project has no net class \"{class}\"").into());
        }
        // The netlist of the documents, not the GUI's style cache (#2549).
        if !self.project_has_net(sheet, net)? {
            return Err(format!("\"{net}\" is not a net of the project netlist").into());
        }
        let unchanged = match class {
            Some(_) => format!("\"{net}\" is already in that class"),
            None => format!("\"{net}\" already has no class"),
        };
        Ok(CommandPlan::ClassPick(ClassPickPlan {
            sheet: sheet.to_path_buf(),
            project: project.id,
            net: net.clone(),
            class: class.map(str::to_string),
            unchanged,
        }))
    }
}
