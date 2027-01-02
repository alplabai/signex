//! The answer of `annotate_schematic_quietly` and
//! `force_annotate_all_schematics` names what the run did not read and what it
//! left as it was, and a run that changed nothing because it was refused or
//! rolled back is never answered as one that went through.

use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{SelectedItem, SelectedKind};

use super::annotate_command_tests::{held_refs, run_named, show_root_tab};
use super::annotate_tests::{
    child_path, make_child_newer_minor, notice_detail, project, root_refs, sheet_of, unit,
};
use crate::app::Signex;
use crate::app::command::CommandOutcome;
use crate::app::document_lease::tests::{hold, holder_host};
use crate::app::handlers::menu::export::tests::open_with;

const QUIETLY: &str = "annotate_schematic_quietly";
const FORCE: &str = "force_annotate_all_schematics";

/// A root with `R?` in a tab and a closed child with `C?`.
fn two_sheets() -> (Signex, PathBuf) {
    let (mut app, dir) = project(vec![unit("R?", 1, 0.0)], vec![unit("C?", 1, 0.0)]);
    show_root_tab(&mut app, &dir);
    (app, dir)
}

fn run(app: &mut Signex, id: &str, dir: &Path) -> CommandOutcome {
    run_named(app, id, &dir.join("a_root.snxsch"))
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("the run answers: {other:?}"),
    }
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("the run is refused: {other:?}"),
    }
}

/// The sheets a list of the answer names, as (file name, reason).
fn listed(answer: &Value, list: &str) -> Vec<(String, String)> {
    let text = |value: &Value| value.as_str().expect("text").to_string();
    answer[list]
        .as_array()
        .unwrap_or_else(|| panic!("`{list}` is a list: {answer}"))
        .iter()
        .map(|row| {
            let path = text(&row["path"]);
            let name = Path::new(&path).file_name().expect("a file name");
            (name.to_string_lossy().into_owned(), text(&row["reason"]))
        })
        .collect()
}

fn one(name: &str, reason: &str) -> Vec<(String, String)> {
    vec![(name.to_string(), reason.to_string())]
}

#[test]
fn a_run_over_every_sheet_answers_two_empty_lists() {
    for id in [QUIETLY, FORCE] {
        let (mut app, dir) = two_sheets();

        let outcome = run(&mut app, id, &dir);

        std::fs::remove_dir_all(&dir).ok();
        let answer = answered(outcome);
        assert!(listed(&answer, "unread_sheets").is_empty(), "{id}");
        assert!(listed(&answer, "skipped_sheets").is_empty(), "{id}");
        assert_eq!(answer["sheets_changed"], 2, "{id}");
    }
}

#[test]
fn a_quiet_run_names_the_sheet_it_could_not_read() {
    let (mut app, dir) = two_sheets();
    std::fs::write(child_path(&dir), "not a schematic").expect("corrupt the child");

    let outcome = run(&mut app, QUIETLY, &dir);

    let root = root_refs(&app, &dir);
    std::fs::remove_dir_all(&dir).ok();
    let answer = answered(outcome);
    let unread = one("z_child.snxsch", "not_a_sheet");
    assert_eq!(listed(&answer, "unread_sheets"), unread);
    assert!(listed(&answer, "skipped_sheets").is_empty());
    assert_eq!(root, ["R1"], "the run goes on as before");
}

#[test]
fn a_run_names_a_placed_sheet_with_no_file() {
    for id in [QUIETLY, FORCE] {
        let (mut app, dir) = two_sheets();
        std::fs::remove_file(child_path(&dir)).expect("remove the child");

        let outcome = run(&mut app, id, &dir);

        std::fs::remove_dir_all(&dir).ok();
        let unread = one("z_child.snxsch", "missing");
        assert_eq!(listed(&answered(outcome), "unread_sheets"), unread, "{id}");
    }
}

/// A page the project lists and no symbol places is part of the project the
/// run was asked for.
#[test]
fn a_run_names_a_listed_page_with_no_file() {
    let (mut app, dir) = two_sheets();
    let pages = &mut app.document_state.projects[0].data.sheets;
    let mut page = pages[0].clone();
    page.filename = "gone.snxsch".to_string();
    pages.push(page);

    let outcome = run(&mut app, QUIETLY, &dir);

    std::fs::remove_dir_all(&dir).ok();
    let unread = one("gone.snxsch", "missing");
    assert_eq!(listed(&answered(outcome), "unread_sheets"), unread);
}

#[test]
fn a_run_names_a_placed_sheet_outside_the_folder() {
    let (mut app, dir) = two_sheets();
    let sheet = sheet_of(
        &["z_child.snxsch", "../outside.snxsch"],
        vec![unit("R?", 1, 0.0)],
    );
    open_with(&mut app.document_state, &dir.join("a_root.snxsch"), sheet);

    let outcome = run(&mut app, QUIETLY, &dir);

    std::fs::remove_dir_all(&dir).ok();
    let unread = one("outside.snxsch", "outside_project");
    assert_eq!(listed(&answered(outcome), "unread_sheets"), unread);
}

#[test]
fn a_quiet_run_names_the_read_only_sheet_it_left() {
    let (mut app, dir) = two_sheets();
    make_child_newer_minor(&dir);

    let outcome = run(&mut app, QUIETLY, &dir);

    std::fs::remove_dir_all(&dir).ok();
    let answer = answered(outcome);
    let skipped = one("z_child.snxsch", "read_only");
    assert_eq!(listed(&answer, "skipped_sheets"), skipped);
    assert!(listed(&answer, "unread_sheets").is_empty(), "it was read");
}

/// Nothing to number is no refusal, and the second run says what the first
/// one did although its notice is the same.
#[test]
fn a_run_with_nothing_to_number_answers_alike_each_time() {
    let (mut app, dir) = project(vec![unit("R1", 1, 0.0)], vec![unit("C1", 1, 0.0)]);
    show_root_tab(&mut app, &dir);
    make_child_newer_minor(&dir);

    let first = answered(run(&mut app, QUIETLY, &dir));
    let second = answered(run(&mut app, QUIETLY, &dir));

    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(first["sheets_changed"], 0);
    assert!(first["notice"].is_string(), "{first}");
    assert_eq!(first, second);
}

#[test]
fn a_quiet_run_tells_a_held_sheet_from_a_read_only_one() {
    let (app, dir) = two_sheets();
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    hold(&book, &child_path(&dir));

    let outcome = run(&mut app, QUIETLY, &dir);

    let notice = notice_detail(&app);
    std::fs::remove_dir_all(&dir).ok();
    let skipped = one("z_child.snxsch", "leased");
    assert_eq!(listed(&answered(outcome), "skipped_sheets"), skipped);
    assert!(notice.contains("z_child.snxsch"), "{notice}");
    assert!(!notice.contains("newer"), "{notice}");
    assert!(!notice.contains("read-only"), "{notice}");
}

#[test]
fn a_quiet_run_names_the_busy_sheet_it_left() {
    let (mut app, dir) = two_sheets();
    let child = child_path(&dir);
    app.document_state.pending_restores.begin(child.clone());
    app.document_state.pending_restores.cancel_retaining(&child);

    let outcome = run(&mut app, QUIETLY, &dir);

    std::fs::remove_dir_all(&dir).ok();
    let skipped = one("z_child.snxsch", "busy");
    assert_eq!(listed(&answered(outcome), "skipped_sheets"), skipped);
}

/// `R4294967295` seeds the counter, so the child's `R?` has no number left.
#[test]
fn a_quiet_run_names_the_sheet_it_could_not_number() {
    let root = vec![unit("C?", 1, 0.0), unit("R4294967295", 1, 10.0)];
    let (mut app, dir) = project(root, vec![unit("R?", 1, 0.0)]);
    show_root_tab(&mut app, &dir);

    let outcome = run(&mut app, QUIETLY, &dir);

    let root = root_refs(&app, &dir);
    std::fs::remove_dir_all(&dir).ok();
    let skipped = one("z_child.snxsch", "failed");
    assert_eq!(listed(&answered(outcome), "skipped_sheets"), skipped);
    assert_eq!(root, ["C1", "R4294967295"], "the run goes on as before");
}

/// A sheet the person left out of the run is no sheet the run skipped.
#[test]
fn a_sheet_unticked_in_the_dialog_is_not_listed_as_skipped() {
    let (mut app, dir) = two_sheets();
    let child = child_path(&dir);
    app.ui_state.annotate_dialog_open = true;
    app.ui_state.annotate_session.unticked.insert(child.clone());

    let outcome = run(&mut app, QUIETLY, &dir);

    let numbered = held_refs(&app, &child);
    std::fs::remove_dir_all(&dir).ok();
    let answer = answered(outcome);
    assert!(listed(&answer, "skipped_sheets").is_empty());
    assert_eq!(answer["sheets_changed"], 1);
    assert!(
        numbered.is_empty(),
        "the unticked sheet stays: {numbered:?}"
    );
}

/// A read-only sheet the person unticked was not part of the run, so no line
/// says that the run left it.
#[test]
fn a_read_only_sheet_unticked_in_the_dialog_is_named_nowhere() {
    let (mut app, dir) = two_sheets();
    make_child_newer_minor(&dir);
    app.ui_state.annotate_dialog_open = true;
    (app.ui_state.annotate_session.unticked).insert(child_path(&dir));

    let answer = answered(run(&mut app, QUIETLY, &dir));

    let notice = notice_detail(&app);
    std::fs::remove_dir_all(&dir).ok();
    assert!(listed(&answer, "skipped_sheets").is_empty(), "{answer}");
    assert!(answer.get("notice").is_none(), "{answer}");
    assert_eq!(notice, "", "the window is told nothing either");
}

/// Move a symbol of the sheet in view by 10 mm in `x`, as one undo step.
fn move_by_ten(app: &mut Signex, symbol: uuid::Uuid) {
    let moved = app.apply_engine_command(
        signex_engine::Command::MoveSelection {
            items: vec![SelectedItem::new(symbol, SelectedKind::Symbol)],
            dx: 10.0,
            dy: 0.0,
            keep_wires: false,
            wiring: signex_types::corner::DragWiringMode::Auto,
        },
        true,
        true,
    );
    assert!(moved, "fixture: the move must change the sheet");
}

/// The child's R7 has no number left after the root's C5 changed, so the
/// whole run is taken back: a step made before it is still there, and the
/// redo that is lost is named.
#[test]
fn a_forced_run_that_was_rolled_back_is_refused_with_the_sheet_and_the_reason() {
    let locked = unit("R4294967295", 1, 10.0);
    let moved = unit("C5", 1, 0.0);
    let (locked_id, moved_id) = (locked.uuid, moved.uuid);
    let (mut app, dir) = project(vec![moved, locked], vec![unit("R7", 1, 0.0)]);
    show_root_tab(&mut app, &dir);
    app.ui_state.annotate_locked.insert(locked_id);
    let root_path = dir.join("a_root.snxsch");
    move_by_ten(&mut app, moved_id);
    move_by_ten(&mut app, locked_id);
    let engine = app.document_state.engines.get_mut(&root_path);
    let undone = engine.expect("root engine").undo().expect("undo");
    assert!(undone.is_some(), "fixture: a step that can be redone");

    let outcome = run(&mut app, FORCE, &dir);

    let root = root_refs(&app, &dir);
    let engine = app.document_state.engines.get_mut(&root_path);
    let engine = engine.expect("root engine");
    let (x_after_run, can_redo) = (engine.document().symbols[0].position.x, engine.can_redo());
    let earlier = engine.undo().expect("undo").is_some();
    let x_after_undo = engine.document().symbols[0].position.x;
    std::fs::remove_dir_all(&dir).ok();
    let why = refusal(outcome);
    assert!(why.contains("z_child.snxsch"), "{why}");
    assert!(why.contains("the whole run was undone"), "{why}");
    assert!(!can_redo, "the run took the redo with it");
    assert!(why.contains("Any redo history"), "{why}");
    assert_eq!(root, ["C5", "R4294967295"], "nothing was changed");
    assert_eq!(x_after_run, 10.0, "the earlier step stands");
    assert!(earlier, "and can still be undone");
    assert_eq!(x_after_undo, 0.0);
}

/// The second refusal leaves the notice as the first one set it.
#[test]
fn a_forced_run_over_an_unreadable_sheet_is_refused_each_time() {
    let (mut app, dir) = two_sheets();
    std::fs::write(child_path(&dir), "not a schematic").expect("corrupt the child");

    let first = refusal(run(&mut app, FORCE, &dir));
    let second = refusal(run(&mut app, FORCE, &dir));

    let root = root_refs(&app, &dir);
    std::fs::remove_dir_all(&dir).ok();
    assert!(first.contains("z_child.snxsch"), "{first}");
    assert_eq!(first, second);
    assert_eq!(root, ["R?"], "nothing was changed");
}

/// The word is the one `unread_sheets` gives for the same sheet.
#[test]
fn a_command_client_gets_the_cause_word_and_a_person_the_readers_text() {
    let (mut app, dir) = two_sheets();
    std::fs::write(child_path(&dir), "not a schematic").expect("corrupt the child");

    let to_client = refusal(run(&mut app, FORCE, &dir));
    let task = app.handle_annotate(signex_engine::AnnotateMode::ResetAndRenumber);
    crate::app::path_ops::settle_task(&mut app, task);
    let to_person = notice_detail(&app);

    std::fs::remove_dir_all(&dir).ok();
    let cause = "(it could not be read: not_a_sheet)";
    assert!(to_client.contains(cause), "{to_client}");
    assert!(!to_client.contains("could not be parsed"), "{to_client}");
    assert!(to_person.contains("could not be parsed"), "{to_person}");
}

#[test]
fn a_forced_run_refused_over_a_held_sheet_says_it_is_held() {
    let (app, dir) = two_sheets();
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    hold(&book, &child_path(&dir));

    let why = refusal(run(&mut app, FORCE, &dir));

    std::fs::remove_dir_all(&dir).ok();
    assert!(why.contains("z_child.snxsch"), "{why}");
    assert!(why.contains("an extension holds it"), "{why}");
    assert!(!why.contains("newer"), "{why}");
}
