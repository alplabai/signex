//! Repair Pin Junctions, Reset board origin and Reset All Layer Colours from
//! operands: a CLI run or an agent does what the menu row does, on the
//! document it names, as one undo step.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::project::SetupProfile;

use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::pin_junction_repair::tests::sheet_with_bare_tap;
use crate::diagnostics::{entries_since, logged_count, newest_entry_id};
use crate::keymap::AppCommandId;

fn run(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands");
    app.run_operands_settled(&command, &args).0
}

fn answered(outcome: CommandOutcome) -> serde_json::Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

/// The dots go on the sheet `document` names, not the one in view, in one
/// undo step; a second run finds nothing to add.
#[test]
fn repair_adds_the_dots_on_the_named_sheet() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _task) = Signex::new();
    let bare = dir.path().join("bare.snxsch");
    add_sheet_with(&mut app, &bare, sheet_with_bare_tap());
    add_sheet_with(
        &mut app,
        &dir.path().join("other.snxsch"),
        Default::default(),
    );
    let junctions = |app: &Signex| {
        let engine = app.document_state.engines.get(&bare).expect("open");
        engine.document().junctions.len()
    };
    assert_eq!(junctions(&app), 0);
    let document = format!("document={}", bare.display());
    let (added, none) = (
        "Added 1 pin junction(s)",
        "No pin touches a wire without a junction",
    );
    let (added_before, none_before) = (logged_count(added), logged_count(none));
    let answer = answered(run(&mut app, "repair_pin_junctions", &[&document]));
    assert_eq!(answer["added"], 1);
    assert_eq!(junctions(&app), 1);
    assert_eq!(logged_count(added), added_before + 1);
    let again = answered(run(&mut app, "repair_pin_junctions", &[&document]));
    assert_eq!(again["added"], 0);
    assert_eq!(logged_count(none), none_before + 1);
    let engine = app.document_state.engines.get_mut(&bare).expect("open");
    engine.undo().expect("undo");
    assert_eq!(junctions(&app), 0, "one undo step");
}

/// A request that is an undo step of its own: what it did is in Messages
/// before the step's line.
#[test]
fn a_requests_result_is_said_before_its_undo_group() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &["bare.snxsch"]);
    let bare = dir.path().join("bare.snxsch");
    add_sheet_with(&mut app, &bare, sheet_with_bare_tap());
    app.document_state.mark_document_clean(&bare);
    app.agent.serving = true;
    let mark = newest_entry_id();
    let document = format!("document={}", bare.display());

    let answer = answered(run(&mut app, "repair_pin_junctions", &[&document]));

    assert_eq!(answer["added"], 1);
    let lines: Vec<String> = (entries_since(mark).entries.into_iter())
        .map(|entry| entry.message)
        .collect();
    let place = |part: &str| lines.iter().position(|line| line.contains(part));
    let (said, step) = (
        place("Added 1 pin junction(s)"),
        place("Command client: repair_pin_junctions on bare.snxsch"),
    );
    assert!(said.is_some() && said < step, "{lines:?}");
}

/// An outline from (10, 20) to (60, 50), origin at the model's zero.
fn board() -> PcbBoard {
    let mut board = SetupProfile::Standard.pcb(2).new_board();
    board.options.origin = Default::default();
    board.outline = vec![
        Point::new(10.0, 20.0),
        Point::new(60.0, 20.0),
        Point::new(60.0, 50.0),
        Point::new(10.0, 50.0),
    ];
    board
}

fn open(dir: &Path, board: PcbBoard) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

#[test]
fn the_board_resets_run_on_the_named_board() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut coloured = board();
    let top = signex_types::pcb_layer::PcbLayer::Copper(signex_types::pcb_layer::CopperLayer::Top);
    coloured
        .options
        .set_layer_color(top, Some(signex_types::theme::Color::new(255, 0, 255, 255)));
    let (mut app, path) = open(dir.path(), coloured);
    let document = format!("document={}", path.display());

    let answer = answered(run(&mut app, "reset_board_origin", &[&document]));
    let origin = app
        .document_state
        .pcb_board(&path)
        .expect("board")
        .options
        .origin
        .at;
    assert!(origin != Point::ZERO, "the origin moved to the outline");
    assert_eq!(answer["origin"], serde_json::json!([origin.x, origin.y]));

    assert_eq!(
        run(&mut app, "reset_layer_colors", &[&document]),
        CommandOutcome::Ran
    );
    let board = app.document_state.pcb_board(&path).expect("board");
    assert!(board.options.layer_colors.is_empty(), "every colour reset");
}

/// A board another program holds keeps its origin, and the command says why
/// instead of answering that it ran.
#[test]
fn a_refused_origin_reset_answers_a_refusal() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, book) = holder_host();
    let (app, path) = open(dir.path(), board());
    let mut app = app.with_extensions(host);
    hold(&book, &path);
    let document = format!("document={}", path.display());

    let mark = newest_entry_id();

    let outcome = run(&mut app, "reset_board_origin", &[&document]);

    let said = entries_since(mark).entries;
    assert!(
        (said.iter()).any(|line| line.message.starts_with("Board option not changed:")),
        "{said:?}"
    );
    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("not refused: {outcome:?}");
    };
    let reason = reason.render_en_us();
    assert!(reason.starts_with("Board option not changed:"), "{reason}");
    assert!(reason.contains(HELD_REASON), "{reason}");
    let board = app.document_state.pcb_board(&path).expect("board");
    assert_eq!(board.options.origin.at, Point::ZERO);
}

#[test]
fn the_board_resets_need_their_board() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = open(dir.path(), board());
    for id in ["reset_board_origin", "reset_layer_colors"] {
        let command = AppCommandId::new(id).expect("id");
        let missing =
            crate::app::command::missing_headless_operand(app.commands.catalog(), &command);
        assert!(missing.is_some(), "{id} names its board headless");
    }
    let nope = format!("document={}", dir.path().join("nope.snxpcb").display());
    let outcome = run(&mut app, "reset_board_origin", &[&nope]);
    assert!(
        matches!(outcome, CommandOutcome::Disabled { .. }),
        "{outcome:?}"
    );
}
