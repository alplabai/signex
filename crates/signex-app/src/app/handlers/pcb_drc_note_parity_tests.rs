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
    board_app(dir, bare_board())
}

/// `board` written and open in its tab, in the project, under this test's
/// machine rules.
fn board_app(dir: &tempfile::TempDir, board: PcbBoard) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.machine_rules.drc = machine_rules();
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    let path = dir.path().join(BOARD);
    let text = SnxPcb::new(board.clone()).write_string().expect("encode");
    std::fs::write(&path, text).expect("write board");
    app.open_pcb_tab(path.clone(), BOARD.into(), board);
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

/// #4013: a pour whose fill could not be computed is a Messages warning of
/// Run DRC naming the pour and the reason, the same line `check_drc` warns,
/// and the run is not clean.
#[test]
fn run_drc_and_check_drc_name_a_pour_whose_fill_failed() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let mut board = bare_board();
    let pour_id = uuid::Uuid::from_u128(0x4013);
    board.zones = vec![
        serde_json::from_value(serde_json::json!({
            "uuid": pour_id, "net": 0, "layer": "TopCopper",
            "fill_type": "pour", "fill_mode": "hatched",
            "hatch_width": 0.000_001, "hatch_gap": 0.000_001,
            "outline": [{"x": 1.0, "y": 1.0}, {"x": 9.0, "y": 1.0}, {"x": 9.0, "y": 9.0}],
        }))
        .expect("a pour"),
    ];
    let (mut app, path) = board_app(&dir, board);
    let named = |line: &str| line.contains(&format!("pour {pour_id} was not checked"));
    let logged: Vec<(DiagnosticLevel, String)> = press_run_drc(&mut app)
        .into_iter()
        .filter(|(_, line)| named(line))
        .collect();
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert_eq!(logged[0].0, DiagnosticLevel::Warning);
    assert!(logged[0].1.contains("hatch"), "{logged:?}");
    let done = (app.document_state.pcb_drc.done_for(&path)).expect("the run landed");
    assert!(!done.report.is_clean());
    let report = check_drc(&mut app, &path);
    let warnings: Vec<&str> = (report["warnings"].as_array().expect("warnings").iter())
        .filter_map(Value::as_str)
        .filter(|line| named(line))
        .collect();
    assert_eq!(warnings.len(), 1, "{report}");
    // Messages caps a line's length; the cut keeps the pour and the reason.
    let shown = logged[0].1.trim_end_matches("...");
    assert!(warnings[0].starts_with(shown), "{report}");
}

/// #4244: a footprint that still has the SOT-23 stock land drawn mirrored
/// before 0.0.2 (turned 90°) is a Messages warning of Run DRC, and the same
/// line is a warning and a caution of `check_drc`.
#[test]
fn run_drc_and_check_drc_name_an_old_mirrored_stock_land() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let pad = |n: u128, x: f64, y: f64| {
        serde_json::json!({
            "uuid": uuid::Uuid::from_u128(0x4244_0000 + n), "number": n.to_string(),
            "pad_type": "smd", "shape": "rect",
            "position": {"x": x, "y": y}, "size": {"x": 0.8, "y": 0.9},
            "drill": null, "layers": ["TopCopper"], "net": null,
        })
    };
    let mut board = bare_board();
    board.footprints = vec![
        serde_json::from_value(serde_json::json!({
            "uuid": uuid::Uuid::from_u128(0x4244), "reference": "Q1",
            "footprint_id": "SOT-23", "position": {"x": 20.0, "y": 10.0},
            "rotation": 90.0, "layer": "TopCopper",
            "pads": [pad(1, -0.95, -1.0), pad(2, 0.95, -1.0), pad(3, 0.0, 1.0)],
        }))
        .expect("a footprint"),
    ];
    let (mut app, path) = board_app(&dir, board);
    let named =
        |line: &str| line.starts_with("DRC: footprint Q1 has the mirrored stock land SOT-23, ");
    let logged: Vec<(DiagnosticLevel, String)> = press_run_drc(&mut app)
        .into_iter()
        .filter(|(_, line)| named(line))
        .collect();
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert_eq!(logged[0].0, DiagnosticLevel::Warning);
    let report = check_drc(&mut app, &path);
    let listed = |key: &str| -> Vec<String> {
        (report[key].as_array().into_iter().flatten())
            .filter_map(Value::as_str)
            .filter(|line| named(line))
            .map(str::to_string)
            .collect()
    };
    let warnings = listed("warnings");
    assert_eq!(warnings.len(), 1, "{report}");
    // That it is a caution, not a gap, is not in the JSON (`cautions` and
    // `gaps` are not serialised, and this board's rules already make the
    // run incomplete): signex-drc's
    // `an_old_land_caution_leaves_the_run_clean_and_validate_passing` pins it.
    // Messages keeps the whole line past its length cap: the advice for a
    // part without a library reference, an own copy and a routed board too.
    assert_eq!(logged[0].1, warnings[0], "{report}");
    assert!(
        (logged[0].1).ends_with(
            "A routed board needs rerouting after the replacement, then a new DRC run."
        ),
        "{logged:?}"
    );
}
