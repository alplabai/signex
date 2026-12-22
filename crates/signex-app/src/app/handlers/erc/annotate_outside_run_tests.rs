//! A headless run's numbering runs and a project sheet outside the run's
//! folders (`docs/CLI.md`, "Only this run's folders are shown"): Annotate
//! and Reset Duplicate Designators refuse the whole run, naming the sheet
//! and the folder to allow, and change no sheet; a run holding every sheet
//! numbers as before.

use std::path::Path;

use super::annotate_command_tests::{changes, run_named, show_root_tab, triple};
use super::annotate_tests::{child_path, notice_detail, project, unit};
use crate::app::command::CommandOutcome;
use crate::app::path_ops::settle_task;

const OUTSIDE: &str = "is outside the folders this run was given";

/// The reason a command was refused for.
fn refusal(outcome: &CommandOutcome) -> String {
    use signex_i18n::RenderTranslatable;
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// Every annotate command refuses a project whose child sheet is outside
/// the run's folders before it numbers any sheet: the root's `R?` stays,
/// no draft of the child is opened, and the answer tells the child's path
/// and folder but none of its designators or ids.
#[test]
fn an_annotate_meeting_a_sheet_outside_the_run_is_refused_whole() {
    for id in [
        "annotate_schematic_quietly",
        "force_annotate_all_schematics",
    ] {
        let outside_part = unit("C7", 1, 0.0);
        let part_id = outside_part.uuid.to_string();
        let (mut app, dir) = project(vec![unit("R?", 1, 0.0)], vec![outside_part]);
        show_root_tab(&mut app, &dir);
        app.limit_reads_to_run_folders(|path| !path.ends_with("z_child.snxsch"));
        let child = child_path(&dir);
        let before = app.document_state.open_documents_snapshot();

        let outcome = run_named(&mut app, id, &dir.join("a_root.snxsch"));

        let after = app.document_state.open_documents_snapshot();
        std::fs::remove_dir_all(&dir).ok();
        let reason = refusal(&outcome);
        assert!(reason.contains(OUTSIDE), "{id}: {reason}");
        let folder = child.parent().expect("a folder").display();
        assert!(
            reason.contains(&format!("--allow-path {folder}")),
            "{id}: {reason}"
        );
        assert!(!reason.contains("C7"), "{id}: {reason}");
        assert!(!reason.contains(&part_id), "{id}: {reason}");
        assert_eq!(after, before, "{id}: no sheet changed, no draft opened");
        assert!(
            !after.contains_key(&child),
            "{id}: the child was not opened"
        );
    }
}

/// Reset Duplicate Designators, run in the window of a headless run, is
/// refused the same way: the root's duplicates keep their numbers.
#[test]
fn reset_duplicates_meeting_a_sheet_outside_the_run_changes_nothing() {
    let roots = vec![unit("R1", 1, 0.0), unit("R1", 1, 10.0)];
    let (mut app, dir) = project(roots, vec![unit("C7", 1, 0.0)]);
    app.limit_reads_to_run_folders(|path| !path.ends_with("z_child.snxsch"));
    let before = app.document_state.open_documents_snapshot();

    let task = app.handle_reset_duplicate_designators();
    settle_task(&mut app, task);

    let after = app.document_state.open_documents_snapshot();
    std::fs::remove_dir_all(&dir).ok();
    let notice = notice_detail(&app);
    assert!(notice.contains(OUTSIDE), "{notice}");
    assert!(!notice.contains("C7"), "{notice}");
    assert_eq!(after, before, "no sheet changed");
}

/// A run whose folders hold every sheet numbers the project as the window
/// does, the closed child included.
#[test]
fn an_annotate_in_a_run_holding_every_sheet_numbers_as_before() {
    let (mut app, dir) = project(vec![unit("R?", 1, 0.0)], vec![unit("C?", 1, 0.0)]);
    show_root_tab(&mut app, &dir);
    app.limit_reads_to_run_folders(|_: &Path| true);

    let outcome = run_named(
        &mut app,
        "annotate_schematic_quietly",
        &dir.join("a_root.snxsch"),
    );

    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(
        changes(&outcome),
        [
            triple("a_root.snxsch", "R?", "R1"),
            triple("z_child.snxsch", "C?", "C1"),
        ]
    );
}
