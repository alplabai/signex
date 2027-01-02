//! An edit that waits for the person's Allow. One that names a point or a pin
//! took it from the sheets it read before, and so did one that names an item by
//! its id, so it is refused when the branch changed while the person was asked.
//! One with neither runs. `changes/allowed.rs` and `variants.rs` have the
//! commands that carry another earlier choice.

use iced::Task;
use serde_json::{Value, json};
use signex_types::schematic::{Point, SchDrawing, SchImage};
use uuid::Uuid;

use super::super::person::{self, Reply, assert_ran, read};
use super::super::{BEFORE as PARTS, OPEN, Scene, brought_by, closed_sheet, write_sheet};
use super::{
    BEFORE, SYMBOL, assert_refused, assert_untouched, both_open_scene, entries, list_by_name,
    notes, parent, send, send_list, switch, sync_alone,
};
use crate::app::Message;
use crate::app::command::CommandOutcome;

/// What the agent is told once the sheets were read again.
const READ_AGAIN: [&str; 2] = ["Nothing was changed", "read the document again"];

/// The same for an item named by its id.
const CHOOSE_AGAIN: [&str; 2] = ["Nothing was changed", "choose from the new answer"];

fn document(scene: &Scene) -> String {
    scene.folder.join(OPEN).display().to_string()
}

/// Send `id` with `args` for the open sheet; it waits for the person.
fn ask(scene: &mut Scene, id: &str, mut args: Value) -> Reply {
    args["document"] = json!(document(scene));
    let reply = person::ask(scene, id, args);
    assert_untouched(scene);
    reply
}

fn ask_list(scene: &mut Scene, edits: Value) -> Reply {
    let engine = &scene.app.document_state.engines[&scene.folder.join(OPEN)];
    let args = json!({"expect_revision": engine.revision(), "edits": edits});
    ask(scene, "apply_edits", args)
}

/// The channel takes a placement such as `place_text` only in a list.
fn at_a_point(scene: &mut Scene) -> Reply {
    ask(scene, "add_bus_entry", json!({"at": "30,30"}))
}

fn bus_entries(scene: &Scene) -> usize {
    let engine = &scene.app.document_state.engines[&scene.folder.join(OPEN)];
    engine.document().bus_entries.len()
}

fn list_at_a_point(scene: &mut Scene) -> Reply {
    ask_list(scene, list_by_name())
}

fn list_at_a_pin(scene: &mut Scene) -> Reply {
    let label = json!({"at": "R1.2", "text": "GND"});
    ask_list(scene, json!([{"id": "place_global_label", "args": label}]))
}

fn delete_by_id(scene: &mut Scene) -> Reply {
    ask(
        scene,
        "delete_selection",
        json!({"ids": SYMBOL.to_string()}),
    )
}

/// Its first edit names no id; the second does, and no place.
fn list_with_an_id(scene: &mut Scene) -> Reply {
    let by_name = sync_alone()[0].clone();
    let args = json!({"symbol": SYMBOL.to_string(), "direction": "to_symbol"});
    let by_id = json!({"id": "sync_sheet_entries", "args": args});
    ask_list(scene, json!([by_name, by_id]))
}

fn allow(scene: &mut Scene) {
    let _journal = person::allow(scene);
}

/// Allow, and let the reads the edit starts then land.
fn allow_and_settle(scene: &mut Scene) {
    let work = person::allow(scene);
    scene.settle(work);
}

fn assert_turned_away(scene: &Scene, reply: &Value, words: &[&str]) {
    person::assert_turned_away(reply, words);
    assert_untouched(scene);
    assert_eq!(bus_entries(scene), 0, "the bus entry was placed");
}

/// The branch changed, but no open document did.
fn switch_beside(scene: &mut Scene) {
    scene.begin_switch();
    let _probes = scene.land_switch(&["README.md"]);
}

fn refused_after_a_switch(asks: &[fn(&mut Scene) -> Reply], words: &[&str]) {
    for ask in asks {
        let mut scene = both_open_scene();
        let reply = ask(&mut scene);
        switch_beside(&mut scene);

        allow(&mut scene);

        assert_turned_away(&scene, &read(reply), words);
    }
}

/// The open sheets were read again too, so the answer of the person no longer
/// holds either. The agent is still told to read the document again.
fn refused_after_the_reload(asks: &[fn(&mut Scene) -> Reply], words: &[&str]) {
    for ask in asks {
        let mut scene = both_open_scene();
        let reply = ask(&mut scene);
        let reloads = switch(&mut scene);
        scene.settle(reloads);

        allow(&mut scene);

        assert_turned_away(&scene, &read(reply), words);
    }
}

#[test]
fn an_edit_at_a_place_is_refused_when_the_branch_changed_before_the_allow() {
    refused_after_a_switch(&[at_a_point], &READ_AGAIN);
}

#[test]
fn a_list_at_a_place_is_refused_when_the_branch_changed_before_the_allow() {
    refused_after_a_switch(&[list_at_a_point, list_at_a_pin], &READ_AGAIN);
}

#[test]
fn an_edit_at_a_place_is_refused_when_its_sheet_was_read_again_before_the_allow() {
    refused_after_the_reload(&[at_a_point], &READ_AGAIN);
}

#[test]
fn a_list_at_a_place_is_refused_when_its_sheet_was_read_again_before_the_allow() {
    refused_after_the_reload(&[list_at_a_point, list_at_a_pin], &READ_AGAIN);
}

#[test]
fn an_edit_at_a_place_is_refused_when_its_sheet_is_still_read_at_the_allow() {
    let mut scene = both_open_scene();
    let reply = at_a_point(&mut scene);
    let _reloads = switch(&mut scene);

    allow(&mut scene);

    let words = ["Nothing was changed", "is still being read again"];
    assert_turned_away(&scene, &read(reply), &words);
}

#[test]
fn an_edit_by_id_is_refused_when_the_branch_changed_before_the_allow() {
    refused_after_a_switch(&[delete_by_id, list_with_an_id], &CHOOSE_AGAIN);
}

#[test]
fn an_edit_by_id_is_refused_when_its_sheet_was_read_again_before_the_allow() {
    refused_after_the_reload(&[delete_by_id, list_with_an_id], &CHOOSE_AGAIN);
}

#[test]
fn a_list_with_an_id_runs_after_the_allow_when_the_switch_failed() {
    let mut scene = both_open_scene();
    let reply = list_with_an_id(&mut scene);
    scene.begin_switch();
    let _probes = scene.refuse_switch();

    allow_and_settle(&mut scene);

    assert_ran(&read(reply));
    assert_eq!(entries(&scene), [BEFORE]);
}

#[test]
fn a_list_that_names_no_id_and_no_place_runs_after_the_allow_on_another_branch() {
    let mut scene = both_open_scene();
    let reply = ask_list(&mut scene, sync_alone());
    switch_beside(&mut scene);

    allow_and_settle(&mut scene);

    assert_ran(&read(reply));
    assert_eq!(entries(&scene), [BEFORE]);
}

/// The switch failed and put every file back: the place still holds.
#[test]
fn an_edit_at_a_point_runs_after_the_allow_when_the_switch_failed() {
    for ask in [at_a_point, list_at_a_point] {
        let mut scene = both_open_scene();
        let reply = ask(&mut scene);
        scene.begin_switch();
        let _probes = scene.refuse_switch();

        allow_and_settle(&mut scene);

        assert_ran(&read(reply));
        assert_eq!(notes(&scene) + bus_entries(&scene), 1);
    }
}

const IMAGE: Uuid = Uuid::from_u128(0x4445_4001);

/// The open sheet with one picture on it.
fn scene_with_an_image() -> Scene {
    let dir = tempfile::tempdir().expect("a folder");
    let (at, size) = (Point::new(10.16, 10.16), (20.0, 10.0));
    let file = "assets/images/logo.png".to_string();
    let image = SchImage::new(IMAGE, at, size, file, "0".to_string());
    let mut sheet = parent(0);
    sheet.drawings.push(SchDrawing::Image(image));
    write_sheet(dir.path(), OPEN, sheet.clone());
    Scene::of(dir, &[OPEN], sheet)
}

/// Set `field` of the picture, on another branch than it was read on. The
/// reply, and whether the sheet changed.
fn set_image_after_a_switch(field: &str, value: &str) -> (Value, bool) {
    let mut scene = scene_with_an_image();
    let args = json!({"id": IMAGE.to_string(), "field": field, "value": value});
    let reply = ask_list(&mut scene, json!([{"id": "set_image", "args": args}]));
    let drawings = |scene: &Scene| {
        let engine = &scene.app.document_state.engines[&scene.folder.join(OPEN)];
        engine.document().drawings.clone()
    };
    let before = drawings(&scene);
    switch_beside(&mut scene);
    allow(&mut scene);
    (read(reply), drawings(&scene) != before)
}

/// The bounds are the place of the picture on the sheet; its opacity is none.
#[test]
fn a_picture_named_by_its_id_is_refused_when_the_branch_changed_before_the_allow() {
    let (reply, is_changed) = set_image_after_a_switch("bounds", "20.32,20.32,30,15");
    person::assert_turned_away(&reply, &READ_AGAIN);
    assert!(!is_changed, "the picture moved");

    let (reply, is_changed) = set_image_after_a_switch("opacity", "50");
    person::assert_turned_away(&reply, &CHOOSE_AGAIN);
    assert!(!is_changed, "the opacity was set");
}

type Asked = (CommandOutcome, Task<Message>);

fn place_snippet(scene: &mut Scene) -> Asked {
    let operands = ["name=divider".to_string(), "at=30,30".to_string()];
    send(scene, "place_snippet", &operands)
}

fn list_with_a_snippet(scene: &mut Scene) -> Asked {
    let place = json!({"name": "divider", "at": "30,30"});
    send_list(scene, &json!([{"id": "place_snippet", "args": place}]))
}

/// It waits for the list of the snippets, not for the person.
#[test]
fn a_snippet_is_refused_when_the_branch_changed_while_the_snippets_were_listed() {
    for place in [place_snippet, list_with_a_snippet] {
        let mut scene = both_open_scene();
        let snippets = scene.folder.join("snippets");
        std::fs::create_dir(&snippets).expect("the folder");
        write_sheet(&snippets, "divider.snxsch", closed_sheet(PARTS));
        let (asked, work) = place(&mut scene);
        let listed = brought_by(work);
        switch_beside(&mut scene);

        let left = scene.report(listed);
        let outcome = scene.outcome((asked, left), Task::none());

        assert_refused(&scene, outcome, &READ_AGAIN);
        let sheet = scene.app.document_state.engines[&scene.folder.join(OPEN)].document();
        assert!(sheet.symbols.is_empty(), "the snippet was placed");
    }
}
