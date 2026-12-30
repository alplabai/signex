//! `repair_pin_junctions [document=..]`: a dot on every pin end of the sheet
//! that lies inside a wire with none. The menu row runs the same engine
//! commands and says the same line (`app/pin_junction_repair.rs`).

use serde_json::json;
use signex_engine::pin_junction_repairs;
use signex_i18n_ids::{Translatable, ids};

use super::edit_sheet::plan_on_edit_sheet;
use super::{AskedAs, CommandCall, CommandPlan, PlanRefusal, RunShown, SheetAnswer, SheetPlan};
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;

impl DocumentState {
    pub(super) fn plan_repair_pin_junctions(
        &self,
        call: &CommandCall,
        operands: &OperandValues,
    ) -> Result<CommandPlan, PlanRefusal> {
        plan_on_edit_sheet(self, call, operands, |sheet| {
            let engine =
                (self.engines.get(sheet)).ok_or_else(|| "no schematic is open".to_string())?;
            let commands = pin_junction_repairs(engine.document(), &mut &call.ids);
            let added = commands.len();
            Ok(SheetPlan {
                sheet: sheet.to_path_buf(),
                commands,
                answer: SheetAnswer::Planned(json!({ "added": added })),
                shown: RunShown::COMMAND,
                asked: AskedAs::Operands,
                notices: vec![repaired_notice(added)],
            })
        })
    }
}

/// The Messages line of a repair that added `added` dots.
pub(crate) fn repaired_notice(added: usize) -> Notice {
    let line = if added == 0 {
        Translatable::new(ids::NOTICE_PIN_JUNCTIONS_NONE)
    } else {
        Translatable::new(ids::NOTICE_PIN_JUNCTIONS_ADDED).arg("count", added.to_string())
    };
    Notice::new(NoticeLevel::Info, line)
}
