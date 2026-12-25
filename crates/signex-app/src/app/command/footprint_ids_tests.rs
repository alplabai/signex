//! A board command's footprint `ids` list takes designators as well as
//! uuids, mixed: an unknown designator is refused with its name, a shared
//! one with the uuids of the footprints that carry it, and a uuid list
//! works as it did.

use std::path::{Path, PathBuf};

use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome, OperandError, OperandValue};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

const R1: Uuid = Uuid::from_u128(7);
const C3: Uuid = Uuid::from_u128(9);

/// R1 at (10, 10) and C3 at (10, 20), open in its tab; C3 is named `c3`.
fn app_with_board(dir: &Path, c3: &str) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    let part = |id: Uuid, name: &str, x: f64, y: f64| {
        serde_json::json!({
            "uuid": id, "reference": name, "position": {"x": x, "y": y},
            "layer": "TopCopper",
            "pads": [{
                "uuid": Uuid::from_u128(id.as_u128() * 16), "number": "1", "pad_type": "smd",
                "shape": "rect", "position": {"x": 1.0, "y": 0.0}, "size": {"x": 1.0, "y": 0.5},
                "drill": null, "layers": ["TopCopper"]
            }]
        })
    };
    let board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "footprints": [part(R1, "R1", 10.0, 10.0), part(C3, c3, 10.0, 20.0)]
    }))
    .unwrap();
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

fn parsed(id: &str, operands: &[&str]) -> Result<CommandArgs, OperandError> {
    CommandArgs::parse_operands(&AppCommandId::new(id).unwrap(), operands)
}

fn headless(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).unwrap();
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => {
            signex_i18n::RenderTranslatable::render_en_us(&reason)
        }
        other => panic!("not refused: {other:?}"),
    }
}

fn rotation(app: &Signex, path: &Path, id: Uuid) -> f64 {
    let board = app.document_state.pcb_board(path).expect("board");
    board
        .footprints
        .iter()
        .find(|f| f.uuid == id)
        .unwrap()
        .rotation
}

fn position(app: &Signex, path: &Path, id: Uuid) -> Point {
    let board = app.document_state.pcb_board(path).expect("board");
    board
        .footprints
        .iter()
        .find(|f| f.uuid == id)
        .unwrap()
        .position
}

#[test]
fn a_footprint_list_with_a_designator_is_text_and_a_uuid_list_stays_targets() {
    // Only the `ids` parse is under test; the board path is never read, but
    // `document` takes an absolute path on every platform.
    let doc = format!(
        "document={}",
        std::env::temp_dir().join("board.snxpcb").display()
    );
    let doc = doc.as_str();
    let ids = format!("ids={R1},C3");
    let args = parsed("set_footprint_side", &[doc, "side=top", &ids]).expect("parses");
    assert_eq!(
        args.operand("ids"),
        Some(&OperandValue::Text(format!("{R1},C3")))
    );
    let ids = format!("ids={R1},{C3},{R1}");
    let args = parsed("set_footprint_side", &[doc, "side=top", &ids]).expect("parses");
    assert_eq!(args.targets("ids"), Some(&[R1, C3][..]), "each uuid once");
    // An empty list is refused as before, and so is a designator in the
    // `ids` of a command whose list is not only footprints.
    let empty = parsed("set_footprint_side", &[doc, "side=top", "ids=,"]);
    assert!(
        matches!(&empty, Err(OperandError::Invalid { operand, .. }) if operand == "ids"),
        "{empty:?}"
    );
    let mixed = parsed("lock_board_items", &[doc, "ids=R1"]);
    assert!(
        matches!(&mixed, Err(OperandError::Invalid { operand, .. }) if operand == "ids"),
        "{mixed:?}"
    );
}

#[test]
fn a_list_of_designators_and_uuids_turns_each_footprint_once() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path(), "C3");
    let document = format!("document={}", path.display());
    let ids = format!("ids=R1,{C3},C3");
    let outcome = headless(
        &mut app,
        "set_footprint_rotation",
        &[&document, &ids, "degrees=90"],
    );
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("not answered: {outcome:?}");
    };
    assert_eq!(
        answer["footprints"].as_array().map(Vec::len),
        Some(2),
        "{answer}"
    );
    assert_eq!(rotation(&app, &path, R1), 90.0);
    assert_eq!(rotation(&app, &path, C3), 90.0);
}

#[test]
fn a_list_of_uuids_still_places_every_footprint() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path(), "C3");
    let origin = app.document_state.pcb_board(&path).unwrap().options.origin;
    let (a, b) = (
        origin.to_user(Point::new(12.0, 14.0)),
        origin.to_user(Point::new(16.0, 24.0)),
    );
    let document = format!("document={}", path.display());
    let ids = format!("ids={R1},{C3}");
    let points = format!("points={},{};{},{}", a.x, a.y, b.x, b.y);
    let outcome = headless(
        &mut app,
        "set_footprint_position",
        &[&document, &ids, &points],
    );
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(position(&app, &path, R1), Point::new(12.0, 14.0));
    assert_eq!(position(&app, &path, C3), Point::new(16.0, 24.0));
}

#[test]
fn an_unknown_designator_in_the_list_is_refused_with_its_name() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path(), "C3");
    let document = format!("document={}", path.display());
    let why = refusal(headless(
        &mut app,
        "set_footprint_rotation",
        &[&document, "ids=R1,J9", "degrees=90"],
    ));
    assert!(
        why.contains("no component on the board is named J9"),
        "{why}"
    );
    assert_eq!(rotation(&app, &path, R1), 0.0, "nothing turned");
}

#[test]
fn a_shared_designator_in_the_list_is_refused_naming_both_uuids() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path(), "R1");
    let document = format!("document={}", path.display());
    let why = refusal(headless(
        &mut app,
        "set_footprint_side",
        &[&document, "ids=R1", "side=bottom"],
    ));
    assert!(why.contains("several components"), "{why}");
    assert!(why.contains(&R1.to_string()), "{why}");
    assert!(why.contains(&C3.to_string()), "{why}");
}

#[test]
fn arrange_in_box_takes_designators_as_it_takes_uuids() {
    let dir = tempfile::tempdir().unwrap();
    let (mut by_name, path) = app_with_board(dir.path(), "C3");
    let document = format!("document={}", path.display());
    let corners = ["start=40,40", "end=60,60"];
    let named = headless(
        &mut by_name,
        "arrange_in_box",
        &[&document, "ids=R1,C3", corners[0], corners[1]],
    );
    assert!(matches!(named, CommandOutcome::Answered(_)), "{named:?}");
    let other = tempfile::tempdir().unwrap();
    let (mut by_id, id_path) = app_with_board(other.path(), "C3");
    let id_document = format!("document={}", id_path.display());
    let ids = format!("ids={R1},{C3}");
    let listed = headless(
        &mut by_id,
        "arrange_in_box",
        &[&id_document, &ids, corners[0], corners[1]],
    );
    assert!(matches!(listed, CommandOutcome::Answered(_)), "{listed:?}");
    for id in [R1, C3] {
        assert_eq!(
            position(&by_name, &path, id),
            position(&by_id, &id_path, id)
        );
    }
    assert_ne!(
        position(&by_name, &path, R1),
        Point::new(10.0, 10.0),
        "moved"
    );
}
