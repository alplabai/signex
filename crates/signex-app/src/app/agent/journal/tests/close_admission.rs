//! #4224: a project's close says an admission journal failure once per
//! failure run, as a drain does: one already said is not said again, a
//! different one is, and edit and access lines are each said. A close
//! after the folder moved, before the rename's answer, still says every
//! line (Hakan 2026-12-22).

use std::path::Path;

use super::super::Journal;
use super::super::tests_support::queue_line_for;
use super::rebind::{Scene, edit_line, scene};
use super::rename_wait::close;
use crate::app::handlers::menu::export::settle;
use crate::test_scope::OwnLines;

/// How often `lines` named the journal `journal` of the project in `dir`.
fn said_for(lines: &OwnLines, dir: &Path, journal: Journal) -> usize {
    let needle = dir.join(".signex").join(journal.file_name());
    lines.count(&needle.display().to_string())
}

/// The `.signex` folder replaced by a file: every append is refused.
fn journals_unwritable(scene: &Scene) {
    let folder = scene.old.join(".signex");
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::write(&folder, b"not a folder").unwrap();
}

/// An admission line held where no task is returned, as admission makes it.
fn hold_admission(scene: &mut Scene, command: &str) {
    let file = scene.old.join("Foo.snxprj");
    let subject = scene.app.agent_subject();
    (scene.app).hold_journal_line(&file, Journal::Admission, edit_line(command), subject);
}

/// An admission line drained, its failure said: the failure run begins.
fn admission_failure_said(scene: &mut Scene) -> usize {
    let before = said_for(&scene.lines, &scene.old, Journal::Admission);
    let first = queue_line_for(
        &mut scene.app,
        scene.project,
        Journal::Admission,
        edit_line("first"),
    );
    settle(&mut scene.app, first);
    let said = said_for(&scene.lines, &scene.old, Journal::Admission);
    assert_eq!(said - before, 1, "the first failure is said");
    said
}

#[test]
fn a_close_does_not_say_an_admission_failure_already_said_again() {
    let mut scene = scene();
    journals_unwritable(&scene);
    let said = admission_failure_said(&mut scene);
    hold_admission(&mut scene, "waiting_1");
    hold_admission(&mut scene, "waiting_2");

    let closed = close(&mut scene);
    settle(&mut scene.app, closed);

    assert_eq!(said_for(&scene.lines, &scene.old, Journal::Admission), said);
}

#[test]
fn a_different_admission_failure_at_close_is_still_said_once() {
    let mut scene = scene();
    journals_unwritable(&scene);
    let said = admission_failure_said(&mut scene);
    // Another failure now: the folder is back, the journal's name a folder.
    let folder = scene.old.join(".signex");
    std::fs::remove_file(&folder).unwrap();
    std::fs::create_dir_all(folder.join(Journal::Admission.file_name())).unwrap();
    hold_admission(&mut scene, "waiting_1");
    hold_admission(&mut scene, "waiting_2");

    let closed = close(&mut scene);
    settle(&mut scene.app, closed);

    assert_eq!(
        said_for(&scene.lines, &scene.old, Journal::Admission) - said,
        1
    );
}

#[test]
fn edit_lines_not_written_at_close_are_each_said() {
    let mut scene = scene();
    journals_unwritable(&scene);
    let said = said_for(&scene.lines, &scene.old, Journal::Edits);
    scene.held(scene.project, "waiting_1");
    scene.held(scene.project, "waiting_2");

    let closed = close(&mut scene);
    settle(&mut scene.app, closed);

    assert_eq!(said_for(&scene.lines, &scene.old, Journal::Edits) - said, 2);
}

/// The close after the move, before the rename's answer: each admission
/// line not written is said, its failure already said or not.
#[test]
fn a_close_mid_rename_after_the_move_says_each_admission_line() {
    let mut scene = scene();
    journals_unwritable(&scene);
    admission_failure_said(&mut scene);
    std::fs::remove_file(scene.old.join(".signex")).unwrap();
    hold_admission(&mut scene, "queued_1");
    hold_admission(&mut scene, "queued_2");
    let said = said_for(&scene.lines, &scene.old, Journal::Admission)
        + said_for(&scene.lines, &scene.new, Journal::Admission);
    let _rename_not_answered = scene.submit();
    // The move the rename's worker makes, its answer not in yet.
    std::fs::rename(&scene.old, &scene.new).unwrap();

    let closed = close(&mut scene);
    settle(&mut scene.app, closed);

    let now = said_for(&scene.lines, &scene.old, Journal::Admission)
        + said_for(&scene.lines, &scene.new, Journal::Admission);
    assert_eq!(now - said, 2);
}
