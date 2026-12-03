//! #2457 — rooms through `Signex::update`: Place ▸ Room, Room Properties
//! edits and their undo, and Create Rooms from Sheets as one undo step.

use std::path::{Path, PathBuf};

use pcb_geom::ItemRef;
use signex_engine::pcb::rooms::SheetMembers;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::schematic::InstancePath;
use signex_widgets::tree_view::TreeNode;
use uuid::Uuid;

use super::{CreateRoomsDialog, CreateRoomsMsg, RoomField, RoomMsg};
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::pcb_tools::BoardPlaceTool;
use crate::app::{Message, Signex};
use crate::dock::DockMessage;
use crate::menu_bar::MenuMessage;
use crate::panels::PanelMsg;

const SHEET_A: u128 = 0xA;
const SHEET_B: u128 = 0xB;

fn part(n: u128, x: f64, y: f64, sheet: u128) -> serde_json::Value {
    serde_json::json!({
        "uuid": Uuid::from_u128(n), "reference": format!("R{n}"),
        "position": {"x": x, "y": y}, "layer": "TopCopper",
        "schematic_link": {"sheet": [Uuid::from_u128(sheet)], "units": [Uuid::from_u128(100 + n)]}
    })
}

/// A 60 x 40 mm board: R1 and R2 on sheet A, R3 on sheet B below the board
/// where Update PCB stages new parts.
fn board() -> PcbBoard {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5},
        "outline": [
            {"x": 0.0, "y": 0.0}, {"x": 60.0, "y": 0.0},
            {"x": 60.0, "y": 40.0}, {"x": 0.0, "y": 40.0}
        ],
        "layers": [{"id": 0, "name": "TopCopper", "layer_type": "signal"}],
        "footprints": [
            part(1, 10.0, 10.0, SHEET_A),
            part(2, 14.0, 12.0, SHEET_A),
            part(3, 5.0, 55.0, SHEET_B),
        ]
    }))
    .expect("the fixture board")
}

pub(crate) fn app_with(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.unit = signex_types::coord::Unit::Mm;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    (app, path)
}

fn run(app: &mut Signex, id: &str) {
    let task = app.update(Message::Menu(MenuMessage::command(id)));
    settle(app, task);
}

fn room_msg(app: &mut Signex, msg: RoomMsg) {
    let task = app.update(Message::Dock(DockMessage::Panel(PanelMsg::Room(msg))));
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

/// Place ▸ Room: two corners draw `Room 1` as one step, the tool ends and
/// the room is selected, so Properties shows it.
#[test]
fn place_room_draws_and_selects_the_room() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    run(&mut app, "place_board_room");
    assert_eq!(
        app.own_board_tool().map(|s| s.tool),
        Some(BoardPlaceTool::Room)
    );
    let before = undo_len(&app, &path);
    assert!(app.board_tool_clicked(Point::new(5.0, 5.0)));
    assert!(
        live(&app, &path).rooms.is_empty(),
        "one corner places nothing"
    );
    assert!(app.board_tool_clicked(Point::new(25.0, 20.0)));
    let board = live(&app, &path);
    assert_eq!(board.rooms.len(), 1);
    assert_eq!(board.rooms[0].name, "Room 1");
    assert_eq!(board.rooms[0].colour, "#2CA8B8");
    assert_eq!(undo_len(&app, &path), before + 1);
    assert!(app.own_board_tool().is_none(), "the tool ends");
    let id = board.rooms[0].uuid;
    assert!(
        app.interaction_state
            .pcb_selection
            .selection()
            .items()
            .any(|i| i == ItemRef::Room(id))
    );
    let summary = app
        .document_view
        .panel_ctx
        .pcb_board
        .as_ref()
        .expect("summary");
    assert_eq!(summary.room.as_ref().map(|r| r.room.uuid), Some(id));
}

/// Each Room Properties edit is one undo step; X moves the room's parts.
#[test]
fn room_properties_edits_are_undone_one_by_one() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    run(&mut app, "place_board_room");
    app.board_tool_clicked(Point::new(5.0, 5.0));
    app.board_tool_clicked(Point::new(25.0, 20.0));
    let room = live(&app, &path).rooms[0].uuid;
    let steps = undo_len(&app, &path);
    room_msg(&mut app, RoomMsg::KeepToggled { room, keep: true });
    assert!(live(&app, &path).rooms[0].keep_parts_inside);
    room_msg(
        &mut app,
        RoomMsg::FieldEdited {
            room,
            field: RoomField::Name,
            text: "dcdc".into(),
        },
    );
    room_msg(
        &mut app,
        RoomMsg::FieldSubmitted {
            room,
            field: RoomField::Name,
        },
    );
    assert_eq!(live(&app, &path).rooms[0].name, "dcdc");
    assert_eq!(undo_len(&app, &path), steps + 2);
    run(&mut app, "undo");
    assert_eq!(live(&app, &path).rooms[0].name, "Room 1");
    assert!(live(&app, &path).rooms[0].keep_parts_inside);
    run(&mut app, "undo");
    assert!(!live(&app, &path).rooms[0].keep_parts_inside);
}

pub(crate) fn sheets() -> Vec<SheetMembers> {
    let at = |n: u128| InstancePath::from_chain(vec![Uuid::from_u128(n)]);
    vec![
        SheetMembers {
            name: "dcdc".into(),
            file: "dcdc.snxsch".into(),
            placements: vec![at(SHEET_A)],
        },
        SheetMembers {
            name: "mcu".into(),
            file: "mcu.snxsch".into(),
            placements: vec![at(SHEET_B)],
        },
    ]
}

/// Create makes every ticked room and moves the staged part into its room,
/// all as one undo step; an unticked room is left out.
#[test]
fn create_rooms_makes_the_ticked_rooms_in_one_undo_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    app.ui_state.rooms.create = Some(Box::new(CreateRoomsDialog::new(
        path.clone(),
        "project.snxprj".into(),
        sheets(),
    )));
    let steps = undo_len(&app, &path);
    let task = app.update(Message::from(CreateRoomsMsg::Confirmed));
    settle(&mut app, task);
    let board = live(&app, &path);
    let names: Vec<&str> = board.rooms.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["dcdc", "mcu"]);
    assert!(app.ui_state.rooms.create.is_none(), "the dialog closes");
    assert_eq!(undo_len(&app, &path), steps + 1, "one undo step");
    let r3 = board
        .footprints
        .iter()
        .find(|f| f.reference == "R3")
        .expect("R3");
    assert!(r3.position.y < 40.0, "the staged part moved onto the board");
    run(&mut app, "undo");
    assert!(live(&app, &path).rooms.is_empty());

    app.ui_state.rooms.create = Some(Box::new(CreateRoomsDialog::new(
        path.clone(),
        "project.snxprj".into(),
        sheets(),
    )));
    let task = app.update(Message::from(CreateRoomsMsg::RowToggled("mcu".into())));
    settle(&mut app, task);
    let task = app.update(Message::from(CreateRoomsMsg::Confirmed));
    settle(&mut app, task);
    let names: Vec<String> = live(&app, &path)
        .rooms
        .iter()
        .map(|r| r.name.clone())
        .collect();
    assert_eq!(names, ["dcdc"]);
}

fn sheet_row(file: &str, placements: Vec<Uuid>) -> crate::panels::SheetInfo {
    crate::panels::SheetInfo {
        name: file.into(),
        filename: file.into(),
        sym_count: 0,
        wire_count: 0,
        label_count: 0,
        is_open: false,
        is_dirty: false,
        is_active: false,
        missing: false,
        is_child_reference: true,
        file_key: file.into(),
        in_project_list: false,
        unreadable: false,
        children: Vec::new(),
        placements,
    }
}

fn find<'a>(nodes: &'a [TreeNode], key: &str) -> Option<&'a TreeNode> {
    nodes.iter().find_map(|n| {
        if n.key == key {
            Some(n)
        } else {
            find(&n.children, key)
        }
    })
}

/// The keys from the root to the row keyed `key`.
fn key_path(nodes: &[TreeNode], key: &str) -> Option<Vec<String>> {
    nodes.iter().find_map(|n| {
        if n.key == key {
            return Some(vec![n.key.clone()]);
        }
        let mut path = key_path(&n.children, key)?;
        path.insert(0, n.key.clone());
        Some(path)
    })
}

fn draw_room(app: &mut Signex) -> Uuid {
    run(app, "place_board_room");
    app.board_tool_clicked(Point::new(5.0, 5.0));
    app.board_tool_clicked(Point::new(25.0, 20.0));
    app.document_state
        .pcb_board(&app.active_tab_path().expect("tab"))
        .expect("board")
        .rooms
        .last()
        .expect("the room")
        .uuid
}

/// Mockup row 163: a sheet lists a room per channel with its area and its
/// own colour; a room no sheet claims sits in Board rooms under the PCB row.
#[test]
fn the_projects_tree_lists_rooms_under_their_sheet_and_the_pcb_row() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    let at = |n: u128| InstancePath::from_chain(vec![Uuid::from_u128(n)]);
    let twice = vec![SheetMembers {
        name: "dcdc".into(),
        file: "dcdc.snxsch".into(),
        placements: vec![at(SHEET_A), at(SHEET_B)],
    }];
    app.ui_state.rooms.create = Some(Box::new(CreateRoomsDialog::new(
        path.clone(),
        "project.snxprj".into(),
        twice,
    )));
    let task = app.update(Message::from(CreateRoomsMsg::Confirmed));
    settle(&mut app, task);
    let drawn = draw_room(&mut app);
    app.refresh_panel_ctx();

    let mut ctx = app.document_view.panel_ctx.clone();
    let mut project = ctx.projects[0].clone();
    assert_eq!(project.rooms.len(), 3, "the loaded board's rooms");
    project.sheets = vec![sheet_row(
        "dcdc.snxsch",
        vec![Uuid::from_u128(SHEET_A), Uuid::from_u128(SHEET_B)],
    )];
    ctx.projects = vec![project];
    let tree = crate::panels::build_project_tree(&ctx);

    let sheet = find(&tree, "dcdc.snxsch").expect("the sheet row");
    assert_eq!(sheet.children.len(), 2, "one row per channel");
    for room in &sheet.children {
        assert!(room.key.starts_with("room:"));
        assert!(room.meta.as_deref().is_some_and(|m| m.ends_with(" mm²")));
        assert!(room.swatch.is_some(), "the room's own colour");
    }
    let pcb = find(&tree, "board.snxpcb").expect("the PCB row");
    let group = &pcb.children[0];
    assert_eq!(group.label, "Board rooms");
    let keys: Vec<&str> = group.children.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(keys, [format!("room:{drawn}")]);
}

/// A room whose sheet is nested below what the tree lists sits under its
/// nearest listed ancestor; a room with no source stays in Board rooms.
#[test]
fn a_nested_room_sits_under_its_nearest_listed_ancestor() {
    use signex_types::pcb::{Room, RoomOutline, RoomSource};
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_with(dir.path());
    app.refresh_panel_ctx();
    let id = |n: u128| Uuid::from_u128(n);
    let room = |n: u128, chain: Option<Vec<Uuid>>| {
        let outline = RoomOutline::rect_between(Point::new(0.0, 0.0), Point::new(2.0, 3.0));
        let mut room = Room::drawn(id(n), format!("r{n}"), "#2CA8B8", outline);
        room.source = chain.map(|c| RoomSource {
            sheet: InstancePath::from_chain(c),
            channel: None,
        });
        crate::panels::RoomRow::of(&room)
    };
    let mut parent = sheet_row("power.snxsch", vec![id(0xA)]);
    parent.children = vec![sheet_row("buck.snxsch", vec![id(0xB)])];

    let mut ctx = app.document_view.panel_ctx.clone();
    let mut project = ctx.projects[0].clone();
    project.sheets = vec![parent];
    // Two levels below the middle sheet (C is not listed), and no source.
    project.rooms = vec![
        room(1, Some(vec![id(0xA), id(0xB), id(0xC)])),
        room(2, None),
    ];
    ctx.projects = vec![project];
    let tree = crate::panels::build_project_tree(&ctx);

    let buck = find(&tree, "buck.snxsch").expect("the middle sheet row");
    let under: Vec<&str> = buck.children.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(under, ["r1"]);
    let group = find(&tree, "board-rooms").expect("Board rooms");
    let loose: Vec<&str> = group.children.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(loose, ["r2"]);
}

/// A click on a room row selects the room, and brings the board's tab to
/// the front when another tab is in view.
#[test]
fn a_click_on_a_room_row_selects_the_room_on_its_board() {
    use signex_widgets::tree_view::TreeMsg;
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with(dir.path());
    let room = draw_room(&mut app);
    app.select_pcb_items(&[]);
    app.open_pcb_tab(dir.path().join("other.snxpcb"), "other".into(), board());
    assert_ne!(app.active_tab_path().as_deref(), Some(path.as_path()));
    app.refresh_panel_ctx();

    let tree = &app.document_view.panel_ctx.project_tree;
    let key = key_path(tree, &format!("room:{room}")).expect("the room row");
    let click = PanelMsg::Tree(TreeMsg::Select(key));
    let task = app.update(Message::Dock(DockMessage::Panel(click)));
    settle(&mut app, task);

    assert_eq!(app.active_tab_path().as_deref(), Some(path.as_path()));
    let held = super::selected_rooms(&app.interaction_state.pcb_selection);
    assert_eq!(held, [room]);
}

/// #3381: a board no tab holds still lists its rooms, read off the UI thread
/// by the project-tree probe, and a click on one opens the board and selects
/// the room once the read lands.
#[test]
fn a_closed_boards_rooms_are_listed_and_a_click_selects_one_once_it_opens() {
    use signex_types::pcb::{Room, RoomOutline};
    use signex_widgets::tree_view::TreeMsg;
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.path().join("board.snxpcb");
    let id = Uuid::from_u128(0x3381);
    let mut on_disk = board();
    let outline = RoomOutline::rect_between(Point::new(0.0, 0.0), Point::new(10.0, 10.0));
    (on_disk.rooms).push(Room::drawn(id, "Power".into(), "#C8A02C", outline));
    let text = signex_types::format::SnxPcb::new(on_disk)
        .write_string()
        .expect("the board writes");
    std::fs::write(&path, text).expect("write the board");

    app.refresh_panel_ctx();
    assert!(app.document_view.panel_ctx.projects[0].rooms.is_empty());
    let (generation, request) = (app.document_state.project_fs)
        .begin_probe(false)
        .expect("a probe starts");
    assert_eq!(
        request.boards,
        std::slice::from_ref(&path),
        "the closed board is read"
    );
    let facts = crate::app::state::project_fs::probe(&request);
    let task = app.handle_project_fs_probed(generation, Ok(Box::new(facts)));
    settle(&mut app, task);

    let rows = &app.document_view.panel_ctx.projects[0].rooms;
    assert_eq!(rows.iter().map(|r| r.id).collect::<Vec<_>>(), [id]);
    let tree = &app.document_view.panel_ctx.project_tree;
    let key = key_path(tree, &format!("room:{id}")).expect("the room row");
    assert!(
        app.document_state.pcb_board(&path).is_none(),
        "still closed"
    );

    let click = PanelMsg::Tree(TreeMsg::Select(key));
    let task = app.update(Message::Dock(DockMessage::Panel(click)));
    settle(&mut app, task);

    assert_eq!(app.active_tab_path().as_deref(), Some(path.as_path()));
    let held = super::selected_rooms(&app.interaction_state.pcb_selection);
    assert_eq!(held, [id], "the room is selected once the board opens");
    assert!(app.ui_state.rooms.tree_select.is_none());
}
