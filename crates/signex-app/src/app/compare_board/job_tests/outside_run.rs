//! `check_board_against_schematic` for a headless run's command client: a
//! sheet outside the run's folders refuses the whole check with why, never
//! a report without its parts, and changes nothing; a project with nothing
//! outside is checked as before. A part's library outside the folders is
//! refused the same way (`signex-cli/tests/outside_library.rs`).

use super::{FP_R1, FP_R2, FP_TP3, R1, R2, check, document, refusal, revisions, rig, run};

/// The project's root sheet outside the run's folders: the check is refused
/// whole, naming the sheet and none of its parts, and no document changes.
#[test]
fn a_run_with_a_sheet_outside_its_folders_refuses_the_whole_check() {
    let mut rig = rig();
    let inside = |path: &std::path::Path| !path.ends_with("root.snxsch");
    rig.app.limit_reads_to_run_folders(inside);
    let before = rig.app.document_state.open_documents_snapshot();
    let revisions_before = revisions(&rig);
    let board = document(&rig.board);

    let why = refusal(run(&mut rig, "check_board_against_schematic", &[&board]));

    let outside = "root.snxsch is outside the folders this run was given";
    assert!(why.contains(outside), "{why}");
    let folder = rig.root.parent().expect("the project folder");
    let told = why.replace(&folder.display().to_string(), "");
    for named in ["R1", "R2", "R7", "TP3", "10k", "22k", "4k7"] {
        assert!(!told.contains(named), "{why}");
    }
    for id in [R1, R2, FP_R1, FP_R2, FP_TP3] {
        assert!(!why.contains(&id.to_string()), "{why}");
    }
    assert_eq!(rig.app.document_state.open_documents_snapshot(), before);
    assert_eq!(revisions(&rig), revisions_before, "no edit");
    assert!(rig.app.ui_state.compare_board.is_none(), "no dialog");
}

/// Nothing outside the run's folders: the same report as without a run.
#[test]
fn a_run_with_nothing_outside_its_folders_checks_as_before() {
    let mut rig = rig();
    let plain = check(&mut rig);
    rig.app.limit_reads_to_run_folders(|_| true);

    let in_run = check(&mut rig);

    assert_eq!(in_run["differences"], plain["differences"], "{in_run}");
    assert_eq!(in_run["count"], 3, "{in_run}");
}
