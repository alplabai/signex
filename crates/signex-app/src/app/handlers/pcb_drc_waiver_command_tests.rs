//! #2326: what `waive_drc_violation` and `unwaive_drc_violation` answer,
//! refuse and leave in the DRC panel, planned in the core.

use std::path::Path;

use serde_json::json;

use super::pcb_drc_results_tests::{
    answer, board, board_app, board_app_with, document, key_of, nudge_vcc, refusal, run, run_drc,
};
use crate::app::Signex;
use crate::app::command::CommandOutcome;
use crate::app::command::queries::check_drc_tests::drc_serial;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};

const WAIVE: &str = "waive_drc_violation";
const UNWAIVE: &str = "unwaive_drc_violation";

/// Run `command` on the board at `path`, naming the violation `key`.
fn run_on(
    app: &mut Signex,
    command: &str,
    path: &Path,
    key: &str,
    more: &[&str],
) -> CommandOutcome {
    let (document, id) = (document(path), format!("id={key}"));
    let mut operands = vec![document.as_str(), id.as_str()];
    operands.extend_from_slice(more);
    run(app, command, &operands)
}

/// The number of steps to undo and the name of the last one.
fn last_step(app: &Signex, path: &Path) -> (usize, Option<String>) {
    let engine = app.document_state.board_engine(path).expect("the board");
    (engine.undo_len(), engine.undo_label().map(str::to_owned))
}

/// Whether the DRC panel, as last built, calls the results stale.
fn panel_is_stale(app: &Signex) -> bool {
    let panel = app.document_view.panel_ctx.pcb_drc.as_ref();
    panel.expect("a board in view").stale
}

#[test]
fn each_is_one_named_step_answered_with_the_waiver_and_the_panel_stays_current() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    run_drc(&mut app);
    let key = key_of(&app, "builtin::short");
    let (steps, _) = last_step(&app, &path);
    let step = |count: usize, label: &str| (steps + count, Some(label.to_string()));

    let said = ["text= on purpose ", "author=C. Alp "];
    let waived = answer(run_on(&mut app, WAIVE, &path, &key, &said));
    assert_eq!(
        waived,
        json!({
            "board": path.display().to_string(),
            "id": key,
            "waived": true,
            "note": "on purpose",
            "author": "C. Alp",
        })
    );
    assert_eq!(last_step(&app, &path), step(1, "Waive DRC Violation"));
    assert!(!panel_is_stale(&app), "after the waive");

    let unwaived = answer(run_on(&mut app, UNWAIVE, &path, &key, &[]));
    assert_eq!(
        unwaived,
        json!({
            "board": path.display().to_string(),
            "id": key,
            "waived": false,
            "note": null,
            "author": null,
        })
    );
    assert_eq!(last_step(&app, &path), step(2, "Unwaive DRC Violation"));
    assert!(!panel_is_stale(&app), "after the unwaive");
}

/// A script that runs again waives what is waived already, and goes on to the
/// next finding of the same DRC run.
#[test]
fn the_same_waiver_again_keeps_the_results_current() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    run_drc(&mut app);
    let short = key_of(&app, "builtin::short");
    let clearance = key_of(&app, "builtin::clearance");
    let (steps, _) = last_step(&app, &path);

    for key in [&short, &short, &clearance] {
        let waived = answer(run_on(&mut app, WAIVE, &path, key, &["text=reviewed"]));
        assert_eq!(waived["waived"], true, "{waived}");
        assert!(!panel_is_stale(&app), "{key}");
    }
    assert_eq!(last_step(&app, &path).0, steps + 3);
}

#[test]
fn a_board_behind_another_tab_is_waived_and_its_results_stay_current() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    run_drc(&mut app);
    let key = key_of(&app, "builtin::short");
    let other = dir.path().join("other.snxpcb");
    app.open_pcb_tab(other.clone(), "other".into(), board());

    answer(run_on(&mut app, WAIVE, &path, &key, &[]));

    assert_eq!(app.active_tab_path(), Some(other), "the view stays");
    let docs = &app.document_state;
    let done = docs.pcb_drc.done_for(&path).expect("the run");
    assert_eq!(Some(&done.revision), docs.pcb_revisions.get(&path));
}

#[test]
fn each_refusal_says_its_reason_and_changes_nothing() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    let before = last_step(&app, &path);
    let refused =
        |app: &mut Signex, command: &str| refusal(&run_on(app, command, &path, "nope", &[]));

    let unknown = "the last DRC run of this board has no violation `nope`";
    let not_waived = "violation `nope` is not waived";
    assert_eq!(refused(&mut app, WAIVE), unknown, "before any run");
    assert_eq!(refused(&mut app, UNWAIVE), not_waived);
    run_drc(&mut app);
    assert_eq!(refused(&mut app, WAIVE), unknown);
    assert_eq!(last_step(&app, &path), before);

    // On stale results the results are named before the finding; an unwaive
    // does not ask for them.
    nudge_vcc(&mut app, &path);
    let stale = "the board changed since the last DRC run; run DRC again before waiving";
    assert_eq!(refused(&mut app, WAIVE), stale);
    assert_eq!(refused(&mut app, UNWAIVE), not_waived);
}

#[test]
fn a_waiver_is_taken_back_on_stale_results() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    run_drc(&mut app);
    let key = key_of(&app, "builtin::short");
    answer(run_on(&mut app, WAIVE, &path, &key, &[]));
    nudge_vcc(&mut app, &path);

    let unwaived = answer(run_on(&mut app, UNWAIVE, &path, &key, &[]));

    assert_eq!(unwaived["waived"], false, "{unwaived}");
    let board = app.document_state.pcb_board(&path).expect("the board");
    assert!(board.options.drc_waivers.is_empty());
    assert!(panel_is_stale(&app), "the nudge still counts");
}

#[test]
fn a_held_and_a_read_only_board_refuse_in_their_own_words() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = board_app(&dir);
    run_drc(&mut app);
    let key = key_of(&app, "builtin::short");
    let (host, book) = holder_host();
    app.install_extensions(host);
    hold(&book, &path);
    let held = run_on(&mut app, WAIVE, &path, &key, &[]);
    let expected = format!("Not changed: board.snxpcb cannot be edited now. {HELD_REASON}");
    assert_eq!(refusal(&held), expected);

    let mut newer = board();
    newer.unknown.newer_minor_source = Some("snxpcb/1.999".into());
    let (mut app, path) = board_app_with(&dir, newer);
    run_drc(&mut app);
    let key = key_of(&app, "builtin::short");
    let read_only = run_on(&mut app, WAIVE, &path, &key, &[]);
    let expected = format!(
        "{} opened read-only (newer format); it cannot be edited",
        path.display()
    );
    assert_eq!(refusal(&read_only), expected);
}

/// A pour far from the rest holding its source file's fill.
fn marked_pour() -> signex_types::pcb::Zone {
    use signex_types::pcb::Point;
    let square = |x0: f64, y0: f64, side: f64| {
        let (x1, y1) = (x0 + side, y0 + side);
        vec![
            Point::new(x0, y0),
            Point::new(x1, y0),
            Point::new(x1, y1),
            Point::new(x0, y1),
        ]
    };
    let mut zone: signex_types::pcb::Zone = serde_json::from_value(json!({
        "uuid": "00000000-0000-0000-0000-000000004575", "net": 0, "layer": "TopCopper",
        "fill_type": "pour", "clearance": 0.5,
        "outline": square(80.0, 80.0, 10.0),
    }))
    .expect("a pour");
    zone.source_fill = Some(vec![signex_types::zone_source_fill::SourceFillPiece {
        outline: square(81.0, 81.0, 4.0),
        holes: Vec::new(),
    }]);
    zone
}

/// #4575: a waiver is not read by the fill, so it keeps the stored fill of
/// a marked pour, and the results stay current.
#[test]
fn a_waiver_keeps_a_stored_fill_and_the_results_current() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let mut marked = board();
    marked.zones.push(marked_pour());
    let (mut app, path) = board_app_with(&dir, marked);
    run_drc(&mut app);
    let key = key_of(&app, "builtin::short");
    let (steps, _) = last_step(&app, &path);

    answer(run_on(&mut app, WAIVE, &path, &key, &["text=reviewed"]));

    let board = app.document_state.pcb_board(&path).expect("the board");
    let kept = (board.zones.iter()).filter(|z| z.source_fill.is_some());
    assert_eq!(kept.count(), 1, "the stored fill stays");
    assert!(!panel_is_stale(&app));
    assert_eq!(last_step(&app, &path).0, steps + 1, "one step");
}

/// #4575: a step that stores a waiver and also changes a pour changed
/// copper the check reads, so the results go stale, and so they do after
/// its undo.
#[test]
fn a_waiver_step_that_changes_a_pour_makes_the_results_stale() {
    use crate::app::{EditMsg, Message};
    use signex_engine::pcb::{BoardCommand, BoardItemId};
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let mut marked = board();
    let pour = marked_pour();
    let pour_id = BoardItemId::Zone(pour.uuid);
    marked.zones.push(pour);
    let (mut app, path) = board_app_with(&dir, marked);
    run_drc(&mut app);
    let mut options = app.document_state.pcb_board(&path).unwrap().options.clone();
    let waiver = signex_types::pcb_options::DrcWaiver {
        key: key_of(&app, "builtin::short"),
        rule: "builtin::short".into(),
        note: String::new(),
        fingerprint: String::new(),
        author: String::new(),
    };
    options.drc_waivers.push(waiver);
    let commands = vec![
        BoardCommand::SetBoardOptions {
            options: Box::new(options),
        },
        BoardCommand::DeleteItems {
            items: vec![pour_id],
        },
    ];

    let before = app.drc_waiver_step_start(&path);
    let patches = (app.execute_board_commands(&path, commands, None)).expect("applies");
    app.keep_drc_over_run(&path, before, &patches);
    assert!(app.pcb_drc_panel().unwrap().stale, "the step");

    run_drc(&mut app);
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert!(app.pcb_drc_panel().unwrap().stale, "its undo");
}
