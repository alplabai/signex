//! #2457, #2941, #2935 — the rooms commands from their operands, as the CLI
//! runs them headless, and from the GUI, which runs the same handlers
//! (`translator::ran`). Each edit is one undo step and answers as
//! `docs/CLI.md`, "Rooms and placement", says.

use std::path::{Path, PathBuf};

use pcb_geom::ItemRef;
use serde_json::{Value, json};
use signex_types::pcb::{PcbBoard, Point};
use signex_types::schematic::{ChildSheet, SchematicSheet};
use uuid::Uuid;

use super::{CreateRoomsDialog, CreateRoomsMsg};
use crate::app::command::{CommandArgs, CommandOutcome, translator};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;

const SHEET_A: u128 = 0xA;
const SHEET_B: u128 = 0xB;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// A part with one 2 x 2 mm pad on `net`, on the sheet placed as `sheet`.
fn part(n: u128, x: f64, y: f64, sheet: u128, net: u32) -> Value {
    json!({
        "uuid": id(n), "reference": format!("R{n}"),
        "position": {"x": x, "y": y}, "layer": "TopCopper",
        "pads": [{"uuid": id(n + 500), "number": "1", "pad_type": "smd", "shape": "circle",
                  "position": {"x": 0.0, "y": 0.0}, "size": {"x": 2.0, "y": 2.0},
                  "drill": null, "layers": ["TopCopper"],
                  "net": {"number": net, "name": format!("N{net}")}}],
        "schematic_link": {"sheet": [id(sheet)], "units": [id(100 + n)]}
    })
}

/// A 60 x 40 mm board: R1 and R2 on sheet A, R3 on sheet B below the board
/// where Update PCB stages new parts. R1 and R3 share a net.
fn board() -> PcbBoard {
    serde_json::from_value(json!({
        "uuid": id(1),
        "setup": {"grid_size": 0.5},
        "outline": [
            {"x": 0.0, "y": 0.0}, {"x": 60.0, "y": 0.0},
            {"x": 60.0, "y": 40.0}, {"x": 0.0, "y": 40.0}
        ],
        "layers": [{"id": 0, "name": "TopCopper", "layer_type": "signal"}],
        "footprints": [
            part(1, 10.0, 10.0, SHEET_A, 1),
            part(2, 14.0, 12.0, SHEET_A, 2),
            part(3, 5.0, 55.0, SHEET_B, 1),
        ]
    }))
    .expect("the fixture board")
}

fn save(path: PathBuf, sheet: SchematicSheet) {
    signex_engine::Engine::new_with_path(sheet, Some(path))
        .expect("engine")
        .save()
        .expect("sheet saved");
}

/// `main.snxsch` placing `dcdc.snxsch` as sheet A and `mcu.snxsch` as
/// sheet B, written to `dir`.
fn write_hierarchy(dir: &Path) {
    let child = |n: u128, file: &str| -> ChildSheet {
        serde_json::from_value(json!({
            "uuid": id(n), "name": file.trim_end_matches(".snxsch"), "filename": file,
            "position": {"x": 0.0, "y": 0.0}, "size": [20.0, 10.0]
        }))
        .expect("a child sheet")
    };
    save(
        dir.join("main.snxsch"),
        SchematicSheet {
            uuid: id(0x100),
            child_sheets: vec![child(SHEET_A, "dcdc.snxsch"), child(SHEET_B, "mcu.snxsch")],
            ..Default::default()
        },
    );
    for (n, file) in [(0x101, "dcdc.snxsch"), (0x102, "mcu.snxsch")] {
        let sheet = SchematicSheet {
            uuid: id(n),
            ..Default::default()
        };
        save(dir.join(file), sheet);
    }
}

fn app_with(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &["main.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    (app, path)
}

/// The command from `operands`, with `document` naming the board, as a
/// headless run of `signex-cli` runs it: its reads driven to the end.
fn headless(app: &mut Signex, path: &Path, command: &str, operands: &[&str]) -> CommandOutcome {
    let id = AppCommandId::new(command).expect("a catalog id");
    let document = format!("document={}", path.display());
    let mut texts = vec![document.as_str()];
    texts.extend_from_slice(operands);
    let args = CommandArgs::parse_operands(&id, &texts).expect("operands parse");
    app.run_headless_command_in_test(&id, args).0
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

fn run_menu(app: &mut Signex, command: &str) {
    let task = app.update(Message::Menu(MenuMessage::command(command)));
    settle(app, task);
}

fn live(app: &Signex, path: &Path) -> PcbBoard {
    app.document_state.pcb_board(path).expect("board").clone()
}

fn undo_len(app: &Signex, path: &Path) -> usize {
    app.document_state
        .board_engine(path)
        .expect("engine")
        .undo_len()
}

fn names(list: &Value) -> Vec<String> {
    list.as_array()
        .expect("a list")
        .iter()
        .map(|v| v["name"].as_str().unwrap_or_default().to_string())
        .collect()
}

#[test]
fn place_board_room_from_operands_places_the_room_described_as_one_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    let steps = undo_len(&app, &path);
    let sheet = format!("sheet=/{}", id(SHEET_A));
    let answer = answered(headless(
        &mut app,
        &path,
        "place_board_room",
        &["start=5,-5", "end=25,-20", "name=dcdc", &sheet, "side=both"],
    ));
    let room = &answer["room"];
    assert_eq!(room["name"], "dcdc");
    assert_eq!(room["side"], "both");
    assert_eq!(room["sheet"], format!("/{}", id(SHEET_A)));
    assert_eq!(room["outline"]["shape"], "rectangle");
    assert_eq!(room["area_mm2"], 300.0);
    let parts: Vec<&str> = room["parts"]
        .as_array()
        .expect("parts")
        .iter()
        .map(|p| p["designator"].as_str().unwrap_or_default())
        .collect();
    assert_eq!(parts, ["R1", "R2"]);
    assert_eq!(undo_len(&app, &path), steps + 1, "one undo step");
    assert_eq!(live(&app, &path).rooms.len(), 1);

    let polygon = answered(headless(
        &mut app,
        &path,
        "place_board_room",
        &["corners=30,0;40,0;35,-10"],
    ));
    assert_eq!(polygon["room"]["name"], "Room 1");
    assert_eq!(polygon["room"]["outline"]["shape"], "polygon");
    assert_eq!(polygon["room"]["area_mm2"], 50.0);
}

#[test]
fn place_board_room_refuses_an_outline_side_sheet_or_name_it_cannot_take() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    for operands in [
        vec!["start=5,5"],
        vec!["start=5,5", "end=5,9"],
        vec!["corners=0,0;1,1"],
        vec!["start=5,5", "end=9,9", "side=left"],
        vec!["start=5,5", "end=9,9", "sheet=dcdc"],
    ] {
        let outcome = headless(&mut app, &path, "place_board_room", &operands);
        assert!(
            matches!(outcome, CommandOutcome::Disabled { .. }),
            "{operands:?}: {outcome:?}"
        );
    }
    let named = ["start=0,0", "end=9,9", "name=a"];
    headless(&mut app, &path, "place_board_room", &named);
    let twice = headless(&mut app, &path, "place_board_room", &named);
    assert!(
        matches!(twice, CommandOutcome::Disabled { .. }),
        "{twice:?}"
    );
    let rooms = live(&app, &path).rooms.len();
    assert_eq!(rooms, 1, "nothing refused was placed");
}

/// #3044: a rectangle whose corners the file can store but whose width it
/// cannot is refused for its range, and nothing lands as an undo step that
/// every later Save would fail on.
#[test]
fn place_board_room_refuses_a_rectangle_wider_than_the_file_can_store() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    let steps = undo_len(&app, &path);
    let outcome = headless(
        &mut app,
        &path,
        "place_board_room",
        &["start=-5e12,0", "end=5e12,10"],
    );
    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("not refused: {outcome:?}");
    };
    assert_eq!(
        reason.id(),
        Some(signex_i18n::ids::ROOMS_OUT_OF_RANGE),
        "refused for its range, not its area"
    );
    assert!(live(&app, &path).rooms.is_empty(), "nothing was placed");
    assert_eq!(undo_len(&app, &path), steps, "no undo step");
}

/// Place ▸ Room's second click runs the operand handler.
#[test]
fn the_place_room_tool_runs_the_operand_handler() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    run_menu(&mut app, "place_board_room");
    assert!(app.board_tool_clicked(Point::new(5.0, 5.0)));
    assert!(app.board_tool_clicked(Point::new(25.0, 20.0)));
    assert!(translator::ran("place_board_room"));
    assert_eq!(live(&app, &path).rooms[0].name, "Room 1");
}

#[test]
fn create_rooms_from_sheets_runs_headless_on_the_sheets_it_reads() {
    let dir = tempfile::tempdir().expect("tempdir");
    write_hierarchy(dir.path());
    let (mut app, path) = app_with(dir.path());
    let steps = undo_len(&app, &path);
    let answer = answered(headless(
        &mut app,
        &path,
        "create_rooms_from_sheets",
        &["margin=1", "side=top"],
    ));
    assert_eq!(names(&answer["rooms"]), ["dcdc", "mcu"]);
    assert_eq!(answer["rooms"][0]["margin_mm"], 1.0);
    assert_eq!(answer["rooms"][0]["keep_parts_inside"], true);
    let moved: Vec<&str> = answer["moved"]
        .as_array()
        .expect("moved")
        .iter()
        .map(|m| m["designator"].as_str().unwrap_or_default())
        .collect();
    assert!(moved.contains(&"R3"), "the staged part moves: {moved:?}");
    assert_eq!(undo_len(&app, &path), steps + 1, "one undo step");
    run_menu(&mut app, "undo");
    assert!(live(&app, &path).rooms.is_empty());

    let only = answered(headless(
        &mut app,
        &path,
        "create_rooms_from_sheets",
        &["rooms=mcu"],
    ));
    assert_eq!(names(&only["rooms"]), ["mcu"]);
}

/// In a headless run a project with a sheet outside the run's folders is
/// refused whole: no room is made, the refusal names none of the project's
/// parts or sheets but the outside one, and no document changes. With
/// nothing outside the rooms are made as before.
#[test]
fn create_rooms_from_sheets_refuses_a_project_with_a_sheet_outside_the_run() {
    use signex_i18n::RenderTranslatable;
    let dir = tempfile::tempdir().expect("tempdir");
    write_hierarchy(dir.path());
    let (mut app, path) = app_with(dir.path());
    app.limit_reads_to_run_folders(|path| !path.ends_with("mcu.snxsch"));
    let before = app.document_state.open_documents_snapshot();
    let steps = undo_len(&app, &path);

    let outcome = headless(&mut app, &path, "create_rooms_from_sheets", &[]);

    let CommandOutcome::Disabled { reason } = outcome else {
        panic!("not refused: {outcome:?}");
    };
    let why = reason.render_en_us();
    let outside = "mcu.snxsch is outside the folders this run was given";
    assert!(why.contains(outside), "{why}");
    let told = why.replace(&dir.path().display().to_string(), "");
    for named in ["R1", "R2", "R3", "dcdc"] {
        assert!(!told.contains(named), "{why}");
    }
    assert!(!why.contains(&id(SHEET_B).to_string()), "{why}");
    assert!(live(&app, &path).rooms.is_empty(), "no room");
    assert_eq!(undo_len(&app, &path), steps, "no undo step");
    assert_eq!(app.document_state.open_documents_snapshot(), before);

    app.limit_reads_to_run_folders(|_| true);
    let answer = answered(headless(&mut app, &path, "create_rooms_from_sheets", &[]));
    assert_eq!(names(&answer["rooms"]), ["dcdc", "mcu"]);
}

/// The dialog's Create runs the operand handler on the sheets it read.
#[test]
fn the_dialogs_create_runs_the_operand_handler() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    let at = |n: u128| signex_types::schematic::InstancePath::from_chain(vec![id(n)]);
    let sheets = vec![signex_engine::pcb::rooms::SheetMembers {
        name: "dcdc".into(),
        file: "dcdc.snxsch".into(),
        placements: vec![at(SHEET_A)],
    }];
    let dialog = CreateRoomsDialog::new(path.clone(), "ProjectA.snxprj".into(), sheets);
    app.ui_state.rooms.create = Some(Box::new(dialog));
    let task = app.update(Message::from(CreateRoomsMsg::Confirmed));
    settle(&mut app, task);
    assert!(translator::ran("create_rooms_from_sheets"));
    assert_eq!(live(&app, &path).rooms[0].name, "dcdc");
    assert!(app.ui_state.rooms.create.is_none());
}

#[test]
fn arrange_in_room_packs_the_rooms_parts_and_answers_each_move() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    let sheet = format!("sheet=/{}", id(SHEET_A));
    headless(
        &mut app,
        &path,
        "place_board_room",
        &["start=30,-5", "end=55,-30", "name=dcdc", &sheet],
    );
    let steps = undo_len(&app, &path);
    let answer = answered(headless(&mut app, &path, "arrange_in_room", &["room=dcdc"]));
    assert_eq!(answer["room"], "dcdc");
    let moved = answer["moved"].as_array().expect("moved");
    assert_eq!(moved.len(), 2, "{answer}");
    let inside = |m: &Value| m["to"][0].as_f64().unwrap_or(0.0) > 30.0;
    assert!(moved.iter().all(inside));
    assert_eq!(answer["outside"], json!([]));
    assert_eq!(undo_len(&app, &path), steps + 1, "one undo step");
    let unknown = headless(&mut app, &path, "arrange_in_room", &["room=nowhere"]);
    assert!(matches!(unknown, CommandOutcome::Disabled { .. }));
}

/// Arrange in Room from the palette acts on the room Properties shows,
/// through the operand handler.
#[test]
fn arrange_in_room_from_the_gui_acts_on_the_selected_room() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    let sheet = format!("sheet=/{}", id(SHEET_A));
    let placed = answered(headless(
        &mut app,
        &path,
        "place_board_room",
        &["start=30,-5", "end=55,-30", &sheet],
    ));
    let room = Uuid::parse_str(placed["room"]["id"].as_str().expect("id")).expect("uuid");
    app.select_pcb_items(&[ItemRef::Room(room)]);
    let steps = undo_len(&app, &path);
    run_menu(&mut app, "arrange_in_room");
    assert!(translator::ran("arrange_in_room"));
    assert_eq!(undo_len(&app, &path), steps + 1);
    let r1 = live(&app, &path).footprints[0].position;
    assert!(r1.x > 30.0, "R1 moved into the room: {r1:?}");
}

#[test]
fn auto_place_answers_each_move_and_the_scores_and_a_dry_run_changes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    let sheet = format!("sheet=/{}", id(SHEET_A));
    headless(
        &mut app,
        &path,
        "place_board_room",
        &["start=30,-5", "end=55,-30", "name=dcdc", &sheet],
    );
    let before = serde_json::to_value(live(&app, &path)).expect("json");
    let steps = undo_len(&app, &path);
    let dry = answered(headless(
        &mut app,
        &path,
        "auto_place",
        &["weights=connection:3,edges:0", "dry_run=true"],
    ));
    assert_eq!(dry["dry_run"], true);
    assert_eq!(dry["weights"]["connection"], 3.0);
    assert_eq!(dry["weights"]["edges"], 0.0);
    assert_eq!(dry["rooms"], json!(["dcdc"]));
    let after = serde_json::to_value(live(&app, &path)).expect("json");
    assert_eq!(after, before, "a dry run changes nothing");
    assert_eq!(undo_len(&app, &path), steps);

    let run = answered(headless(
        &mut app,
        &path,
        "auto_place",
        &["weights=connection:3,edges:0"],
    ));
    assert_eq!(run["moved"], dry["moved"], "placed as the dry run said");
    assert_eq!(run["moved"].as_array().map(Vec::len), Some(2));
    assert!(run["score"]["before"]["connection"].is_number());
    assert!(run["score"]["after"]["edges"].is_number());
    assert_eq!(undo_len(&app, &path), steps + 1, "one undo step");
    for bad in ["weights=speed:1", "rooms=nowhere"] {
        let refused = headless(&mut app, &path, "auto_place", &[bad]);
        assert!(matches!(refused, CommandOutcome::Disabled { .. }), "{bad}");
    }
}

#[test]
fn auto_place_from_the_gui_runs_the_operand_handler() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    let sheet = format!("sheet=/{}", id(SHEET_A));
    headless(
        &mut app,
        &path,
        "place_board_room",
        &["start=30,-5", "end=55,-30", &sheet],
    );
    let steps = undo_len(&app, &path);
    run_menu(&mut app, "auto_place");
    assert!(translator::ran("auto_place"));
    assert_eq!(undo_len(&app, &path), steps + 1);
    run_menu(&mut app, "undo");
    assert_eq!(undo_len(&app, &path), steps, "one undo takes it back");
}

/// #2985: a room's operands are in the board's frame (its origin, Y up),
/// as a footprint's are: a part moved to the room's middle is inside it.
#[test]
fn a_room_and_a_footprint_from_operands_share_the_board_frame() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    let moved = headless(
        &mut app,
        &path,
        "set_footprint_position",
        &["designator=R1", "at=10,10"],
    );
    assert!(
        !matches!(moved, CommandOutcome::Disabled { .. }),
        "{moved:?}"
    );
    let sheet = format!("sheet=/{}", id(SHEET_A));
    let answer = answered(headless(
        &mut app,
        &path,
        "place_board_room",
        &["start=0,0", "end=20,20", &sheet],
    ));
    let parts = answer["room"]["parts"].as_array().expect("parts");
    let r1 = parts
        .iter()
        .find(|p| p["designator"] == "R1")
        .expect("R1 is the room's");
    assert_eq!(r1["inside"], true, "{answer}");
    let outline = &answer["room"]["outline"];
    assert_eq!(
        (outline["x"].as_f64(), outline["y"].as_f64()),
        (Some(0.0), Some(0.0))
    );
}

/// #3044: each length the file saves and a rectangle's far corner must fit
/// the file; 5e12 mm is 5e18 nm, inside `i64`, and 1e13 mm is not.
#[test]
fn an_outline_is_storable_only_when_every_saved_length_and_far_corner_fits() {
    use super::operands::storable;
    use signex_types::pcb::RoomOutline;

    let rect = |x_mm, w_mm| RoomOutline::Rect {
        x_mm,
        y_mm: 0.0,
        w_mm,
        h_mm: 10.0,
    };
    assert!(storable(&rect(0.0, 10.0)));
    assert!(!storable(&rect(-5e12, 1e13)), "the width");
    assert!(!storable(&rect(5e12, 5e12)), "the far corner");
    let triangle = |far| {
        RoomOutline::Polygon(vec![
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(far, 10.0),
        ])
    };
    assert!(storable(&triangle(5.0)));
    assert!(!storable(&triangle(1e13)), "a far corner");
}

/// Room `dcdc` over the sheet-A parts R1 (10, 10) and R2 (14, 12): 20 x 15
/// mm, its lower-left corner at (5, -20) in the board's frame.
fn place_dcdc(app: &mut Signex, path: &Path) {
    let sheet = format!("sheet=/{}", id(SHEET_A));
    let operands = ["start=5,-5", "end=25,-20", "name=dcdc", &sheet];
    answered(headless(app, path, "place_board_room", &operands));
}

/// Each part's origin, by designator.
fn origins(app: &Signex, path: &Path) -> Vec<(String, f64, f64)> {
    let board = live(app, path);
    let part =
        |fp: &signex_types::pcb::Footprint| (fp.reference.clone(), fp.position.x, fp.position.y);
    board.footprints.iter().map(part).collect()
}

fn designators(moved: &Value) -> Vec<&str> {
    let list = moved.as_array().expect("a list");
    list.iter()
        .map(|m| m["designator"].as_str().unwrap_or_default())
        .collect()
}

#[test]
fn set_board_room_moves_the_room_and_carries_its_unlocked_parts_as_one_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    place_dcdc(&mut app, &path);
    let before = origins(&app, &path);
    let steps = undo_len(&app, &path);
    let answer = answered(headless(
        &mut app,
        &path,
        "set_board_room",
        &["room=dcdc", "start=30,-5", "end=50,-20"],
    ));
    assert_eq!(
        (answer["changed"].as_bool(), answer["dry_run"].as_bool()),
        (Some(true), Some(false))
    );
    assert_eq!(answer["room"]["outline"]["x"], 30.0, "{answer}");
    assert_eq!(answer["room"]["outline"]["width"], 20.0, "{answer}");
    assert_eq!(designators(&answer["moved"]), ["R1", "R2"]);
    assert_eq!(answer["moved"][0]["to"], json!([35.0, -10.0]), "{answer}");
    let after = origins(&app, &path);
    let moved_by = |name: &str| {
        let pos = |list: &Vec<(String, f64, f64)>| {
            list.iter()
                .find(|p| p.0 == name)
                .map(|p| (p.1, p.2))
                .expect(name)
        };
        (
            pos(&after).0 - pos(&before).0,
            pos(&after).1 - pos(&before).1,
        )
    };
    assert_eq!(moved_by("R1"), (25.0, 0.0));
    assert_eq!(moved_by("R2"), (25.0, 0.0));
    assert_eq!(moved_by("R3"), (0.0, 0.0), "a part of another sheet stays");
    assert_eq!(undo_len(&app, &path), steps + 1, "one undo step");
    run_menu(&mut app, "undo");
    assert_eq!(
        origins(&app, &path),
        before,
        "one undo takes the parts back"
    );
    assert_eq!(undo_len(&app, &path), steps);
}

#[test]
fn set_board_room_reshapes_without_carrying_the_parts() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    place_dcdc(&mut app, &path);
    let before = origins(&app, &path);
    let steps = undo_len(&app, &path);
    let answer = answered(headless(
        &mut app,
        &path,
        "set_board_room",
        &["room=dcdc", "start=5,-5", "end=40,-30"],
    ));
    assert_eq!(answer["room"]["outline"]["width"], 35.0, "{answer}");
    assert_eq!(answer["room"]["outline"]["height"], 25.0, "{answer}");
    assert_eq!(answer["moved"], json!([]));
    assert_eq!(origins(&app, &path), before);
    assert_eq!(undo_len(&app, &path), steps + 1);

    // A polygon moved as it is takes its corners along: the same shape
    // 20 mm further down the board's Y.
    answered(headless(
        &mut app,
        &path,
        "place_board_room",
        &["corners=30,0;40,0;35,-10", "name=tri"],
    ));
    let steps = undo_len(&app, &path);
    let tri = answered(headless(
        &mut app,
        &path,
        "set_board_room",
        &["room=tri", "corners=30,-20;40,-20;35,-30"],
    ));
    let corners = &tri["room"]["outline"]["corners"];
    assert_eq!(
        corners,
        &json!([[30.0, -20.0], [40.0, -20.0], [35.0, -30.0]])
    );
    assert_eq!(undo_len(&app, &path), steps + 1);
}

#[test]
fn set_board_room_honours_the_lock() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    place_dcdc(&mut app, &path);
    let locked = answered(headless(
        &mut app,
        &path,
        "set_board_room",
        &["room=dcdc", "locked=true"],
    ));
    assert_eq!(locked["room"]["locked"], true);
    assert_eq!(locked["moved"], json!([]));

    let before = serde_json::to_value(live(&app, &path)).expect("json");
    let steps = undo_len(&app, &path);
    let refused = headless(
        &mut app,
        &path,
        "set_board_room",
        &["room=dcdc", "start=30,-5", "end=50,-20"],
    );
    assert!(
        matches!(refused, CommandOutcome::Disabled { .. }),
        "{refused:?}"
    );
    assert_eq!(
        serde_json::to_value(live(&app, &path)).expect("json"),
        before
    );
    assert_eq!(undo_len(&app, &path), steps, "a refused move makes no step");

    answered(headless(
        &mut app,
        &path,
        "set_board_room",
        &["room=dcdc", "locked=false"],
    ));
    let moved = answered(headless(
        &mut app,
        &path,
        "set_board_room",
        &["room=dcdc", "start=30,-5", "end=50,-20"],
    ));
    assert_eq!(
        designators(&moved["moved"]),
        ["R1", "R2"],
        "unlocked, it moves"
    );
}

#[test]
fn set_board_room_dry_run_changes_nothing_and_says_what_a_run_does() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    place_dcdc(&mut app, &path);
    let before = serde_json::to_value(live(&app, &path)).expect("json");
    let steps = undo_len(&app, &path);
    let operands = ["room=dcdc", "start=30,-5", "end=50,-20"];
    let dry = answered(headless(
        &mut app,
        &path,
        "set_board_room",
        &[operands[0], operands[1], operands[2], "dry_run=true"],
    ));
    assert_eq!(dry["dry_run"], true);
    assert_eq!(designators(&dry["moved"]), ["R1", "R2"]);
    assert_eq!(
        serde_json::to_value(live(&app, &path)).expect("json"),
        before
    );
    assert_eq!(undo_len(&app, &path), steps, "a dry run makes no step");

    let run = answered(headless(&mut app, &path, "set_board_room", &operands));
    assert_eq!(run["moved"], dry["moved"], "moved as the dry run said");
    assert_eq!(run["room"], dry["room"]);
    let again = answered(headless(&mut app, &path, "set_board_room", &operands));
    assert_eq!(again["changed"], false, "the room is already there");
    assert_eq!(undo_len(&app, &path), steps + 1, "a repeat makes no step");
}

/// R1 and R2 as `auto_place` left them, in the board's frame, by designator.
fn placed_at(answer: &Value) -> Vec<(String, f64, f64)> {
    let moved = answer["moved"].as_array().expect("moved");
    let at = |m: &Value| {
        let to = &m["to"];
        let name = m["designator"].as_str().unwrap_or_default();
        (
            name.to_string(),
            to[0].as_f64().unwrap_or(0.0),
            to[1].as_f64().unwrap_or(0.0),
        )
    };
    let mut parts: Vec<_> = moved.iter().map(at).collect();
    parts.sort_by(|a, b| a.0.cmp(&b.0));
    parts
}

fn apart(parts: &[(String, f64, f64)]) -> f64 {
    let (a, b) = (&parts[0], &parts[1]);
    (a.1 - b.1).hypot(a.2 - b.2)
}

#[test]
fn auto_place_marks_count_as_the_thermal_weight_says_and_write_no_property() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    let sheet = format!("sheet=/{}", id(SHEET_A));
    let room = ["start=30,-5", "end=55,-30", "name=dcdc", &sheet];
    answered(headless(&mut app, &path, "place_board_room", &room));
    let thermal =
        |weight: &str| format!("weights=connection:0,thermal:{weight},separation:0,edges:0");
    let run = |app: &mut Signex, extra: &[&str]| {
        let mut operands = vec!["dry_run=true"];
        operands.extend_from_slice(extra);
        answered(headless(app, &path, "auto_place", &operands))
    };
    let (on, off) = (thermal("1"), thermal("0"));
    let (on, off) = (on.as_str(), off.as_str());
    let plain = run(&mut app, &[on]);
    let marked = run(&mut app, &[on, "marks=R1:hot,R2:hot"]);
    assert_eq!(marked["marks"][0]["designator"], "R1", "{marked}");
    assert_eq!(marked["marks"][0]["roles"], json!(["hot"]));
    let (close, far) = (apart(&placed_at(&plain)), apart(&placed_at(&marked)));
    assert!(
        far > close,
        "the marks push the hot parts apart: {far} > {close}"
    );
    // Two hot bodies of 2 mm keep the 5 mm thermal gap.
    assert!(far >= 7.0 - 1e-6, "{far}");
    let weightless = run(&mut app, &[off, "marks=R1:hot,R2:hot"]);
    assert_eq!(
        placed_at(&weightless),
        placed_at(&run(&mut app, &[off])),
        "weight 0"
    );

    // The run moves the parts as its dry run said and writes no property.
    let before = live(&app, &path);
    let steps = undo_len(&app, &path);
    let ran = answered(headless(
        &mut app,
        &path,
        "auto_place",
        &[on, "marks=R1:hot,R2:hot"],
    ));
    assert_eq!(
        placed_at(&ran),
        placed_at(&marked),
        "placed as the dry run said"
    );
    let after = live(&app, &path);
    let properties = |board: &PcbBoard| {
        let each = board.footprints.iter().map(|fp| &fp.properties);
        serde_json::to_value(each.collect::<Vec<_>>()).expect("json")
    };
    assert_eq!(
        properties(&after),
        properties(&before),
        "the properties are as they were"
    );
    assert!(after.footprints.iter().all(|fp| fp.properties.is_empty()));
    assert_eq!(undo_len(&app, &path), steps + 1, "one undo step");
}

#[test]
fn auto_place_marks_take_quiet_for_sensitive_and_refuse_what_they_cannot_read() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    let sheet = format!("sheet=/{}", id(SHEET_A));
    let room = ["start=30,-5", "end=55,-30", &sheet];
    answered(headless(&mut app, &path, "place_board_room", &room));
    let ok = answered(headless(
        &mut app,
        &path,
        "auto_place",
        &["dry_run=true", "marks=R1:noisy, R2:quiet,R2:hot"],
    ));
    assert_eq!(ok["marks"][1]["roles"], json!(["hot", "sensitive"]), "{ok}");
    let before = serde_json::to_value(live(&app, &path)).expect("json");
    for bad in ["marks=R1", "marks=R1:loud", "marks=R9:hot", "marks=:hot"] {
        let refused = headless(&mut app, &path, "auto_place", &[bad]);
        assert!(matches!(refused, CommandOutcome::Disabled { .. }), "{bad}");
    }
    assert_eq!(
        serde_json::to_value(live(&app, &path)).expect("json"),
        before
    );
}

#[test]
fn set_board_room_refuses_what_it_cannot_do() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    place_dcdc(&mut app, &path);
    let before = serde_json::to_value(live(&app, &path)).expect("json");
    for operands in [
        vec!["room=dcdc"],
        vec!["room=dcdc", "start=1,1"],
        vec!["room=dcdc", "start=1,1", "end=1,9"],
        vec!["room=dcdc", "corners=0,0;1,1"],
        vec!["room=nowhere", "locked=true"],
    ] {
        let outcome = headless(&mut app, &path, "set_board_room", &operands);
        assert!(
            matches!(outcome, CommandOutcome::Disabled { .. }),
            "{operands:?}"
        );
    }
    assert_eq!(
        serde_json::to_value(live(&app, &path)).expect("json"),
        before
    );
}
