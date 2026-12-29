//! What the router does with a sheet plan's answer and notices, by plans made
//! here: no command of the core uses these yet (#2326).

use serde_json::json;
use signex_engine::{Command, SymbolFlag};
use signex_i18n_ids::{Translatable, ids};
use uuid::Uuid;

use super::core_route::run_core;
use super::queries::tests::app_with;
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::commands::{
    AskedAs, CommandCall, CommandPlan, CoreHandler, PlanRefusal, ReadSheet, RunShown, SheetAnswer,
    SheetPlan,
};
use crate::diagnostics::{DiagnosticLevel, logged_count, recent_entries};
use crate::keymap::AppCommandId;

/// U3 of the fixture sheet.
const PART: Uuid = Uuid::from_u128(7);
const SAID: &str = "said-by-a-core-plan-2326";

/// Sets U3's net tie flag to `value`, which starts out false.
fn plan(state: &DocumentState, value: bool, answer: SheetAnswer) -> CommandPlan {
    let line = Translatable::new(ids::NOTICE_EDIT_COMMAND_FAILED).arg("error", SAID);
    CommandPlan::Sheet(SheetPlan {
        sheet: state.edit_path().expect("a sheet").to_path_buf(),
        commands: vec![Command::SetSymbolFlag {
            symbol_id: PART,
            flag: SymbolFlag::NetTie,
            value,
        }],
        answer,
        shown: RunShown::COMMAND,
        asked: AskedAs::Operands,
        notices: vec![Notice::new(NoticeLevel::Info, line)],
    })
}

fn only_runs(
    state: &DocumentState,
    _: &CommandCall,
    _: &OperandValues,
) -> Result<CommandPlan, PlanRefusal> {
    Ok(plan(state, false, SheetAnswer::Ran))
}

fn reads_the_flag(
    state: &DocumentState,
    _: &CommandCall,
    _: &OperandValues,
) -> Result<CommandPlan, PlanRefusal> {
    let read = ReadSheet(Box::new(|sheet, notices, changed| {
        let part = sheet.symbols.iter().find(|symbol| symbol.uuid == PART);
        json!({
            "net_tie": part.map(|part| part.net_tie),
            "engine_notices": notices.len(),
            "changed": changed,
        })
    }));
    Ok(plan(state, true, SheetAnswer::Read(read)))
}

fn run(app: &mut Signex, handler: CoreHandler) -> CommandOutcome {
    let command = AppCommandId::new("set_net_tie").expect("a catalog id");
    run_core(app, &command, handler, &CommandArgs::none(), None).0
}

#[test]
fn an_answer_is_read_from_the_sheet_the_run_left_and_a_notice_needs_a_change() {
    let mut app = app_with(&[("routed.snxsch", 1)]);
    let before = logged_count(SAID);

    let unchanged = run(&mut app, only_runs);
    assert!(matches!(unchanged, CommandOutcome::Ran), "{unchanged:?}");
    assert_eq!(logged_count(SAID), before, "nothing changed");

    let CommandOutcome::Answered(answer) = run(&mut app, reads_the_flag) else {
        panic!("not answered");
    };
    assert_eq!(
        answer,
        json!({"net_tie": true, "engine_notices": 0, "changed": true})
    );
    assert_eq!(logged_count(SAID), before + 1);
    let entries = recent_entries();
    let said = entries.iter().rfind(|entry| entry.message.contains(SAID));
    assert_eq!(said.map(|entry| entry.level), Some(DiagnosticLevel::Info));
}
