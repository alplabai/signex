//! #2923, mockup row 4: the Tools ▸ Reports rows Board Print… and Export
//! Net Lengths (CSV)… run on the existing Board Print / PDF and board report
//! CSV paths.

use signex_output::BoardReportKind;

use super::tests::{app_with_board, output, run};
use super::{BoardOutputDialog, BoardOutputMsg};
use crate::app::handlers::menu::export::settle;

#[test]
fn board_print_opens_board_print_on_the_board_in_view() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    run(&mut app, "board_print");
    let Some(BoardOutputDialog::Print(state)) = app.ui_state.board_output.dialog.as_deref() else {
        panic!("Board Print / PDF did not open");
    };
    assert_eq!(state.board, board);
}

/// The row exports the Net Lengths table whatever table Board Reports
/// shows; Export Report as CSV… still exports the table in view.
#[test]
fn export_net_lengths_csv_exports_the_net_lengths_table() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board) = app_with_board(dir.path());
    run(&mut app, "board_report_bom");
    assert_eq!(
        app.board_csv_target(Some(BoardReportKind::NetLength)),
        Some((board.clone(), BoardReportKind::NetLength))
    );
    assert_eq!(
        app.board_csv_target(None),
        Some((board.clone(), BoardReportKind::Bom))
    );

    // The row asks for a file and leaves Board Reports as it was.
    app.document_view.error_notice = None;
    run(&mut app, "export_net_lengths_csv");
    assert!(app.document_view.error_notice.is_none());
    assert!(matches!(
        app.ui_state.board_output.dialog.as_deref(),
        Some(BoardOutputDialog::Reports(state)) if state.report.kind == BoardReportKind::Bom
    ));

    // The file it picks gets the Net Lengths table.
    let file = dir.path().join("net-lengths.csv");
    let task = output(
        &mut app,
        BoardOutputMsg::CsvPathChosen {
            board,
            kind: BoardReportKind::NetLength,
            path: crate::io_ports::SavePick::for_test(file.clone()),
        },
    );
    settle(&mut app, task);
    let csv = std::fs::read_to_string(&file).expect("the CSV was written");
    assert!(
        csv.lines().any(|line| line.starts_with("VCC,")),
        "a row per net: {csv}"
    );
}

#[test]
fn export_net_lengths_csv_without_a_board_is_refused() {
    let (mut app, _task) = crate::app::Signex::new();
    let command = crate::keymap::AppCommandId::new("export_net_lengths_csv").unwrap();
    let (outcome, _) =
        app.dispatch_command_reporting(&command, crate::app::command::CommandArgs::none(), None);
    assert!(
        matches!(
            outcome,
            crate::app::command::CommandOutcome::Disabled { .. }
        ),
        "{outcome:?}"
    );
}
