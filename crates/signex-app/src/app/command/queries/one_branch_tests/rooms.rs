//! Create Rooms from Sheets makes its rooms from one state of the project
//! (#4445). The command waits and reads again, but one that names its `rooms`
//! chose them by an earlier read and is refused. The dialog waits for its list,
//! and a list read before a switch makes no room.

use std::time::Duration;

use iced::Task;
use serde_json::{Value, json};
use signex_types::format::SnxPcb;
use signex_types::project::SetupProfile;
use signex_types::schematic::{ChildSheet, SchematicSheet};
use uuid::Uuid;

use super::{
    BOARD, CLOSED, OPEN, PROJECT, Scene, answered, brought_by, person, refused, write_sheet,
};
use crate::app::Message;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::rooms::CreateRoomsMsg;
use crate::diagnostics::newest_entry_id;
use crate::keymap::AppCommandId;

const COMMAND: &str = "create_rooms_from_sheets";

/// The sheet the open root places on the branch left.
const PLACED_BEFORE: &str = CLOSED;
/// The one it places on the other branch.
const PLACED_AFTER: &str = "other.snxsch";

/// The rooms of either branch: each has the name of its sheet.
const ROOM_BEFORE: [&str; 1] = ["closed"];
const ROOM_AFTER: [&str; 1] = ["other"];

/// What the caller of chosen rooms is told.
const CHOOSE_AGAIN: [&str; 2] = ["Nothing was changed", "choose from the new answer"];

fn empty_sheet(id: u128) -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::from_u128(id),
        paper_size: "A4".into(),
        ..SchematicSheet::default()
    }
}

/// The root sheet, which places `child`.
fn root(child: &str) -> SchematicSheet {
    let placed: ChildSheet = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0x4445_a000 + child.len() as u128),
        "name": child.trim_end_matches(".snxsch"),
        "filename": child,
        "position": {"x": 0.0, "y": 0.0},
        "size": [20.0, 10.0]
    }))
    .expect("a child sheet");
    SchematicSheet {
        child_sheets: vec![placed],
        ..empty_sheet(0xa4445)
    }
}

/// The project with its root open and its board in view. Both child sheets
/// are on disk on either branch.
fn rooms_scene() -> Scene {
    let dir = tempfile::tempdir().expect("a folder");
    write_sheet(dir.path(), OPEN, root(PLACED_BEFORE));
    write_sheet(dir.path(), PLACED_BEFORE, empty_sheet(0xb4445));
    write_sheet(dir.path(), PLACED_AFTER, empty_sheet(0xc4445));
    let mut scene = Scene::of(dir, &[OPEN], root(PLACED_BEFORE));
    let docs = &mut scene.app.document_state;
    docs.projects[0].data.pcb_file = Some(BOARD.to_string());
    docs.active_project = Some(docs.projects[0].id);
    let board = SetupProfile::Standard.pcb(2).new_board();
    let path = scene.folder.join(BOARD);
    let text = SnxPcb::new(board.clone()).write_string().expect("encode");
    std::fs::write(&path, text).expect("write the board");
    scene.app.open_pcb_tab(path, BOARD.to_string(), board);
    scene
}

/// The switch landed; the task holds the reload of the open root.
fn switch(scene: &mut Scene) -> Task<Message> {
    scene.begin_switch();
    land_root_switch(scene)
}

fn land_root_switch(scene: &mut Scene) -> Task<Message> {
    write_sheet(&scene.folder, OPEN, root(PLACED_AFTER));
    scene.land_switch(&[OPEN])
}

fn leave_root_behind(scene: &mut Scene, reloads: Task<Message>) {
    std::fs::remove_file(scene.folder.join(OPEN)).expect("remove the sheet");
    scene.settle(reloads);
}

fn send(scene: &mut Scene) -> (CommandOutcome, Task<Message>) {
    send_with(scene, &[])
}

/// Ask for the room of the closed sheet by its name, read before.
fn send_chosen(scene: &mut Scene) -> (CommandOutcome, Task<Message>) {
    send_with(scene, &["rooms=closed"])
}

fn send_with(scene: &mut Scene, more: &[&str]) -> (CommandOutcome, Task<Message>) {
    let command = AppCommandId::new(COMMAND).expect("a catalog id");
    let document = format!("document={}", scene.folder.join(BOARD).display());
    let mut operands = vec![document.as_str()];
    operands.extend_from_slice(more);
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands parse");
    scene.app.run_operands(&command, &args)
}

fn rooms(scene: &Scene) -> Vec<String> {
    let board = scene.folder.join(BOARD);
    let board = scene.app.document_state.pcb_board(&board);
    let rooms = &board.expect("the board is open").rooms;
    rooms.iter().map(|room| room.name.clone()).collect()
}

fn assert_refused(scene: &Scene, outcome: CommandOutcome, words: &[&str]) {
    let text = refused(COMMAND, outcome);
    for word in words {
        assert!(text.contains(word), "it does not say {word:?}: {text}");
    }
    assert!(rooms(scene).is_empty(), "{:?}", rooms(scene));
    assert!(scene.app.agent.readings.is_empty());
}

#[test]
fn rooms_made_before_the_reload_wait_and_are_of_the_new_branch() {
    let mut scene = rooms_scene();
    let reloads = switch(&mut scene);

    let asked = send(&mut scene);
    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
    assert!(rooms(&scene).is_empty(), "{:?}", rooms(&scene));
    let outcome = scene.outcome(asked, reloads);

    answered(COMMAND, outcome);
    assert_eq!(rooms(&scene), ROOM_AFTER);
    assert!(scene.app.agent.readings.is_empty());
}

#[test]
fn rooms_whose_project_changed_before_they_are_made_are_read_again() {
    let mut scene = rooms_scene();
    let (asked, work) = send(&mut scene);
    let read = brought_by(work);
    let reloads = switch(&mut scene);

    let left = scene.report(read);

    assert!(scene.is_waiting(), "it went on with what it had read");
    assert!(rooms(&scene).is_empty(), "{:?}", rooms(&scene));
    let outcome = scene.outcome((asked, left), reloads);
    answered(COMMAND, outcome);
    assert_eq!(rooms(&scene), ROOM_AFTER);
}

/// The checkout holds what the command read, so its caller gets an outcome.
#[test]
fn rooms_whose_read_lands_during_a_checkout_are_read_again() {
    let mut scene = rooms_scene();
    let (asked, work) = send(&mut scene);
    scene.begin_switch();

    let left = scene.step(work);

    assert!(rooms(&scene).is_empty(), "{:?}", rooms(&scene));
    let landed = land_root_switch(&mut scene);
    let outcome = scene.outcome((asked, left), landed);
    answered(COMMAND, outcome);
    assert_eq!(rooms(&scene), ROOM_AFTER);
}

#[test]
fn rooms_beside_a_sheet_left_behind_are_refused_by_its_name() {
    let mut scene = rooms_scene();
    let reloads = switch(&mut scene);
    leave_root_behind(&mut scene, reloads);

    let asked = send(&mut scene);
    let outcome = scene.outcome(asked, Task::none());

    let words = ["Nothing was changed", "before the branch switch", OPEN];
    assert_refused(&scene, outcome, &words);
}

#[test]
fn rooms_with_no_time_left_are_refused_by_the_name_of_the_document() {
    let mut scene = rooms_scene();
    scene.app.agent.read_wait = Duration::ZERO;
    let _reloads = switch(&mut scene);

    let asked = send(&mut scene);
    let outcome = scene.outcome(asked, Task::none());

    let words = ["Nothing was changed", "is still being read again", OPEN];
    assert_refused(&scene, outcome, &words);
}

/// With no time to wait, a command that waited would be refused.
#[test]
fn with_no_switch_rooms_do_not_wait() {
    let mut scene = rooms_scene();
    scene.app.agent.read_wait = Duration::ZERO;

    let asked = send(&mut scene);
    assert!(!scene.is_waiting());
    let outcome = scene.outcome(asked, Task::none());

    answered(COMMAND, outcome);
    assert_eq!(rooms(&scene), ROOM_BEFORE);
}

#[test]
fn chosen_rooms_with_no_switch_are_made() {
    let mut scene = rooms_scene();

    let asked = send_chosen(&mut scene);
    let outcome = scene.outcome(asked, Task::none());

    answered(COMMAND, outcome);
    assert_eq!(rooms(&scene), ROOM_BEFORE);
}

#[test]
fn chosen_rooms_are_refused_before_the_reload_lands() {
    let mut scene = rooms_scene();
    let _reloads = switch(&mut scene);

    let asked = send_chosen(&mut scene);

    assert!(!scene.is_waiting(), "it waits: {:?}", asked.0);
    let outcome = scene.outcome(asked, Task::none());
    let words = [
        "is still being read again",
        CHOOSE_AGAIN[0],
        CHOOSE_AGAIN[1],
    ];
    assert_refused(&scene, outcome, &words);
}

#[test]
fn chosen_rooms_are_refused_when_the_branch_changed_before_they_are_made() {
    let mut scene = rooms_scene();
    let (asked, work) = send_chosen(&mut scene);
    let read = brought_by(work);
    let reloads = switch(&mut scene);

    let left = scene.report(read);

    assert!(!scene.is_waiting(), "it waits to start again");
    let outcome = scene.outcome((asked, left), reloads);
    assert_refused(&scene, outcome, &CHOOSE_AGAIN);
}

#[test]
fn chosen_rooms_whose_read_lands_during_a_checkout_are_refused() {
    let mut scene = rooms_scene();
    let (asked, work) = send_chosen(&mut scene);
    scene.begin_switch();

    let left = scene.step(work);

    let landed = land_root_switch(&mut scene);
    let outcome = scene.outcome((asked, left), landed);
    assert_refused(&scene, outcome, &CHOOSE_AGAIN);
}

/// Ask with `args` for rooms, change a closed sheet with a switch, and allow
/// it. The reply.
fn allowed_after_a_switch(scene: &mut Scene, mut args: Value) -> Value {
    args["document"] = json!(scene.folder.join(BOARD).display().to_string());
    let reply = person::ask(scene, COMMAND, args);
    scene.begin_switch();
    write_sheet(&scene.folder, PLACED_BEFORE, empty_sheet(0xd4445));
    let probes = scene.land_switch(&[PLACED_BEFORE]);
    scene.settle(probes);
    let work = person::allow(scene);
    scene.settle(work);
    person::read(reply)
}

#[test]
fn chosen_rooms_are_refused_when_the_branch_changed_before_the_allow() {
    let mut scene = rooms_scene();

    let reply = allowed_after_a_switch(&mut scene, json!({"rooms": "closed"}));

    person::assert_turned_away(&reply, &CHOOSE_AGAIN);
    assert!(rooms(&scene).is_empty(), "{:?}", rooms(&scene));
}

#[test]
fn rooms_of_every_sheet_are_made_after_the_allow_on_another_branch() {
    let mut scene = rooms_scene();

    let reply = allowed_after_a_switch(&mut scene, json!({}));

    person::assert_ran(&reply);
    assert_eq!(rooms(&scene), ROOM_BEFORE);
}

/// Open the dialog on the board in view. Its read is in the task.
fn open_dialog(scene: &mut Scene) -> Task<Message> {
    scene.app.update(CreateRoomsMsg::Requested.into())
}

/// The sheets the dialog lists; `None` when it is not open.
fn listed(scene: &Scene) -> Option<Vec<String>> {
    let dialog = scene.app.ui_state.rooms.create.as_ref()?;
    Some(dialog.sheets.iter().map(|s| s.name.clone()).collect())
}

fn press_create(scene: &mut Scene) {
    let task = scene.app.update(CreateRoomsMsg::Confirmed.into());
    scene.settle(task);
}

#[test]
fn the_rooms_dialog_opened_before_the_reload_lists_the_new_branch() {
    let mut scene = rooms_scene();
    let reloads = switch(&mut scene);

    let opened = open_dialog(&mut scene);
    assert!(scene.is_waiting(), "the dialog did not wait");
    scene.settle(reloads);
    scene.settle(opened);

    assert_eq!(listed(&scene).expect("the dialog opens"), ROOM_AFTER);
    press_create(&mut scene);
    assert_eq!(rooms(&scene), ROOM_AFTER);
}

#[test]
fn the_rooms_dialog_whose_project_changed_while_it_read_reads_again() {
    let mut scene = rooms_scene();
    let opened = open_dialog(&mut scene);
    let read = brought_by(opened);
    let reloads = switch(&mut scene);

    let left = scene.report(read);

    assert!(listed(&scene).is_none(), "it shows what it read before");
    scene.settle(reloads);
    scene.settle(left);
    assert_eq!(listed(&scene).expect("the dialog opens"), ROOM_AFTER);
}

/// The switch changes a closed sheet only, so no reload tells that the list
/// is out of date.
#[test]
fn a_rooms_list_read_before_a_switch_makes_no_room_and_says_why() {
    let mut scene = rooms_scene();
    let opened = open_dialog(&mut scene);
    scene.settle(opened);
    assert_eq!(listed(&scene).expect("the dialog opens"), ROOM_BEFORE);
    scene.begin_switch();
    write_sheet(&scene.folder, PLACED_BEFORE, empty_sheet(0xd4445));
    let landed = scene.land_switch(&[PLACED_BEFORE]);
    scene.settle(landed);
    let mark = newest_entry_id();

    press_create(&mut scene);

    assert!(rooms(&scene).is_empty(), "{:?}", rooms(&scene));
    assert!(listed(&scene).is_some(), "the dialog stays open");
    assert!(scene.has_said_nothing_was_changed(mark, PROJECT));
    let shown = scene.app.create_rooms_refusal().expect("it says why");
    assert!(shown.contains(PROJECT), "{shown}");
}

#[test]
fn the_rooms_dialog_does_not_open_beside_a_sheet_left_behind() {
    let mut scene = rooms_scene();
    let reloads = switch(&mut scene);
    leave_root_behind(&mut scene, reloads);
    let mark = newest_entry_id();

    let opened = open_dialog(&mut scene);
    scene.settle(opened);

    assert!(listed(&scene).is_none(), "{:?}", listed(&scene));
    assert!(scene.has_said_nothing_was_changed(mark, OPEN));
}
