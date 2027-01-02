//! A numbering run from the window says which sheets of the project it did not
//! read, and that new designators may repeat theirs.

use std::path::{Path, PathBuf};

use signex_engine::AnnotateMode::{self, Incremental, ResetAndRenumber, ResetOnly};
use signex_i18n::RenderTranslatable;

use super::annotate_command_tests::{run_named, show_root_tab};
use super::annotate_tests::{
    child_path, make_child_newer_minor, notice_detail, project, root_refs, sheet_of, unit,
};
use crate::app::Signex;
use crate::app::command::CommandOutcome;
use crate::app::handlers::menu::export::tests::open_with;
use crate::app::path_ops::settle_task;
use crate::test_scope::OwnLines;

/// A root with `R?` in a tab and a closed child with `C?`.
fn two_sheets() -> (Signex, PathBuf) {
    let (mut app, dir) = project(vec![unit("R?", 1, 0.0)], vec![unit("C?", 1, 0.0)]);
    show_root_tab(&mut app, &dir);
    (app, dir)
}

/// Run `mode` as the menu and the Annotate dialog do.
fn run(app: &mut Signex, mode: AnnotateMode) {
    let task = app.handle_annotate(mode);
    settle_task(app, task);
}

/// Place the child and a sheet outside the folder on the root.
fn place_one_outside(app: &mut Signex, dir: &Path) {
    let sheet = sheet_of(
        &["z_child.snxsch", "../outside.snxsch"],
        vec![unit("R?", 1, 0.0)],
    );
    open_with(&mut app.document_state, &dir.join("a_root.snxsch"), sheet);
}

fn notice_title(app: &Signex) -> String {
    let notice = app.document_view.error_notice.as_ref();
    notice
        .map(|notice| notice.title.render_en_us())
        .unwrap_or_default()
}

#[test]
fn a_quiet_run_tells_the_person_which_placed_sheet_has_no_file() {
    let (mut app, dir) = two_sheets();
    std::fs::remove_file(child_path(&dir)).expect("remove the child");
    let caught = OwnLines::begin();

    run(&mut app, Incremental);

    let root = root_refs(&app, &dir);
    let (title, notice) = (notice_title(&app), notice_detail(&app));
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(root, ["R1"], "the run goes on as before");
    assert!(
        notice.contains("z_child.snxsch (its file is not there)"),
        "{notice}"
    );
    assert!(notice.contains("new ones may repeat them"), "{notice}");
    assert_eq!(title, "Annotate Left Out Sheets");
    assert!(caught.said("its file is not there"), "Messages has it too");
}

#[test]
fn a_forced_run_names_a_missing_and_an_outside_sheet_in_one_notice() {
    for mode in [ResetAndRenumber, ResetOnly] {
        let (mut app, dir) = two_sheets();
        place_one_outside(&mut app, &dir);
        std::fs::remove_file(child_path(&dir)).expect("remove the child");

        run(&mut app, mode);

        let notice = notice_detail(&app);
        let above = dir.parent().expect("a parent").display().to_string();
        std::fs::remove_dir_all(&dir).ok();
        assert!(
            notice.contains("z_child.snxsch (its file is not there)"),
            "{mode:?}: {notice}"
        );
        assert!(
            notice
                .contains("outside.snxsch (it is outside the folder of the sheet that places it)"),
            "{mode:?}: {notice}"
        );
        assert!(!notice.contains(&above), "{mode:?}: {notice}");
    }
}

#[test]
fn a_quiet_run_tells_the_person_why_a_sheet_could_not_be_read() {
    let (mut app, dir) = two_sheets();
    std::fs::write(child_path(&dir), "not a schematic").expect("corrupt the child");

    run(&mut app, Incremental);

    let notice = notice_detail(&app);
    std::fs::remove_dir_all(&dir).ok();
    assert!(
        notice.contains("z_child.snxsch (it could not be read: "),
        "{notice}"
    );
    assert!(notice.contains("could not be parsed"), "{notice}");
}

/// Both gaps of one run stand in one card; neither takes the other's place.
#[test]
fn a_sheet_not_read_and_a_read_only_one_are_in_the_same_notice() {
    let (mut app, dir) = two_sheets();
    place_one_outside(&mut app, &dir);
    make_child_newer_minor(&dir);

    run(&mut app, Incremental);

    let notice = notice_detail(&app);
    std::fs::remove_dir_all(&dir).ok();
    assert!(notice.contains("outside.snxsch (it is outside"), "{notice}");
    assert!(notice.contains("z_child.snxsch"), "{notice}");
    assert!(notice.contains("newer Signex"), "{notice}");
}

#[test]
fn a_run_that_read_every_sheet_raises_no_notice() {
    for mode in [Incremental, ResetAndRenumber, ResetOnly] {
        let (mut app, dir) = two_sheets();

        run(&mut app, mode);

        let notice = notice_detail(&app);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(notice, "", "{mode:?}");
    }
}

/// The answer names the sheet in `unread_sheets`; its `notice` stays the line
/// over sheets that were read and left. The window is told all the same.
#[test]
fn a_command_run_tells_the_window_and_keeps_its_answer() {
    let (mut app, dir) = two_sheets();
    std::fs::remove_file(child_path(&dir)).expect("remove the child");

    let root = dir.join("a_root.snxsch");
    let outcome = run_named(&mut app, "annotate_schematic_quietly", &root);

    let notice = notice_detail(&app);
    std::fs::remove_dir_all(&dir).ok();
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("the run answers: {outcome:?}");
    };
    assert_eq!(answer["unread_sheets"][0]["reason"], "missing");
    assert!(answer.get("notice").is_none(), "{answer}");
    assert!(notice.contains("z_child.snxsch"), "{notice}");
}

/// Reset the duplicates as the menu does.
fn reset_duplicates(app: &mut Signex) -> String {
    let task = app.handle_reset_duplicate_designators();
    settle_task(app, task);
    notice_detail(app)
}

/// Two R1 on the sheet read are reset. The sheet that was not read may hold
/// one more, which nobody looked for. The same with nothing found to reset.
#[test]
fn a_reset_of_duplicates_names_the_sheets_it_did_not_look_at() {
    for (other, left) in [("R1", ["R?", "R?"]), ("R2", ["R1", "R2"])] {
        let root = vec![unit("R1", 1, 0.0), unit(other, 1, 10.0)];
        let (mut app, dir) = project(root, vec![unit("R1", 1, 0.0)]);
        show_root_tab(&mut app, &dir);
        std::fs::remove_file(child_path(&dir)).expect("remove the child");

        let notice = reset_duplicates(&mut app);

        let root = root_refs(&app, &dir);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(root, left);
        assert!(
            notice.contains("z_child.snxsch (its file is not there)"),
            "{notice}"
        );
        assert!(
            notice.contains("Duplicates on a sheet it did not read are not found and not reset"),
            "{notice}"
        );
        assert!(!notice.contains("new ones may repeat"), "{notice}");
    }
}

/// Both gaps stand in one card, and a second run says both again.
#[test]
fn a_reset_of_duplicates_names_an_outside_and_a_read_only_sheet_together() {
    let (mut app, dir) = two_sheets();
    place_one_outside(&mut app, &dir);
    make_child_newer_minor(&dir);

    let notices = [reset_duplicates(&mut app), reset_duplicates(&mut app)];

    std::fs::remove_dir_all(&dir).ok();
    for notice in notices {
        assert!(notice.contains("outside.snxsch (it is outside"), "{notice}");
        assert!(notice.contains("newer Signex"), "{notice}");
    }
}

#[test]
fn a_reset_of_duplicates_that_read_every_sheet_raises_no_notice() {
    let (mut app, dir) = two_sheets();

    let notice = reset_duplicates(&mut app);

    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(notice, "");
}

/// A sheet that could not be saved refuses the change, here because two
/// parts share a uuid. The card says so, and names the read-only sheet too.
#[test]
fn a_refused_reset_of_duplicates_keeps_its_refusal_beside_a_read_only_sheet() {
    let part = unit("C8", 1, 20.0);
    let mut twin = part.clone();
    twin.reference = "C9".into();
    let root = vec![unit("R1", 1, 0.0), unit("R1", 1, 10.0), part, twin];
    let (mut app, dir) = project(root, vec![unit("C1", 1, 0.0)]);
    show_root_tab(&mut app, &dir);
    make_child_newer_minor(&dir);

    let notice = reset_duplicates(&mut app);

    let (root, title) = (root_refs(&app, &dir), notice_title(&app));
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(root, ["R1", "R1", "C8", "C9"], "nothing was changed");
    assert_eq!(title, "Annotate Refused");
    assert!(notice.contains("refused the change"), "{notice}");
    assert!(notice.contains("newer Signex"), "{notice}");
}
