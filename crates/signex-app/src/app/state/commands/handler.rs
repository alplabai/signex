//! A handler of the core behind what its run needs: a command is planned on
//! the right admission gave it, or, for an edit preview, on a copy of its
//! sheet. Nothing outside the core reaches the plan itself.

use signex_commands::AppCommandId;
use signex_i18n_ids::{Translatable, ids};

use super::{CORE_COMMANDS, CommandCall, CommandPlan, PlanRefusal};
use crate::app::core::operand_value::OperandValues;
use crate::app::core::ports::admission::RunRight;
use crate::app::state::DocumentState;
use crate::app::state::copy_run::{CopyRun, WRITES_ANOTHER_SHEET};

/// Plans one command from its operands.
pub(crate) type PlanFn =
    fn(&DocumentState, &CommandCall, &OperandValues) -> Result<CommandPlan, PlanRefusal>;

/// A handler of the core, which plans only for who may run its command.
#[derive(Debug, Clone, Copy)]
pub(crate) struct CoreHandler {
    plan: PlanFn,
}

impl CoreHandler {
    pub(crate) const fn new(plan: PlanFn) -> Self {
        Self { plan }
    }

    /// Which plan it holds, for a test that compares two handlers.
    #[cfg(test)]
    pub(crate) fn address(self) -> usize {
        self.plan as usize
    }

    /// What to run for `command`, which `right` has to let run here.
    pub(crate) fn plan(
        self,
        right: &RunRight,
        docs: &DocumentState,
        command: &AppCommandId,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        if let Err(rule) = docs.admission.accept_run(right, command) {
            let refusal = Translatable::new(ids::COMMAND_NEEDS_ADMISSION)
                .arg("command", command.as_str())
                .arg("rule", rule.name());
            return Err(PlanRefusal::Named(refusal));
        }
        (self.plan)(docs, call, operands)
    }

    /// What to run on the copy of `copy`, when it is an edit of that sheet.
    pub(crate) fn plan_on_copy(
        self,
        copy: &CopyRun,
        docs: &DocumentState,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        let plan = (self.plan)(docs, call, operands)?;
        if copy.takes(&plan) {
            Ok(plan)
        } else {
            Err(PlanRefusal::Text(WRITES_ANOTHER_SHEET.to_string()))
        }
    }
}

/// Every command of the core with its handler, to register.
pub(crate) fn core_commands() -> impl Iterator<Item = (&'static str, CoreHandler)> {
    (CORE_COMMANDS.iter()).map(|(id, plan)| (*id, CoreHandler::new(*plan)))
}

/// What `id` plans, for a test of the plan alone: nothing runs, so it needs
/// no right.
#[cfg(test)]
pub(crate) fn planned_in_test(
    id: &str,
    docs: &DocumentState,
    call: &CommandCall,
    operands: &OperandValues,
) -> Result<CommandPlan, PlanRefusal> {
    let (_, plan) = (CORE_COMMANDS.iter())
        .find(|(name, _)| *name == id)
        .expect("a command of the core");
    plan(docs, call, operands)
}

#[cfg(test)]
#[path = "handler_tests.rs"]
mod tests;
