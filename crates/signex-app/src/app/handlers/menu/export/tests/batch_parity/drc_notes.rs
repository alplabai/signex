//! #3675: the notes a DRC run says about its rules read the same in the
//! app's Run DRC Messages lines and in `signex-batch outjob`'s Validate
//! notes, both rendered in en-US from the catalog's DRC notes.
//!
//! The `BoardNotes` fixture is the `board` project storing DRC rules that
//! make notes and no finding: a severity entry no rule has, a rule for a net
//! class that does not exist and one for a net the board lacks.

use std::sync::OnceLock;

use super::Fixture;
use super::outjob::batch_runs;
use crate::app::command::queries::check_drc_tests::drc_serial;
use crate::app::handlers::menu::export::settle;

const PROJECT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../signex-batch/tests/fixtures/board/board.snxprj"
));

/// The Export Job over the `board` fixture: its Validate runs DRC.
const BOARD_JOB: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../signex-batch/tests/fixtures/outjob/board.snxout"
));

/// The project file's last key; the rules go after it.
const LAST: &str = "  \"enable_git\": false\n}";

/// The stored DRC rules.
const RULES: &str = r#"  "enable_git": false,
  "rules": {
    "schema": 1,
    "drc": {
      "severity": { "builtin::nope": "error" },
      "dsl": "rule hv on clearance when class == \"Hv\" require clearance >= 0.6mm then error\nrule vbus on clearance when net == \"VBUS\" require clearance >= 0.6mm then warning"
    }
  }
}"#;

/// The notes the rules make, in the order both sides say them.
const NOTES: [&str; 3] = [
    "DRC rules: ignoring unrecognised entry (severity builtin::nope = error)",
    "DRC rule 'hv': there is no net class 'Hv'; the rule checks nothing",
    "DRC rule 'vbus': no net of this board is 'VBUS'; the rule checks nothing",
];

/// The `board` project with the rules above stored.
pub(super) fn project() -> &'static [u8] {
    static FILE: OnceLock<Vec<u8>> = OnceLock::new();
    FILE.get_or_init(|| {
        let text = String::from_utf8(PROJECT.to_vec()).expect("the project is UTF-8");
        assert!(text.contains(LAST), "the board project changed");
        text.replacen(LAST, RULES, 1).into_bytes()
    })
}

/// A line one of the run's notes would be.
fn is_note(line: &str) -> bool {
    line.starts_with("DRC rules: ")
        || line.starts_with("DRC rule '")
        || line.starts_with("DRC: No clearance rule set")
}

/// Run DRC of the fixture's open board, settled: the Messages lines it
/// wrote that are notes.
fn run_drc_notes() -> Vec<String> {
    let project = tempfile::tempdir().expect("a project folder");
    let mut app = super::gui::open_at(Fixture::BoardNotes, project.path());
    let path = project.path().join("board.snxpcb");
    let board = app
        .document_state
        .pcb_board(&path)
        .cloned()
        .expect("the board is open");
    let _ = crate::diagnostics::init_logging();
    let since = crate::diagnostics::newest_entry_id().unwrap_or(0);
    let task = app.start_pcb_drc(path, board);
    settle(&mut app, task);
    crate::diagnostics::recent_entries()
        .into_iter()
        .filter(|e| e.id > since && is_note(&e.message))
        .map(|e| e.message)
        .collect()
}

#[test]
fn run_drc_and_the_batch_validate_say_the_same_drc_notes() {
    let _serial = drc_serial();
    let from_app = run_drc_notes();
    let (outcome, _files) = batch_runs(Fixture::BoardNotes, BOARD_JOB);
    let from_batch: Vec<String> = outcome
        .stderr
        .iter()
        .filter(|line| is_note(line))
        .cloned()
        .collect();
    assert_eq!(from_app, NOTES, "{:?}", outcome.stderr);
    assert_eq!(from_batch, from_app, "{:?}", outcome.stderr);
}
