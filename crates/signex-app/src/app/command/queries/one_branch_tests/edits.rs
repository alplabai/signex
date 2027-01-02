//! An edit of an agent that joins the sheets of a project does so in one
//! state of it (#4445). One that names no item by its id waits as an export
//! does. One that names an item by its id is refused instead: the id was read
//! before, and on the other branch it can stand for something else.

use std::time::Duration;

use iced::Task;
use serde_json::{Value, json};
use signex_types::object_id::UuidV7Ids;
use signex_types::reuse::ReuseKind;
use signex_types::schematic::{ChildSheet, Label, LabelType, Point, SchematicSheet, Wire};
use uuid::Uuid;

use super::{CLOSED, OPEN, PROJECT, Scene, brought_by, refused, write_sheet};
use crate::app::Message;
use crate::app::agent::Origin;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;
use crate::keymap::permission::AgentPermissionMode;
use crate::paste_prefs::PasteDesignators;

mod allowed;
mod places;

/// The sheet symbol for the closed sheet, on either branch.
const SYMBOL: Uuid = Uuid::from_u128(0x4445_3001);

/// The port of the child on the branch left and on the other one.
const BEFORE: &str = "SDA";
const AFTER: &str = "SCL";

/// The parent with one sheet symbol. `wires` tells the branches apart.
fn parent(wires: usize) -> SchematicSheet {
    let corners = (Point::new(100.0, 100.0), Point::new(120.0, 120.0));
    let symbol =
        signex_engine::child_sheet_from_corners(corners.0, corners.1, "Child", &mut UuidV7Ids);
    let wire = |row: usize| Wire {
        uuid: Uuid::now_v7(),
        start: Point::new(0.0, 10.0 * row as f64),
        end: Point::new(10.0, 10.0 * row as f64),
        ..Wire::default()
    };
    SchematicSheet {
        uuid: Uuid::from_u128(0xa4445),
        paper_size: "A4".into(),
        grid_mm: 1.0,
        wires: (0..wires).map(wire).collect(),
        child_sheets: vec![ChildSheet {
            uuid: SYMBOL,
            filename: CLOSED.into(),
            ..symbol.expect("big enough")
        }],
        ..SchematicSheet::default()
    }
}

fn child(port: &str) -> SchematicSheet {
    let at = Point::new(0.0, 0.0);
    SchematicSheet {
        uuid: Uuid::from_u128(0xb4445),
        paper_size: "A4".into(),
        labels: vec![Label::new(port, at, LabelType::Hierarchical)],
        ..SchematicSheet::default()
    }
}

fn parent_scene() -> Scene {
    let dir = tempfile::tempdir().expect("a folder");
    write_sheet(dir.path(), OPEN, parent(0));
    write_sheet(dir.path(), CLOSED, child(BEFORE));
    Scene::of(dir, &[OPEN], parent(0))
}

/// [`parent_scene`] with the child open too: no edit reads a sheet file.
fn both_open_scene() -> Scene {
    let mut scene = parent_scene();
    let path = scene.folder.join(CLOSED);
    assert!(scene.app.open_or_focus_sheet_path(path));
    scene
}

/// The switch landed. The task holds the reloads of the open sheets.
fn switch(scene: &mut Scene) -> Task<Message> {
    scene.begin_switch();
    write_sheet(&scene.folder, OPEN, parent(1));
    write_sheet(&scene.folder, CLOSED, child(AFTER));
    scene.land_switch(&[OPEN, CLOSED])
}

/// [`switch`] to a branch that has another child only.
fn switch_child(scene: &mut Scene) -> Task<Message> {
    scene.begin_switch();
    write_sheet(&scene.folder, CLOSED, child(AFTER));
    scene.land_switch(&[CLOSED])
}

/// The open sheet `name` changed on disk with no branch switch, and is read
/// again. The task holds that read.
fn reload(scene: &mut Scene, name: &str, sheet: SchematicSheet) -> Task<Message> {
    write_sheet(&scene.folder, name, sheet);
    let path = scene.folder.join(name);
    scene.app.start_disk_reload(path)
}

/// The names of the entries on the sheet symbol.
fn entries(scene: &Scene) -> Vec<String> {
    let engine = &scene.app.document_state.engines[&scene.folder.join(OPEN)];
    let pins = engine.document().child_sheets[0].pins.iter();
    pins.map(|pin| pin.name.clone()).collect()
}

fn wires(scene: &Scene) -> usize {
    let engine = &scene.app.document_state.engines[&scene.folder.join(OPEN)];
    engine.document().wires.len()
}

fn notes(scene: &Scene) -> usize {
    let engine = &scene.app.document_state.engines[&scene.folder.join(OPEN)];
    engine.document().text_notes.len()
}

fn assert_untouched(scene: &Scene) {
    assert!(entries(scene).is_empty(), "{:?}", entries(scene));
    assert_eq!(notes(scene), 0, "an edit of the list stayed");
}

fn call(scene: &Scene, id: &str, operands: &[String]) -> (AppCommandId, CommandArgs) {
    let command = AppCommandId::new(id).expect("a catalog id");
    let document = format!("document={}", scene.folder.join(OPEN).display());
    let mut all = vec![document.as_str()];
    all.extend(operands.iter().map(String::as_str));
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    (command, args)
}

fn send(scene: &mut Scene, id: &str, operands: &[String]) -> (CommandOutcome, Task<Message>) {
    let (command, args) = call(scene, id, operands);
    scene.app.run_operands(&command, &args)
}

/// Take the entries of the sheet symbol from its sheet, the symbol by name.
fn sync_by_name(scene: &mut Scene) -> (CommandOutcome, Task<Message>) {
    send(scene, "sync_sheet_pins", &["sheet=Child".to_string()])
}

/// The same with the symbol by its id.
fn sync_by_id(scene: &mut Scene) -> (CommandOutcome, Task<Message>) {
    let operands = [format!("symbol={SYMBOL}"), "direction=to_symbol".into()];
    send(scene, "sync_sheet_entries", &operands)
}

/// `edits` as one list on the parent as it is now.
fn send_list(scene: &mut Scene, edits: &Value) -> (CommandOutcome, Task<Message>) {
    let engine = &scene.app.document_state.engines[&scene.folder.join(OPEN)];
    let revision = format!("expect_revision={}", engine.revision());
    send(scene, "apply_edits", &[revision, format!("edits={edits}")])
}

/// A list of the one edit that joins the sheets.
fn sync_alone() -> Value {
    json!([{"id": "sync_sheet_pins", "args": {"sheet": "Child"}}])
}

/// A list whose first edit names a point and whose second joins the sheets.
fn list(sync: Value) -> Value {
    let note = json!({"id": "place_text", "args": {"at": "30,30", "text": "note"}});
    json!([note, sync])
}

fn list_by_name() -> Value {
    list(json!({"id": "sync_sheet_pins", "args": {"sheet": "Child"}}))
}

fn list_by_id() -> Value {
    let args = json!({"symbol": SYMBOL.to_string(), "direction": "to_symbol"});
    list(json!({"id": "sync_sheet_entries", "args": args}))
}

fn assert_done(outcome: &CommandOutcome) {
    let is_done = matches!(outcome, CommandOutcome::Answered(_) | CommandOutcome::Ran);
    assert!(is_done, "{outcome:?}");
}

fn assert_refused(scene: &Scene, outcome: CommandOutcome, words: &[&str]) {
    let text = refused("the edit", outcome);
    for word in words {
        assert!(text.contains(word), "it does not say {word:?}: {text}");
    }
    assert_untouched(scene);
    assert!(scene.app.agent.readings.is_empty());
}

const STILL_READ: [&str; 3] = [
    "Nothing was changed",
    "is still being read again",
    "choose from the new answer",
];

#[test]
fn an_edit_that_names_no_id_waits_for_the_reload_and_takes_the_new_branch() {
    for make in [parent_scene, both_open_scene] {
        let mut scene = make();
        let reloads = switch(&mut scene);

        let asked = sync_by_name(&mut scene);
        assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
        assert_untouched(&scene);
        let outcome = scene.outcome(asked, reloads);

        assert_done(&outcome);
        assert_eq!(entries(&scene), [AFTER]);
        assert_eq!(wires(&scene), 1, "the parent is of the new branch");
        assert!(scene.app.agent.readings.is_empty());
    }
}

#[test]
fn an_edit_that_names_an_id_is_refused_before_the_reload_lands() {
    for make in [parent_scene, both_open_scene] {
        let mut scene = make();
        let _reloads = switch(&mut scene);

        let asked = sync_by_id(&mut scene);

        assert!(!scene.is_waiting(), "it waits");
        let outcome = scene.outcome(asked, Task::none());
        assert_refused(&scene, outcome, &STILL_READ);
    }
}

#[test]
fn an_edit_that_names_no_id_reads_again_when_its_project_changed_meanwhile() {
    let mut scene = parent_scene();
    let (asked, work) = sync_by_name(&mut scene);
    let read = brought_by(work);
    let reloads = switch(&mut scene);

    let left = scene.report(read);

    assert!(scene.is_waiting(), "it went on with what it had read");
    assert_untouched(&scene);
    let outcome = scene.outcome((asked, left), reloads);
    assert_done(&outcome);
    assert_eq!(entries(&scene), [AFTER]);
    assert_eq!(wires(&scene), 1);
}

#[test]
fn an_edit_that_names_an_id_is_refused_when_its_project_changed_while_it_read() {
    let mut scene = parent_scene();
    let (asked, work) = sync_by_id(&mut scene);
    let read = brought_by(work);
    let reloads = switch(&mut scene);

    let left = scene.report(read);
    let outcome = scene.outcome((asked, left), Task::none());

    assert_refused(&scene, outcome, &STILL_READ);
    scene.settle(reloads);
    assert_untouched(&scene);
}

/// The reload of the parent landed as well: nothing is changing any more, but
/// the id was chosen before.
#[test]
fn an_edit_that_names_an_id_is_refused_after_the_reload_of_what_it_read() {
    let mut scene = parent_scene();
    let (asked, work) = sync_by_id(&mut scene);
    let read = brought_by(work);
    let reloads = switch(&mut scene);
    scene.settle(reloads);

    let left = scene.report(read);
    let outcome = scene.outcome((asked, left), Task::none());

    let words = ["Nothing was changed", "was read before a branch switch"];
    assert_refused(&scene, outcome, &words);
}

#[test]
fn an_edit_beside_a_sheet_left_behind_is_refused_by_its_name() {
    for sync in [sync_by_name, sync_by_id] {
        let mut scene = parent_scene();
        let reloads = switch(&mut scene);
        std::fs::remove_file(scene.folder.join(OPEN)).expect("remove the sheet");
        scene.settle(reloads);

        let asked = sync(&mut scene);
        let outcome = scene.outcome(asked, Task::none());

        let words = ["Nothing was changed", "before the branch switch", OPEN];
        assert_refused(&scene, outcome, &words);
    }
}

#[test]
fn an_edit_with_no_time_left_is_refused_by_the_name_of_the_document() {
    let mut scene = parent_scene();
    scene.app.agent.read_wait = Duration::ZERO;
    let _reloads = switch(&mut scene);

    let asked = sync_by_name(&mut scene);
    let outcome = scene.outcome(asked, Task::none());

    let words = ["Nothing was changed", "is still being read again", OPEN];
    assert_refused(&scene, outcome, &words);
}

/// With no time to wait, an edit that waited would be refused.
#[test]
fn with_no_switch_no_edit_waits() {
    for make in [parent_scene, both_open_scene] {
        for sync in [sync_by_name, sync_by_id] {
            let mut scene = make();
            scene.app.agent.read_wait = Duration::ZERO;

            let asked = sync(&mut scene);
            assert!(!scene.is_waiting());
            let outcome = scene.outcome(asked, Task::none());

            assert_done(&outcome);
            assert_eq!(entries(&scene), [BEFORE]);
        }
    }
}

/// An edit that looks at its own sheet only is not held up.
#[test]
fn an_edit_that_joins_no_sheets_goes_through_while_another_sheet_is_read_again() {
    let mut scene = both_open_scene();
    let _reloads = switch_child(&mut scene);

    let note = ["at=30,30".to_string(), "text=note".to_string()];
    let asked = send(&mut scene, "place_text", &note);

    assert!(!scene.is_waiting());
    let outcome = scene.outcome(asked, Task::none());
    assert_done(&outcome);
    assert_eq!(notes(&scene), 1);
}

/// The parent is as the caller read it, so the revision it expects holds.
#[test]
fn a_list_that_names_no_id_and_no_place_waits_and_takes_the_new_branch() {
    let mut scene = both_open_scene();
    let reloads = switch_child(&mut scene);

    let asked = send_list(&mut scene, &sync_alone());
    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
    assert_untouched(&scene);
    let outcome = scene.outcome(asked, reloads);

    assert_done(&outcome);
    assert_eq!(entries(&scene), [AFTER]);
}

/// The child is read again without a branch switch, so the point still holds.
#[test]
fn a_list_that_names_no_id_waits_and_is_applied_whole() {
    let mut scene = both_open_scene();
    let reloads = reload(&mut scene, CLOSED, child(AFTER));

    let asked = send_list(&mut scene, &list_by_name());
    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
    assert_untouched(&scene);
    let outcome = scene.outcome(asked, reloads);

    assert_done(&outcome);
    assert_eq!(entries(&scene), [AFTER]);
    assert_eq!(notes(&scene), 1);
}

#[test]
fn a_list_that_waited_is_refused_when_its_sheet_left_the_expected_revision() {
    for make in [parent_scene, both_open_scene] {
        let mut scene = make();
        let reloads = switch(&mut scene);

        let asked = send_list(&mut scene, &sync_alone());
        assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
        let outcome = scene.outcome(asked, reloads);

        assert_eq!(wires(&scene), 1, "the parent is of the new branch");
        let words = ["changed since revision", "Nothing was applied"];
        assert_refused(&scene, outcome, &words);
    }
}

#[test]
fn a_list_that_waited_is_one_undo_step() {
    let mut scene = both_open_scene();
    let reloads = reload(&mut scene, CLOSED, child(AFTER));
    let sheet = scene.folder.join(OPEN);
    let position = |scene: &Scene| scene.app.document_state.engines[&sheet].undo_position();
    let before = position(&scene);

    let asked = send_list(&mut scene, &list_by_name());
    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
    let outcome = scene.outcome(asked, reloads);

    assert_done(&outcome);
    assert_eq!((entries(&scene).len(), notes(&scene)), (1, 1));
    assert_eq!(position(&scene), before + 1, "one step, not two");
    assert!(scene.app.open_or_focus_sheet_path(sheet.clone()));
    assert!(scene.app.apply_engine_undo(false));
    assert_untouched(&scene);
}

/// The snippet is read at once: with its numbers kept, no edit of the list is
/// known to join sheets. The check of the port then finds the sheets of two
/// states.
#[test]
fn a_list_that_reads_a_snippet_is_refused_when_a_check_joins_the_sheets() {
    let mut scene = both_open_scene();
    scene.app.document_state.settings.paste_designators = PasteDesignators::Keep;
    let file = ReuseKind::Snippet.entry_path(&scene.folder, "note");
    let folder = file.parent().expect("a folder").to_path_buf();
    let name = file.file_name().expect("a name").to_string_lossy();
    std::fs::create_dir_all(&folder).expect("the folder of the snippets");
    let one_wire = SchematicSheet {
        child_sheets: Vec::new(),
        ..parent(1)
    };
    write_sheet(&folder, &name, one_wire);
    let _reloads = switch_child(&mut scene);

    let edits = json!([
        {"id": "place_snippet", "args": {"name": "note", "at": "40,40"}},
        {"id": "place_global_label", "args": {"at": "60,60", "text": "GND"}},
    ]);
    let (asked, mut left) = send_list(&mut scene, &edits);
    assert!(matches!(asked, CommandOutcome::Deferred { .. }));
    for step in ["the snippets are listed", "the snippet is read"] {
        left = scene.step(left);
        assert!(!scene.is_waiting(), "it waits once {step}");
    }
    let outcome = scene.outcome((asked, left), Task::none());

    let words = ["Nothing was changed", "is still being read again", CLOSED];
    assert_refused(&scene, outcome, &words);
    let sheet = scene.app.document_state.engines[&scene.folder.join(OPEN)].document();
    assert!(sheet.wires.is_empty() && sheet.labels.is_empty());
}

#[test]
fn a_list_with_an_edit_that_names_an_id_changes_nothing() {
    for make in [parent_scene, both_open_scene] {
        let mut scene = make();
        let _reloads = switch(&mut scene);

        let asked = send_list(&mut scene, &list_by_id());

        assert!(!scene.is_waiting(), "it waits");
        let outcome = scene.outcome(asked, Task::none());
        assert_refused(&scene, outcome, &STILL_READ);
    }
}

#[test]
fn an_edit_that_waited_is_turned_away_when_its_agent_may_no_longer_make_it() {
    let mut scene = parent_scene();
    let modes = &mut scene.app.agent.permission.project_modes;
    modes.insert(scene.folder.join(PROJECT), AgentPermissionMode::AutoEdit);
    let reloads = switch(&mut scene);
    let (command, args) = call(&scene, "sync_sheet_pins", &["sheet=Child".to_string()]);
    let origin = Origin::agent(Some(4445));
    let asked = (scene.app).with_origin(origin, |app| app.run_operands(&command, &args));
    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
    scene.app.document_state.admission.forget_membership();

    let outcome = scene.outcome(asked, reloads);

    assert_refused(&scene, outcome, &["no-ceiling"]);
}
