//! Replay runs a command by the same request path as the other ways in
//! (ADR-0008 D7): one decision per replayed row, the command on the undo
//! step, and a refused row that changes nothing and says why.

use std::path::{Path, PathBuf};

use signex_commands::admission::Membership;
use signex_engine::{StepOrigin, StepProvenance};

use super::board_replay::{FIRST, app_with_tracks, pad_shape_args, run_logged, widen};
use super::fixtures::*;
use crate::app::agent::journal::tests_support::{journals_on, sink_read};
use crate::app::agent::journal::{AdmissionEntry, Journal};
use crate::app::command::CommandArgs;
use crate::app::core::ports::admission::Admission;
use crate::app::path_ops::settle;
use crate::app::{Message, Signex};
use crate::dock::DockMessage;
use crate::panels::PanelMsg;
use crate::panels::command_log::CommandLogMsg;

/// One command for each kind of row Replay runs: a row's operands, a
/// recorded board edit, a recorded offset, a command on its recorded targets,
/// and Duplicate, which Replay finishes itself.
const KINDS: [&str; 5] = [
    "set_pad_shape",
    "edit_object_properties",
    "move_selection",
    "delete_selection",
    "duplicate",
];

/// An app with a row of `id` that Replay can run now: its document and its
/// number.
fn ready(id: &str, dir: &Path) -> (Signex, PathBuf, u64) {
    match id {
        "set_pad_shape" => {
            let (mut app, path) = app_with_tracks(dir);
            let seq = run_logged(&mut app, id, &pad_shape_args(&path, "circle"));
            assert!(app.step_board_history(&path, true));
            (app, path, seq)
        }
        "edit_object_properties" => {
            let (mut app, path) = app_with_tracks(dir);
            let seq = widen(&mut app, &path, &[FIRST]);
            assert!(app.step_board_history(&path, true));
            (app, path, seq)
        }
        "move_selection" => {
            let (mut app, path) = app_with_parts();
            select(&mut app, &[1]);
            move_part(&mut app, 1, 2.54, 5.08);
            let seq = newest(&app).seq;
            (app, path, seq)
        }
        _ => {
            let (mut app, path) = app_with_parts();
            // Keep reads no project numbers, so the copy lands within `run`.
            app.document_state.settings.paste_designators =
                crate::paste_prefs::PasteDesignators::Keep;
            select(&mut app, &[1]);
            run(&mut app, id);
            let seq = newest(&app).seq;
            undo(&mut app, &path);
            (app, path, seq)
        }
    }
}

fn revision(app: &Signex, path: &Path) -> u64 {
    let docs = &app.document_state;
    match docs.engines.get(path) {
        Some(sheet) => sheet.revision(),
        None => docs.board_engine(path).expect("the board").revision(),
    }
}

/// The request the newest undo step of the document names.
fn newest_step(app: &Signex, path: &Path) -> Option<StepProvenance> {
    let docs = &app.document_state;
    let steps = match docs.engines.get(path) {
        Some(sheet) => sheet.applied_steps_since(0),
        None => (docs.board_engine(path).expect("the board")).applied_steps_since(0),
    };
    let newest = steps.last().expect("an undo step");
    newest.provenance.as_deref().cloned()
}

fn row_count(app: &Signex) -> usize {
    app.ui_state.command_log.log.rows().len()
}

#[test]
fn a_replayed_row_is_one_request_whose_undo_step_names_its_command() {
    for id in KINDS {
        let dir = tempfile::tempdir().expect("a folder");
        let (mut app, path, seq) = ready(id, dir.path());
        let rows = row_count(&app);

        replay(&mut app, seq);

        assert_eq!(row_count(&app), rows + 1, "{id}: one new row");
        assert!(
            !newest(&app).outcome.is_failed(),
            "{id}: {:?}",
            newest(&app)
        );
        let step = newest_step(&app, &path).unwrap_or_else(|| panic!("{id}: no command"));
        assert_eq!(step.command, id);
        assert_eq!(step.origin, StepOrigin::Window, "{id}");
        assert_eq!(step.rule, "ceiling-holds", "{id}");
    }
}

/// The step keeps the operands the row was replayed with.
#[test]
fn a_replayed_operand_row_keeps_its_operands_on_the_undo_step() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, path, seq) = ready("set_pad_shape", dir.path());

    replay(&mut app, seq);

    let step = newest_step(&app, &path).expect("a command");
    let shape = ("shape".to_string(), "circle".to_string());
    assert!(step.operands.contains(&shape), "{:?}", step.operands);
}

#[test]
fn a_refused_replay_changes_nothing_and_its_new_row_says_why() {
    let _ = crate::diagnostics::init_logging();
    for id in KINDS {
        let dir = tempfile::tempdir().expect("a folder");
        let (mut app, path, seq) = ready(id, dir.path());
        app.document_state.admission.forget_membership();
        let before = (revision(&app, &path), row_count(&app), selected(&app));
        let caught = crate::test_scope::OwnLines::begin();

        replay(&mut app, seq);

        let after = (revision(&app, &path), row_count(&app) - 1, selected(&app));
        assert_eq!(after, before, "{id}: one failed row, and nothing else");
        let row = newest(&app);
        assert_eq!(row.command, id);
        assert!(failure(&row).contains("no-ceiling"), "{id}: {row:?}");
        assert_eq!(caught.count("no-ceiling"), 1, "{id}: said once");
    }
}

/// The new row of a refused replay keeps what it acted on, so it runs once
/// the command is allowed.
#[test]
fn a_refused_replay_can_be_replayed_once_it_is_allowed() {
    for id in KINDS {
        let dir = tempfile::tempdir().expect("a folder");
        let (mut app, path, seq) = ready(id, dir.path());
        let nobody = Membership::new([]).expect("an empty membership");
        let (nobody, _reader) = Admission::desktop(nobody);
        let allowing = std::mem::replace(&mut app.document_state.admission, nobody);
        replay(&mut app, seq);
        let refused = newest(&app);
        assert!(refused.outcome.is_failed(), "{id}: {refused:?}");
        let before = revision(&app, &path);
        app.document_state.admission = allowing;

        replay(&mut app, refused.seq);

        let row = newest(&app);
        assert!(!row.outcome.is_failed(), "{id}: {row:?}");
        assert_ne!(revision(&app, &path), before, "{id}");
    }
}

/// The person's Allow is no line of the admission journal; a refusal is one.
#[test]
fn a_refused_replay_is_one_line_of_the_admission_journal() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, _path, seq) = ready("set_pad_shape", dir.path());
    journals_on(&mut app);
    let journal = (dir.path().join(".signex")).join(Journal::Admission.file_name());
    let request = || {
        let replay = CommandLogMsg::ReplayRequested(seq);
        Message::Dock(DockMessage::Panel(PanelMsg::CommandLog(replay)))
    };

    settle(&mut app, request());
    assert!(!newest(&app).outcome.is_failed(), "{:?}", newest(&app));
    assert!(!journal.exists(), "the person's Allow wrote a line");
    app.document_state.admission.forget_membership();
    settle(&mut app, request());

    let lines = sink_read::<AdmissionEntry>(&journal).expect("a journal");
    let lines: Vec<_> = (lines.entries.iter())
        .map(|line| (&*line.subject, &*line.command, &*line.verdict, &*line.rule))
        .collect();
    assert_eq!(lines, [("person", "set_pad_shape", "deny", "no-ceiling")]);
}

/// Replay's own refusals come first and ask for no command: a row off the
/// safe list, and one whose target changed, read as before.
#[test]
fn a_row_replay_itself_refuses_keeps_its_reason() {
    let dir = tempfile::tempdir().expect("a folder");
    let (mut app, path) = app_with_tracks(dir.path());
    let circle = pad_shape_args(&path, "circle");
    let seq = run_logged(&mut app, "set_pad_shape", &circle);
    let oval: CommandArgs = pad_shape_args(&path, "oval");
    run_logged(&mut app, "set_pad_shape", &oval);
    app.document_state.admission.forget_membership();

    replay(&mut app, seq);

    let row = newest(&app);
    assert!(failure(&row).contains("changed after"), "{row:?}");
}
