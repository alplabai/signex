//! #4383 - `set_board_string` from its operands: one board undo step per
//! face field, answered with the string's face, refused with the reason for
//! a field or value the string cannot take.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

const STRING: u128 = 7;

/// A board with one string, in a project that names it, open in its tab.
fn app_with_string(dir: &Path) -> (Signex, PathBuf) {
    app_with_board(dir, string_board())
}

fn app_with_board(dir: &Path, board: PcbBoard) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

fn string_board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "texts": [{
            "uuid": Uuid::from_u128(STRING),
            "text": "REV A",
            "position": { "x": 0.0, "y": 0.0 },
            "layer": "TopSilkscreen",
            "font_size": 1.0,
        }],
    }))
    .unwrap()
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

/// #4585 review: the answer carries the saved knockout box, `null` when
/// none is saved, so a script sees the box the string is drawn with.
#[test]
fn the_answer_carries_the_saved_box_of_a_string() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_string(dir.path());
    let none = answered(set(&mut app, &path, "inverted", "true"));
    assert!(none["face"]["inverted_box"].is_null(), "{none}");
    let mut board = string_board();
    let saved = signex_types::pcb_text_face::InvertedBox {
        width: 2.5,
        height: 1.25,
    };
    board.texts[0].face.inverted_box = Some(saved);
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path(), board);
    let boxed = answered(set(&mut app, &path, "inverted", "true"));
    assert_eq!(boxed["face"]["inverted_box"]["width"], 2.5, "{boxed}");
    assert_eq!(boxed["face"]["inverted_box"]["height"], 1.25);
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

/// Each field names its undo step as Properties names the field.
#[test]
fn the_undo_step_has_the_name_of_the_field() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_string(dir.path());
    for (steps, (field, value, label)) in [
        ("font", "Roboto", "Font"),
        ("bold", "true", "Bold"),
        ("italic", "true", "Italic"),
        ("inverted", "true", "Inverted"),
        ("inverted_margin", "0.25", "Margin"),
    ]
    .into_iter()
    .enumerate()
    {
        answered(set(&mut app, &path, field, value));
        let engine = app.document_state.board_engine(&path).expect("board");
        assert_eq!(engine.undo_len(), steps + 1, "{field}");
        assert_eq!(engine.undo_label(), Some(label), "{field}");
    }
}

/// #4503 review: a field typed with spaces round it names its step as the
/// trimmed field does.
#[test]
fn a_field_with_spaces_names_its_step_as_the_trimmed_field() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_string(dir.path());
    for (steps, (field, value, label)) in [
        (" mirrored ", "true", "Mirror"),
        (" inverted ", "true", "Inverted"),
    ]
    .into_iter()
    .enumerate()
    {
        answered(set(&mut app, &path, field, value));
        let engine = app.document_state.board_engine(&path).expect("board");
        assert_eq!(engine.undo_len(), steps + 1, "{field}");
        assert_eq!(engine.undo_label(), Some(label), "{field}");
    }
}

/// The refusals in the order they are found: a read-only board before the
/// operands, the operands before the string they name.
#[test]
fn each_refusal_says_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_string(dir.path());
    let document = format!("document={}", path.display());
    let string = format!("id={}", Uuid::from_u128(STRING));
    let absent = Uuid::from_u128(STRING + 1);
    let elsewhere = format!("id={absent}");
    let no_string = format!("no string {absent} on the board");
    let cases: [([&str; 3], &str); 6] = [
        (
            ["id=seven", "field=colour", "value=x"],
            "`id` is a string's uuid",
        ),
        (
            [&elsewhere, "field=colour", "value=x"],
            "`field` is one of font, bold, italic, inverted, inverted_margin, mirrored",
        ),
        (
            [&elsewhere, "field=mirrored", "value=maybe"],
            "`mirrored` takes `true`, `false` or `side`",
        ),
        (
            [&elsewhere, "field=bold", "value=maybe"],
            "`bold` takes `true` or `false`",
        ),
        (
            [&string, "field=inverted_margin", "value=wide"],
            "`inverted_margin` is a length in mm or `default`",
        ),
        ([&elsewhere, "field=bold", "value=true"], &no_string),
    ];
    for ([id, field, value], expected) in cases {
        let refused = refusal(&mut app, &[&document, id, field, value]);
        assert_eq!(refused, expected, "{id} {field} {value}");
    }

    let newer_path = dir.path().join("newer.snxpcb");
    let mut newer = app.document_state.pcb_board(&path).expect("board").clone();
    newer.unknown.newer_minor_source = Some("snxpcb/1.999".into());
    app.open_pcb_tab(newer_path.clone(), "newer".into(), newer);
    let document = format!("document={}", newer_path.display());
    let operands = [document.as_str(), "id=seven", "field=colour", "value=x"];
    assert_eq!(
        refusal(&mut app, &operands),
        "This board opened read-only (a newer format), so it cannot be edited."
    );
}

/// The en-US text `set_board_string` refuses `operands` with.
fn refusal(app: &mut Signex, operands: &[&str]) -> String {
    let command = AppCommandId::new("set_board_string").unwrap();
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    match app.run_headless_command_in_test(&command, args).0 {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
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

fn mirrored(app: &Signex, path: &Path) -> Option<bool> {
    app.document_state.pcb_board(path).expect("board").texts[0].mirrored
}

/// #4503: `mirrored` sets the string's own mirror either way and `side`
/// returns it to its layer's side; each is one undo step named as the
/// Properties row, the answer carries it, and undo gives back the one
/// before.
#[test]
fn an_agent_sets_a_strings_own_mirror_and_undoes_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_string(dir.path());
    let on = answered(set(&mut app, &path, "mirrored", "true"));
    assert_eq!(on["mirrored"], true, "{on}");
    assert_eq!(mirrored(&app, &path), Some(true));
    let off = answered(set(&mut app, &path, "mirrored", " off "));
    assert_eq!(off["mirrored"], false, "{off}");
    let side = answered(set(&mut app, &path, "mirrored", "side"));
    assert!(side["mirrored"].is_null(), "{side}");
    assert_eq!(mirrored(&app, &path), None);
    let engine = app.document_state.board_engine(&path).expect("board");
    assert_eq!(engine.undo_len(), 3);
    assert_eq!(engine.undo_label(), Some("Mirror"));
    let engine = app.document_state.board_engine_mut(&path).expect("board");
    assert!(engine.undo().expect("it undoes").is_some());
    assert_eq!(mirrored(&app, &path), Some(false), "back to Not mirrored");
    let engine = app.document_state.board_engine_mut(&path).expect("board");
    assert!(engine.undo().expect("it undoes").is_some());
    assert_eq!(mirrored(&app, &path), Some(true));
    let again = answered(set(&mut app, &path, "mirrored", "on"));
    assert_eq!(again["changed"], false, "already mirrored: no step");
}
