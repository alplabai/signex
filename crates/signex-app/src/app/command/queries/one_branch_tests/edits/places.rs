//! An edit that names a point or a pin took it from the sheets it read
//! before. One that waited while the branch changed is refused and asks to
//! read them again; one that waited for a reload alone runs.

use iced::Task;
use serde_json::{Value, json};

use super::super::{OPEN, Scene, brought_by};
use super::{
    BEFORE, assert_done, assert_refused, assert_untouched, both_open_scene, entries, list_by_name,
    parent, parent_scene, reload, send, send_list, switch, switch_child,
};
use crate::app::Message;
use crate::app::command::CommandOutcome;

type Asked = (CommandOutcome, Task<Message>);

/// What a refusal says once the sheets were read again.
const READ_AGAIN: [&str; 3] = [
    "Nothing was changed",
    "changed with a branch switch",
    "read the document again",
];

/// The same while they are still being read.
const STILL_READ: [&str; 2] = ["Nothing was changed", "is still being read again"];

/// A second sheet symbol between the two corners.
fn place_symbol(scene: &mut Scene, start: &str) -> Asked {
    let operands = [
        format!("start={start}"),
        "end=60.96,60.96".to_string(),
        "name=Sub".to_string(),
        "file=sub.snxsch".to_string(),
    ];
    send(scene, "place_sheet_symbol", &operands)
}

fn at_a_point(scene: &mut Scene) -> Asked {
    place_symbol(scene, "40.64,40.64")
}

/// The command takes no pin here, which it would say once it ran.
fn at_a_pin(scene: &mut Scene) -> Asked {
    place_symbol(scene, "R1.2")
}

/// A list whose first edit joins the sheets and whose second names `place`.
fn list_with(id: &str, place: Value) -> Value {
    let sync = json!({"id": "sync_sheet_pins", "args": {"sheet": "Child"}});
    json!([sync, {"id": id, "args": place}])
}

fn list_at_a_point(scene: &mut Scene) -> Asked {
    send_list(scene, &list_by_name())
}

fn list_at_a_pin(scene: &mut Scene) -> Asked {
    let label = json!({"at": "R1.2", "text": "GND"});
    send_list(scene, &list_with("place_global_label", label))
}

fn list_of_points(scene: &mut Scene) -> Asked {
    let shape = json!({"kind": "polygon", "points": "10,10;20,10;20,20"});
    send_list(scene, &list_with("add_sheet_drawing", shape))
}

const SINGLE: [fn(&mut Scene) -> Asked; 2] = [at_a_point, at_a_pin];
const LISTS: [fn(&mut Scene) -> Asked; 3] = [list_at_a_point, list_at_a_pin, list_of_points];

fn symbols(scene: &Scene) -> usize {
    let engine = &scene.app.document_state.engines[&scene.folder.join(OPEN)];
    engine.document().child_sheets.len()
}

fn assert_refused_with(scene: &Scene, outcome: CommandOutcome, words: &[&str]) {
    assert_refused(scene, outcome, words);
    assert_eq!(symbols(scene), 1, "a sheet symbol was placed");
}

/// The switch landed before the edit came, and its sheets are read again.
fn refused_before_the_reload(edits: &[fn(&mut Scene) -> Asked]) {
    for make in [parent_scene, both_open_scene] {
        for edit in edits {
            let mut scene = make();
            let _reloads = switch(&mut scene);

            let asked = edit(&mut scene);

            assert!(!scene.is_waiting(), "it waits");
            let outcome = scene.outcome(asked, Task::none());
            assert_refused_with(&scene, outcome, &STILL_READ);
        }
    }
}

/// The checkout runs when the edit comes, and lands while it waits.
fn refused_when_the_switch_lands(edits: &[fn(&mut Scene) -> Asked]) {
    for edit in edits {
        let mut scene = both_open_scene();
        scene.begin_switch();
        let (asked, timer) = edit(&mut scene);
        assert!(scene.is_waiting(), "it did not wait: {asked:?}");

        // Nothing open changed, so no reload follows.
        let left = scene.land_switch(&["README.md"]);
        let outcome = scene.outcome((asked, timer), left);

        assert_refused_with(&scene, outcome, &READ_AGAIN);
    }
}

/// It read before the switch, and its sheets are read again when that lands.
fn refused_after_the_reload(edits: &[fn(&mut Scene) -> Asked]) {
    for edit in edits {
        let mut scene = parent_scene();
        let (asked, work) = edit(&mut scene);
        let read = brought_by(work);
        let reloads = switch(&mut scene);
        scene.settle(reloads);

        let left = scene.report(read);
        let outcome = scene.outcome((asked, left), Task::none());

        assert_refused_with(&scene, outcome, &READ_AGAIN);
    }
}

#[test]
fn an_edit_that_names_a_place_is_refused_before_the_reload_lands() {
    refused_before_the_reload(&SINGLE);
}

#[test]
fn an_edit_that_names_a_place_is_refused_when_the_branch_changed_while_it_waited() {
    refused_when_the_switch_lands(&SINGLE);
}

#[test]
fn an_edit_that_names_a_place_is_refused_when_the_branch_changed_while_it_read() {
    refused_after_the_reload(&SINGLE);
}

#[test]
fn a_list_that_names_a_place_is_refused_before_the_reload_lands() {
    refused_before_the_reload(&LISTS);
}

#[test]
fn a_list_that_names_a_place_is_refused_when_the_branch_changed_while_it_waited() {
    refused_when_the_switch_lands(&LISTS);
}

#[test]
fn a_list_that_names_a_place_is_refused_when_the_branch_changed_while_it_read() {
    refused_after_the_reload(&LISTS);
}

/// Only the closed sheet changed: the edited one is at the revision the
/// caller expects, but the branch is another one.
#[test]
fn a_list_that_names_a_place_is_refused_when_only_another_sheet_changed() {
    let mut scene = both_open_scene();
    let _reloads = switch_child(&mut scene);

    let asked = list_at_a_point(&mut scene);
    let outcome = scene.outcome(asked, Task::none());

    assert_refused_with(&scene, outcome, &STILL_READ);
}

#[test]
fn an_edit_that_names_a_point_waits_for_a_reload_without_a_switch_and_runs() {
    let mut scene = both_open_scene();
    let reloads = reload(&mut scene, OPEN, parent(1));

    let asked = at_a_point(&mut scene);
    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
    let outcome = scene.outcome(asked, reloads);

    assert_done(&outcome);
    assert_eq!(symbols(&scene), 2);
}

/// The switch failed and put every file back: the branch is the same.
#[test]
fn an_edit_that_names_a_point_runs_after_a_switch_that_failed() {
    for edit in [at_a_point, list_at_a_point] {
        let mut scene = both_open_scene();
        scene.begin_switch();
        let (asked, timer) = edit(&mut scene);
        assert!(scene.is_waiting(), "it did not wait: {asked:?}");
        assert_untouched(&scene);

        let left = scene.refuse_switch();
        let outcome = scene.outcome((asked, timer), left);

        assert_done(&outcome);
        assert!(entries(&scene).iter().all(|name| name == BEFORE));
    }
}

/// It joins no sheets and waits only for its picture. The sheet itself did
/// not change.
#[test]
fn an_edit_that_reads_a_picture_is_refused_when_the_branch_changed_while_it_read() {
    let mut scene = both_open_scene();
    let picture = scene.folder.join("mark.svg");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="4" height="2"/></svg>"#;
    std::fs::write(&picture, svg).expect("write the picture");
    let operands = [format!("path={}", picture.display()), "at=40,40".into()];
    let (asked, work) = send(&mut scene, "place_graphic", &operands);
    let read = brought_by(work);
    scene.begin_switch();
    let _probes = scene.land_switch(&["README.md"]);

    let left = scene.report(read);
    let outcome = scene.outcome((asked, left), Task::none());

    assert_refused_with(&scene, outcome, &READ_AGAIN);
    let sheet = scene.app.document_state.engines[&scene.folder.join(OPEN)].document();
    assert!(sheet.drawings.is_empty());
}
