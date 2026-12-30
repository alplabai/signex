//! #2326: `filter_drc_results` answers in a run that has no window, as a
//! script asks it.

use super::pcb_drc_results_tests::{answer, board_app, document, run_drc};
use crate::app::command::CommandArgs;
use crate::app::command::queries::check_drc_tests::drc_serial;
use crate::keymap::AppCommandId;

#[test]
fn the_filter_answers_the_rows_without_a_window() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    run_drc(&mut app);
    let command = AppCommandId::new("filter_drc_results").expect("a catalog id");
    let board = document(&path);
    let args = CommandArgs::parse_operands(&command, &[board.as_str(), "rule=builtin::short"])
        .expect("operands parse");

    let (outcome, _task) = app.run_headless_command_in_test(&command, args);

    let got = answer(outcome);
    assert_eq!(got["ran"], true, "{got}");
    assert_eq!(got["violations"], 2, "{got}");
    assert_eq!(got["rows"].as_array().map(Vec::len), Some(1), "{got}");
    assert_eq!(got["rows"][0]["rule"], "builtin::short");
}
