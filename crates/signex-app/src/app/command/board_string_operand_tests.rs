//! #4383 - `set_board_string` from its operands: one board undo step per
//! face field, answered with the string's face, refused with the reason for
//! a field or value the string cannot take.

use std::path::{Path, PathBuf};

use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

const STRING: u128 = 7;

/// A board with one string, in a project that names it, open in its tab.
fn app_with_string(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    let board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "texts": [{
            "uuid": Uuid::from_u128(STRING),
            "text": "REV A",
            "position": { "x": 0.0, "y": 0.0 },
            "layer": "TopSilkscreen",
            "font_size": 1.0,
        }],
    }))
    .unwrap();
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

fn set(app: &mut Signex, path: &Path, field: &str, value: &str) -> CommandOutcome {
    let command = AppCommandId::new("set_board_string").unwrap();
    let operands = [
        format!("document={}", path.display()),
        format!("id={}", Uuid::from_u128(STRING)),
        format!("field={field}"),
        format!("value={value}"),
    ];
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

/// The answer, once it matches the schema `describe` serves for it.
fn answered(outcome: CommandOutcome) -> serde_json::Value {
    let answer = match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    };
    let schema = signex_commands::reply::output_schema("set_board_string").expect("a reply type");
    if let Err(why) = super::queries::schema_check::matches(&schema, &answer) {
        panic!("the answer is off its schema: {why}\n{answer}");
    }
    answer
}

fn face(app: &Signex, path: &Path) -> signex_types::pcb_text_face::BoardTextFace {
    let board = app.document_state.pcb_board(path).expect("board");
    board.texts[0].face.clone()
}

#[test]
fn an_agent_sets_each_face_field_of_a_string() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_string(dir.path());
    let font = answered(set(&mut app, &path, "font", " Roboto "));
    assert_eq!(font["face"]["font"], "Roboto", "{font}");
    assert_eq!(font["changed"], true);
    answered(set(&mut app, &path, "bold", "true"));
    answered(set(&mut app, &path, "italic", "on"));
    answered(set(&mut app, &path, "inverted", "true"));
    let margin = answered(set(&mut app, &path, "inverted_margin", "0.25"));
    assert_eq!(margin["face"]["inverted_margin"], 0.25);
    let face = face(&app, &path);
    assert_eq!(face.family(), Some("Roboto"));
    assert!(face.bold && face.italic && face.inverted);
    // `stroke` is the stroke font again.
    answered(set(&mut app, &path, "font", "stroke"));
    assert_eq!(self::face(&app, &path).font, None);
}

#[test]
fn setting_a_field_to_what_it_reads_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_string(dir.path());
    let revision = |app: &Signex| app.document_state.board_engine(&path).unwrap().revision();
    let before = revision(&app);
    let same = answered(set(&mut app, &path, "bold", "false"));
    assert_eq!(same["changed"], false);
    assert_eq!(revision(&app), before, "no undo step for no change");
}

#[test]
fn a_field_or_value_the_string_cannot_take_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_string(dir.path());
    for (field, value) in [
        ("colour", "red"),
        ("bold", "maybe"),
        ("inverted_margin", "wide"),
        ("inverted_margin", "-1"),
    ] {
        let outcome = set(&mut app, &path, field, value);
        assert!(
            !matches!(outcome, CommandOutcome::Answered(_)),
            "{field}={value}: {outcome:?}"
        );
    }
    assert_eq!(face(&app, &path), Default::default(), "nothing changed");
}
