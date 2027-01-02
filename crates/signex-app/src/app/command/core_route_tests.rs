//! What the router does with a sheet plan's answer and notices, by plans made
//! here, and which core commands take no document (#2326).

use std::collections::BTreeSet;

use serde_json::json;
use signex_engine::{Command, SymbolFlag};
use signex_i18n_ids::{Translatable, ids};
use uuid::Uuid;

use super::core_route::{RunBy, run_core, takes_document};
use super::operand_handlers::asked_right;
use super::queries::tests::app_with;
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::core::event::{Notice, NoticeLevel};
use crate::app::core::operand_value::OperandValues;
use crate::app::state::DocumentState;
use crate::app::state::commands::{
    AskedAs, CommandCall, CommandPlan, CoreHandler, PlanFn, PlanRefusal, ReadSheet, RunShown,
    SheetAnswer, SheetPlan, core_commands,
};
use crate::diagnostics::DiagnosticLevel;
use crate::keymap::AppCommandId;
use crate::test_scope::OwnLines;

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

fn run(app: &mut Signex, plan: PlanFn) -> CommandOutcome {
    let command = AppCommandId::new("set_net_tie").expect("a catalog id");
    let right = asked_right(app, &command).expect("the person may run it");
    let by = (&command, RunBy::Right(&right));
    run_core(app, by, CoreHandler::new(plan), &CommandArgs::none(), None).0
}

/// A command that cannot name its document leaves the typing run on the sheet
/// in view (docs/DECISIONS.md, 2027-01-02). Only the edits of an Export Job
/// are such commands: a new one needs that decision looked at first.
#[test]
fn only_the_export_job_edits_take_no_document() {
    let app = app_with(&[("routed.snxsch", 1)]);
    let without: BTreeSet<&str> = (core_commands().map(|(id, _)| id))
        .filter(|id| !takes_document(&app, &AppCommandId::new(*id).expect("a catalog id")))
        .collect();
    let job_edits = BTreeSet::from([
        "add_job_output",
        "set_job_gerber_apertures",
        "set_job_gerber_format",
        "set_job_gerber_layers",
        "set_job_gerber_legend_clip",
        "set_job_gerber_units",
        "set_job_gerber_zeros",
        "set_job_output",
        "set_job_profile",
        "set_job_triggers",
    ]);
    assert_eq!(without, job_edits);
}

#[test]
fn an_answer_is_read_from_the_sheet_the_run_left_and_a_notice_needs_a_change() {
    let mut app = app_with(&[("routed.snxsch", 1)]);
    // The runs are made with the app, on this thread.
    let caught = OwnLines::begin();

    let unchanged = run(&mut app, only_runs);
    assert!(matches!(unchanged, CommandOutcome::Ran), "{unchanged:?}");
    assert_eq!(caught.count(SAID), 0, "nothing changed");

    let CommandOutcome::Answered(answer) = run(&mut app, reads_the_flag) else {
        panic!("not answered");
    };
    assert_eq!(
        answer,
        json!({"net_tie": true, "engine_notices": 0, "changed": true})
    );
    assert_eq!(caught.count(SAID), 1);
    let entries = caught.lines();
    let said = entries.iter().rfind(|entry| entry.message.contains(SAID));
    assert_eq!(said.map(|entry| entry.level), Some(DiagnosticLevel::Info));
}
