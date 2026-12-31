//! #4227 through the app: a board opened with an item past its project's
//! board coordinate limit opens and Messages names the item; an edit that
//! leaves an item past the limit is refused with nothing changed;
//! `project_set_board_coordinate_limit` sets, lowers and clears the limit as one
//! General step each, and a lower limit names what lies past it.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_engine::pcb::coordinate_limit::{LimitedPart, PartLabel, PartNoun};
use signex_engine::pcb::{BoardCommand, BoardCommandError, BoardItemId};
use signex_i18n::RenderTranslatable;
use signex_types::pcb::{PcbBoard, Point};
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::pcb_edit::BoardEditError;
use crate::keymap::AppCommandId;

const PART: u128 = 50;
const TRACK: u128 = 11;

/// A part at the zero point and a track out to x = 1200 mm, past the
/// default limit of 1000 mm.
fn board() -> PcbBoard {
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1000),
        "nets": [{"number": 1, "name": "SIG"}],
        "segments": [{"uuid": Uuid::from_u128(TRACK), "start": {"x": 0.0, "y": 0.0},
                      "end": {"x": 1200.0, "y": 0.0}, "width": 0.25,
                      "layer": "TopCopper", "net": 1}],
        "footprints": [{"uuid": Uuid::from_u128(PART), "reference": "U1",
                        "position": {"x": 0.0, "y": 0.0}, "layer": "TopCopper", "pads": []}]
    }))
    .expect("a board")
}

/// An app whose project lists the board `file`, open in a tab.
fn app_with_board(dir: &Path, file: &str) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.document_state.projects[0].data.pcb_file = Some(file.to_string());
    let path = dir.join(file);
    app.open_pcb_tab(path.clone(), "limit".into(), board());
    (app, path)
}

fn move_part(x: f64) -> Vec<BoardCommand> {
    vec![BoardCommand::MoveFootprint {
        footprint: Uuid::from_u128(PART),
        to: Point { x, y: 0.0 },
    }]
}

fn live(app: &Signex, path: &Path) -> String {
    serde_json::to_string(app.document_state.pcb_board(path).expect("board")).unwrap()
}

fn set_limit(app: &mut Signex, operands: &[&str]) -> CommandOutcome {
    let document = format!("document={}", app.document_state.projects[0].path.display());
    let mut all = vec![document.as_str()];
    all.extend_from_slice(operands);
    let command = AppCommandId::new("project_set_board_coordinate_limit").expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    app.run_operands(&command, &args).0
}

fn answer(app: &mut Signex, operands: &[&str]) -> Value {
    match set_limit(app, operands) {
        CommandOutcome::Answered(value) => value,
        other => panic!("{operands:?} did not answer: {other:?}"),
    }
}

/// The items an answer lists past the limit, by label.
fn outside_items(answer: &Value) -> Vec<Value> {
    let boards = answer["outside"].as_array().expect("outside");
    let mut items: Vec<Value> = (boards.iter())
        .flat_map(|board| board["items"].as_array().expect("items").clone())
        .collect();
    items.sort_by_key(|item| item["label"].as_str().expect("a label").to_string());
    items
}

#[test]
fn a_board_opened_past_the_limit_names_the_item_and_refuses_an_edit_left_past_it() {
    let dir = tempfile::tempdir().unwrap();
    let report = "limit4227a.snxpcb: 1 item lies outside the board coordinate limit of \
                  1000 mm from the board file's zero point: track 00000000. The board opens as it is";
    let before = crate::diagnostics::logged_count(report);
    let (mut app, path) = app_with_board(dir.path(), "limit4227a.snxpcb");
    assert_eq!(crate::diagnostics::logged_count(report), before + 1);
    let kept = live(&app, &path);
    assert!(!app.document_state.is_document_dirty(&path), "control");
    let board = app.document_state.pcb_board(&path).expect("board");
    assert_eq!(
        board.segments[0].end.x, 1200.0,
        "opened as the file holds it"
    );

    let refused = app
        .document_state
        .execute_board(&path, move_part(1000.5), None);
    let Err(BoardEditError::Refused(why)) = refused else {
        panic!("{refused:?}");
    };
    assert_eq!(
        why,
        BoardCommandError::OutsideCoordinateLimit {
            part: LimitedPart::Item(BoardItemId::Footprint(Uuid::from_u128(PART))),
            label: PartLabel {
                noun: PartNoun::Footprint,
                name: Some("U1".into()),
            },
            limit_mm: 1000.0,
        }
    );
    assert!(
        why.to_string()
            .starts_with("footprint U1 would end outside")
    );
    assert_eq!(live(&app, &path), kept, "nothing changed");
    assert!(
        !app.document_state.is_document_dirty(&path),
        "a refused edit leaves the tab clean"
    );

    let moved = app
        .document_state
        .execute_board(&path, move_part(999.0), None);
    assert!(moved.is_ok(), "{moved:?}");
    assert!(
        app.document_state.is_document_dirty(&path),
        "an edit inside marks it"
    );
}

#[test]
fn the_project_limit_holds_its_boards_and_a_lower_limit_names_what_lies_past_it() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path(), "limit4227b.snxpcb");
    let project = app.document_state.projects[0].id;

    let raised = answer(&mut app, &["coordinate_limit=2000"]);
    assert_eq!(raised["limit_mm"], 2000.0);
    assert_eq!(raised["set"], true);
    assert_eq!(raised["changed"], true);
    assert_eq!(outside_items(&raised), Vec::<Value>::new());
    let moved = app
        .document_state
        .execute_board(&path, move_part(1500.0), None);
    assert!(moved.is_ok(), "the raised limit holds the board: {moved:?}");

    let report = "limit4227b.snxpcb: 2 items lie outside the board coordinate limit of 1100 mm";
    let before = crate::diagnostics::logged_count(report);
    let lowered = answer(&mut app, &["coordinate_limit=1100"]);
    assert_eq!(lowered["limit_mm"], 1100.0);
    let expected = vec![
        json!({"id": Uuid::from_u128(PART).to_string(), "label": "footprint U1"}),
        json!({"id": Uuid::from_u128(TRACK).to_string(), "label": "track 00000000"}),
    ];
    assert_eq!(
        outside_items(&lowered),
        expected,
        "not refused, listed by full id and label"
    );
    assert_eq!(crate::diagnostics::logged_count(report), before + 1);

    let CommandOutcome::Disabled { reason } = set_limit(&mut app, &["coordinate_limit=6000"])
    else {
        panic!("a limit past 5000 mm is refused");
    };
    let reason = reason.render_en_us();
    assert!(
        reason.contains("past the largest board coordinate limit, 5000 mm"),
        "{reason}"
    );

    let cleared = answer(&mut app, &[]);
    assert_eq!(cleared["limit_mm"], 1000.0);
    assert_eq!(cleared["set"], false);

    let setting = |app: &Signex| {
        app.document_state.projects[0]
            .data
            .board_coordinate_limit_setting()
    };
    assert!(app.step_project_tab_history(project, true));
    assert_eq!(setting(&app), Some(1100.0), "the clear undone");
    assert!(app.step_project_tab_history(project, true));
    assert!(app.step_project_tab_history(project, true));
    assert_eq!(
        setting(&app),
        None,
        "three steps: the refused limit added none"
    );
    assert!(!app.step_project_tab_history(project, true));
}
