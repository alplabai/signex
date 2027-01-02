//! A change of the board that waits for the person's Allow. The differences
//! and the corners it names were read before the person was asked, so it is
//! refused when a switch changed the branch meanwhile.

use iced::Task;
use serde_json::{Value, json};

use super::super::person::{allow, ask, assert_ran, assert_turned_away, read};
use super::super::{BEFORE, BOARD, OPEN, Scene, answered};
use super::{
    APPLY, assert_untouched, call, footprint, land_closed_switch, on_board, switch as switch_both,
    synced_scene, synced_scene_of,
};
use crate::app::command::CommandArgs;
use crate::keymap::AppCommandId;

const REGION: &str = "place_board_region";
const SET_TEXT: &str = "set_footprint_text";
const SET_GRAPHIC: &str = "set_board_graphic";

/// Apply the differences the check answers now.
fn apply_args(scene: &mut Scene) -> Value {
    let (_, args) = call(scene, APPLY);
    json!(args.operand_texts())
}

fn region_args(scene: &Scene) -> Value {
    json!({
        "document": scene.folder.join(BOARD).display().to_string(),
        "layer": "TopCopper",
        "corners": "1,-4;9,-4;9,4;1,4",
    })
}

fn board_revision(scene: &Scene) -> u64 {
    let board = scene.folder.join(BOARD);
    let engine = scene.app.document_state.board_engine(&board);
    engine.expect("the board is open").revision()
}

/// Only the closed sheet is of the other branch: no open document moved, so
/// the answer of the person still holds.
#[test]
fn differences_are_not_applied_when_a_closed_sheet_changed_before_the_allow() {
    let mut scene = synced_scene();
    let args = apply_args(&mut scene);
    let reply = ask(&mut scene, APPLY, args);
    scene.begin_switch();
    let probes = land_closed_switch(&mut scene);
    scene.settle(probes);

    let work = allow(&mut scene);
    scene.settle(work);

    let words = ["Nothing was changed", "choose from the new answer"];
    assert_turned_away(&read(reply), &words);
    assert_untouched(&scene, APPLY);
}

/// The answer of the person no longer holds either. The agent is still told
/// to check again.
#[test]
fn differences_are_not_applied_when_the_sheets_were_read_again_before_the_allow() {
    let mut scene = synced_scene();
    let args = apply_args(&mut scene);
    let reply = ask(&mut scene, APPLY, args);
    let reloads = switch_both(&mut scene);
    scene.settle(reloads);

    let work = allow(&mut scene);
    scene.settle(work);

    let words = ["Nothing was changed", "choose from the new answer", OPEN];
    assert_turned_away(&read(reply), &words);
    assert_untouched(&scene, APPLY);
}

#[test]
fn differences_are_applied_after_the_allow_with_no_switch() {
    let mut scene = synced_scene();
    let args = apply_args(&mut scene);
    let reply = ask(&mut scene, APPLY, args);
    assert_untouched(&scene, APPLY);

    let work = allow(&mut scene);
    scene.settle(work);

    assert_ran(&read(reply));
    assert_eq!(on_board(&scene), BEFORE);
}

#[test]
fn corners_are_refused_when_the_branch_changed_before_the_allow() {
    let mut scene = synced_scene();
    let before = board_revision(&scene);
    let args = region_args(&scene);
    let reply = ask(&mut scene, REGION, args);
    scene.begin_switch();
    let _probes = land_closed_switch(&mut scene);

    let _journal = allow(&mut scene);

    let words = ["Nothing was changed", "read the document again"];
    assert_turned_away(&read(reply), &words);
    assert_eq!(board_revision(&scene), before);
}

/// The scene with a designator text to move on the footprint of `J1`.
fn scene_with_a_text() -> Scene {
    let mut named = footprint(0);
    let text = json!([{"key": "Reference", "value": "J1", "layer": "TopSilkscreen"}]);
    named.properties = serde_json::from_value(text).expect("a property");
    synced_scene_of(vec![named, footprint(1)])
}

/// Set `field` of the designator text of `J1`.
fn text_args(scene: &Scene, field: &str, value: &str) -> Value {
    json!({
        "document": scene.folder.join(BOARD).display().to_string(),
        "designator": "J1",
        "text": "designator",
        "field": field,
        "value": value,
    })
}

/// Draw a line on the board; its id.
fn add_line(scene: &mut Scene) -> String {
    let command = AppCommandId::new("add_board_graphic").expect("a catalog id");
    let document = format!("document={}", scene.folder.join(BOARD).display());
    let line = [
        document.as_str(),
        "kind=line",
        "start=1,1",
        "end=5,1",
        "layer=TopSilkscreen",
    ];
    let args = CommandArgs::parse_operands(&command, &line).expect("operands parse");
    let asked = scene.app.run_operands(&command, &args);
    let answer = answered("add_board_graphic", scene.outcome(asked, Task::none()));
    answer["id"].as_str().expect("an id").to_string()
}

/// Set `field` of the drawing `id`.
fn graphic_args(scene: &Scene, id: &str, field: &str, value: &str) -> Value {
    json!({
        "document": scene.folder.join(BOARD).display().to_string(),
        "id": id,
        "field": field,
        "value": value,
    })
}

/// Send `id`, change the branch and allow it. The reply, and whether the
/// board changed.
fn allowed_after_a_switch(scene: &mut Scene, id: &str, args: Value) -> (Value, bool) {
    let before = board_revision(scene);
    let reply = ask(scene, id, args);
    scene.begin_switch();
    let _probes = land_closed_switch(scene);
    let work = allow(scene);
    scene.settle(work);
    (read(reply), board_revision(scene) != before)
}

const READ_AGAIN: [&str; 2] = ["Nothing was changed", "read the document again"];

#[test]
fn a_coordinate_of_a_footprint_text_is_refused_when_the_branch_changed_before_the_allow() {
    for field in ["x", "y"] {
        let mut scene = scene_with_a_text();
        let args = text_args(&scene, field, "12");

        let (reply, is_changed) = allowed_after_a_switch(&mut scene, SET_TEXT, args);

        assert_turned_away(&reply, &READ_AGAIN);
        assert!(!is_changed, "`{field}` was set");
    }
}

#[test]
fn a_coordinate_of_a_drawing_is_refused_when_the_branch_changed_before_the_allow() {
    for field in ["start_x", "start_y", "end_x", "end_y"] {
        let mut scene = synced_scene();
        let id = add_line(&mut scene);
        let args = graphic_args(&scene, &id, field, "12");

        let (reply, is_changed) = allowed_after_a_switch(&mut scene, SET_GRAPHIC, args);

        assert_turned_away(&reply, &READ_AGAIN);
        assert!(!is_changed, "`{field}` was set");
    }
}

#[test]
fn a_text_field_that_is_no_coordinate_is_set_after_the_allow_on_another_branch() {
    let mut scene = scene_with_a_text();
    let args = text_args(&scene, "height", "2.5");
    let (reply, is_changed) = allowed_after_a_switch(&mut scene, SET_TEXT, args);
    assert_ran(&reply);
    assert!(is_changed, "the height was not set");
}

/// The layer is no place, but the drawing is named by its id.
#[test]
fn a_drawing_named_by_its_id_is_refused_when_the_branch_changed_before_the_allow() {
    let mut scene = synced_scene();
    let id = add_line(&mut scene);
    let args = graphic_args(&scene, &id, "layer", "BottomSilkscreen");

    let (reply, is_changed) = allowed_after_a_switch(&mut scene, SET_GRAPHIC, args);

    let words = ["Nothing was changed", "choose from the new answer"];
    assert_turned_away(&reply, &words);
    assert!(!is_changed, "the layer was set");
}

/// The board itself is what the switch changed.
fn switch_the_board(scene: &mut Scene) -> Task<crate::app::Message> {
    scene.begin_switch();
    scene.land_switch(&[BOARD])
}

#[test]
fn corners_are_refused_while_the_board_is_still_read_at_the_allow() {
    let mut scene = synced_scene();
    let before = board_revision(&scene);
    let args = region_args(&scene);
    let reply = ask(&mut scene, REGION, args);
    let _reloads = switch_the_board(&mut scene);

    let _journal = allow(&mut scene);

    let words = ["Nothing was changed", "is still being read again", BOARD];
    assert_turned_away(&read(reply), &words);
    assert_eq!(board_revision(&scene), before);
}

/// Its file is gone, so the board stays as it was before the switch.
#[test]
fn corners_on_a_board_left_behind_are_refused_by_its_name() {
    let mut scene = synced_scene();
    let before = board_revision(&scene);
    let args = region_args(&scene);
    let reply = ask(&mut scene, REGION, args);
    let reloads = switch_the_board(&mut scene);
    std::fs::remove_file(scene.folder.join(BOARD)).expect("remove the board");
    scene.settle(reloads);

    let _journal = allow(&mut scene);

    let words = ["Nothing was changed", "before the branch switch", BOARD];
    assert_turned_away(&read(reply), &words);
    assert_eq!(board_revision(&scene), before);
}

#[test]
fn corners_are_placed_after_the_allow_with_no_switch() {
    let mut scene = synced_scene();
    let before = board_revision(&scene);
    let args = region_args(&scene);
    let reply = ask(&mut scene, REGION, args);

    let work = allow(&mut scene);
    scene.settle(work);

    assert_ran(&read(reply));
    assert_ne!(board_revision(&scene), before);
}
