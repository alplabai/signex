//! #3675: what a DRC run says about its rules reads the same in Run DRC's
//! Messages lines and in `check_drc`'s warnings, both rendered from the
//! catalog's DRC notes. The batch side joins with #3646.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde_json::Value;
use signex_types::format::SnxPcb;
use signex_types::pcb::PcbBoard;
use signex_types::project::DrcRuleSet;

use crate::app::command::queries::check_drc_tests::drc_serial;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, Signex};
use crate::diagnostics::DiagnosticLevel;
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::panels::PanelMsg;

const BOARD: &str = "notes.snxpcb";

/// The notes this test's rules make, in the order both sides say them.
const NOTES: [&str; 4] = [
    "DRC rules: ignoring unrecognised entry (severity builtin::nope = error)",
    "DRC rule 'hv': there is no net class 'Hv'; the rule checks nothing",
    "DRC rule 'vbus': no net of this board is 'VBUS'; the rule checks nothing",
    "DRC: No clearance rule set on this board; 0.2 mm applies where no written rule does. Set it in Board Setup.",
];

/// The one remark of [`NOTES`]: info in Messages, not a warning (#3919).
const REMARK: &str = "DRC rule 'vbus': no net of this board is 'VBUS'; the rule checks nothing";

/// A board with no clearance set, so the run takes the default.
fn bare_board() -> PcbBoard {
    let mut board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    board.setup = None;
    board
}

/// This machine's rules: a severity entry no rule has, a rule for a class
/// that does not exist and one for a net the board lacks.
fn machine_rules() -> DrcRuleSet {
    DrcRuleSet {
        severity: BTreeMap::from([("builtin::nope".to_string(), "error".to_string())]),
        dsl: Some(
            "rule hv on clearance when class == \"Hv\" require clearance >= 0.6mm then error\n\
             rule vbus on clearance when net == \"VBUS\" require clearance >= 0.6mm then warning"
                .into(),
        ),
        ..DrcRuleSet::default()
    }
}

/// The board written and open in its tab, in the project.
fn notes_app(dir: &tempfile::TempDir) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.machine_rules.drc = machine_rules();
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    let path = dir.path().join(BOARD);
    let text = SnxPcb::new(bare_board()).write_string().expect("encode");
    std::fs::write(&path, text).expect("write board");
    app.open_pcb_tab(path.clone(), BOARD.into(), bare_board());
    (app, path)
}

/// A line one of the run's notes would be.
fn is_note(line: &str) -> bool {
    line.starts_with("DRC rules: ")
        || line.starts_with("DRC rule '")
        || line.starts_with("DRC: No clearance rule set")
}

/// Run DRC pressed in the DRC panel, settled; the Messages lines it wrote,
/// each with its level.
fn press_run_drc(app: &mut Signex) -> Vec<(DiagnosticLevel, String)> {
    let _ = crate::diagnostics::init_logging();
    let since = crate::diagnostics::newest_entry_id().unwrap_or(0);
    let task = app.update(Message::Dock(DockMessage::Panel(PanelMsg::RunDrc)));
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the run lands");
    crate::diagnostics::recent_entries()
        .into_iter()
        .filter(|e| e.id > since)
        .map(|e| (e.level, e.message))
        .collect()
}

/// `check_drc` of the board at `path`, answered.
fn check_drc(app: &mut Signex, path: &std::path::Path) -> Value {
    let id = AppCommandId::new("check_drc").expect("a catalog id");
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&id, &[document.as_str()]).expect("operands parse");
    let answer = match app.run_query(&id, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    };
    match answer {
        CommandOutcome::Answered(report) => report,
        other => panic!("not answered: {other:?}"),
    }
}

#[test]
fn run_drc_and_check_drc_say_the_same_notes() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = notes_app(&dir);
    let logged: Vec<(DiagnosticLevel, String)> = press_run_drc(&mut app)
        .into_iter()
        .filter(|(_, line)| is_note(line))
        .collect();
    let messages: Vec<String> = logged.iter().map(|(_, line)| line.clone()).collect();
    // #3919: the remark stays a Run DRC info line and is not a warning of
    // check_drc.
    assert!(
        logged.contains(&(DiagnosticLevel::Info, REMARK.to_string())),
        "{logged:?}"
    );
    let report = check_drc(&mut app, &path);
    let warnings: Vec<String> = report["warnings"]
        .as_array()
        .expect("warnings")
        .iter()
        .filter_map(Value::as_str)
        .filter(|line| is_note(line))
        .map(str::to_string)
        .collect();
    assert_eq!(messages, NOTES, "{report}");
    let without_remarks: Vec<&String> = messages
        .iter()
        .filter(|line| line.as_str() != REMARK)
        .collect();
    assert_eq!(
        warnings.iter().collect::<Vec<_>>(),
        without_remarks,
        "{report}"
    );
}
