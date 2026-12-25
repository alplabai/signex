//! #4132: each edit of one `apply_edits` call is a sub-step of its one undo
//! step. The answer lists each edit's objects under a step id, and `revert`
//! takes chosen edits back as a new step, refusing by name when a later edit
//! of the call uses what they made. The scene is the issue's: place U3, L2
//! and C7, then wire L2 to C7.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::schematic::SchematicSheet;

use super::part_operand_tests::{Library, library};
use super::project_name_tests::project_app;
use super::queries::tests::{app_with, path};
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::keymap::AppCommandId;

fn run(app: &mut Signex, name: &str, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new(name).expect("a valid id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn apply(app: &mut Signex, path: &Path, edits: Value) -> CommandOutcome {
    let revision = app.document_state.engines[path].revision();
    let operands = [
        format!("document={}", path.display()),
        format!("expect_revision={revision}"),
        format!("edits={edits}"),
    ];
    run(app, "apply_edits", &operands)
}

/// Every object id on `sheet`.
fn ids_on(sheet: &SchematicSheet) -> BTreeSet<String> {
    let ids = (sheet.symbols.iter().map(|o| o.uuid))
        .chain(sheet.wires.iter().map(|o| o.uuid))
        .chain(sheet.junctions.iter().map(|o| o.uuid))
        .chain(sheet.labels.iter().map(|o| o.uuid))
        .chain(sheet.no_connects.iter().map(|o| o.uuid))
        .chain(sheet.child_sheets.iter().map(|o| o.uuid))
        .chain(sheet.buses.iter().map(|o| o.uuid))
        .chain(sheet.bus_entries.iter().map(|o| o.uuid));
    ids.map(|id| id.to_string()).collect()
}

fn strings(list: &Value) -> Vec<String> {
    (list.as_array().expect("a list").iter())
        .map(|item| item.as_str().expect("a text").to_string())
        .collect()
}

/// The issue's call on the top sheet of a project, and what it answered.
struct Scene {
    _dir: tempfile::TempDir,
    _lib: Library,
    app: Signex,
    path: PathBuf,
    /// The sheet's objects before the call.
    before: BTreeSet<String>,
    answer: Value,
    group: u64,
}

fn part(lib: &Library, designator: &str, x: f64) -> Value {
    json!({"id": "place_component", "args": {
        "library": lib.id.to_string(), "part": "SNX-TWO",
        "at": format!("{x},101.6"), "designator": designator}})
}

/// U3 alone; L2 and C7 with a wire from L2's pin 1 to C7's pin 1.
fn scene() -> Scene {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let lib = library();
    app.library.open_library(lib.snxlib.clone()).expect("mount");
    let path = app
        .document_state
        .edit_path()
        .expect("a sheet")
        .to_path_buf();
    let before = ids_on(app.document_state.engines[&path].document());
    let edits = json!([
        part(&lib, "U3", 25.4),
        part(&lib, "L2", 50.8),
        part(&lib, "C7", 76.2),
        {"id": "place_wire", "args": {"start": "50.8,101.6", "end": "76.2,101.6", "allow_open": true}},
    ]);
    let answer = answered(apply(&mut app, &path, edits));
    let group = answer["group"].as_u64().expect("a group");
    Scene {
        _dir: dir,
        _lib: lib,
        app,
        path,
        before,
        answer,
        group,
    }
}

impl Scene {
    fn step_id(&self, index: usize) -> String {
        let id = &self.answer["edit_steps"][index]["step_id"];
        id.as_str().expect("a step id").to_string()
    }

    fn ids(&self) -> BTreeSet<String> {
        ids_on(self.app.document_state.engines[&self.path].document())
    }

    fn designators(&self) -> BTreeSet<String> {
        let sheet = self.app.document_state.engines[&self.path].document();
        (sheet.symbols.iter())
            .map(|symbol| symbol.reference.clone())
            .filter(|name| ["U3", "L2", "C7"].contains(&name.as_str()))
            .collect()
    }

    fn wires(&self) -> usize {
        self.app.document_state.engines[&self.path]
            .document()
            .wires
            .len()
    }

    fn revert(&mut self, group: &str, ids: &[String], extra: &[&str]) -> CommandOutcome {
        let mut operands = vec![
            format!("document={}", self.path.display()),
            format!("group={group}"),
            format!("edits={}", json!(ids)),
        ];
        operands.extend(extra.iter().map(|text| (*text).to_string()));
        run(&mut self.app, "revert", &operands)
    }

    /// Take back the edits `indexes` of the scene's call.
    fn revert_edits(&mut self, indexes: &[usize], extra: &[&str]) -> CommandOutcome {
        let ids: Vec<String> = indexes.iter().map(|i| self.step_id(*i)).collect();
        let group = self.group.to_string();
        self.revert(&group, &ids, extra)
    }

    fn code(&self) -> Option<&'static str> {
        self.app.document_state.agent_edits.refusal_code
    }

    fn undo_position(&self) -> usize {
        self.app.document_state.engines[&self.path].undo_position()
    }
}

fn names(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(|name| (*name).to_string()).collect()
}

#[test]
fn each_edit_answers_its_step_id_and_objects() {
    let s = scene();
    let steps = s.answer["edit_steps"].as_array().expect("edit_steps");
    assert_eq!(steps.len(), 4, "{}", s.answer);
    assert_eq!(s.answer["edits"], 4, "`edits` stays the count");
    for (index, step) in steps.iter().enumerate() {
        assert_eq!(step["index"], index);
        assert_eq!(step["step_id"], format!("{}.{index}", s.group));
    }
    let sheet = s.app.document_state.engines[&s.path].document();
    let u3 = (sheet.symbols.iter())
        .find(|symbol| symbol.reference == "U3")
        .expect("U3");
    assert!(strings(&steps[0]["added"]).contains(&u3.uuid.to_string()));
    let wire = (sheet.wires.iter())
        .map(|wire| wire.uuid.to_string())
        .find(|id| !s.before.contains(id))
        .expect("the new wire");
    assert!(strings(&steps[3]["added"]).contains(&wire), "{}", s.answer);
    assert_eq!(s.answer["results"][0]["designator"], "U3");
}

#[test]
fn every_added_uuid_exists_after_the_call_and_is_gone_after_its_edits_revert() {
    let mut s = scene();
    let now = s.ids();
    let made: BTreeSet<String> = now.difference(&s.before).cloned().collect();
    let steps = s.answer["edit_steps"]
        .as_array()
        .expect("edit_steps")
        .clone();
    let listed: BTreeSet<String> = steps
        .iter()
        .flat_map(|step| strings(&step["added"]))
        .collect();
    assert_eq!(listed, made, "the edits list every object the call made");
    let first = strings(&steps[0]["added"]);
    assert!(!first.is_empty());
    answered(s.revert_edits(&[0], &[]));
    let after = s.ids();
    for id in &first {
        assert!(!after.contains(id), "{id} is gone");
    }
    for id in made.iter().filter(|id| !first.contains(id)) {
        assert!(after.contains(id), "{id} stays");
    }
}

#[test]
fn reverting_the_unwired_parts_edit_keeps_the_other_parts_and_the_wire() {
    let mut s = scene();
    let wires = s.wires();
    let position = s.undo_position();
    let answer = answered(s.revert_edits(&[0], &[]));
    assert_eq!(answer["reverted"], json!([s.step_id(0)]), "{answer}");
    assert_eq!(answer["group"], s.group);
    assert!(answer["step"].as_u64().is_some(), "a new step: {answer}");
    assert_eq!(s.designators(), names(&["L2", "C7"]));
    assert_eq!(s.wires(), wires, "the wire stays");
    assert_eq!(
        s.undo_position(),
        position + 1,
        "one new step; the call's stays"
    );
}

#[test]
fn reverting_a_wired_parts_edit_is_refused_naming_the_wire_edit() {
    let mut s = scene();
    let (revision, position) = (
        s.app.document_state.engines[&s.path].revision(),
        s.undo_position(),
    );
    let reason = refusal(s.revert_edits(&[1], &[]));
    assert_eq!(
        reason,
        format!(
            "Edit {} made or changed objects that later edits in this group use: {}. Revert those edits too, or pass with_dependents.",
            s.step_id(1),
            s.step_id(3)
        )
    );
    assert_eq!(s.code(), Some("edit_has_dependents"));
    assert_eq!(s.designators(), names(&["U3", "L2", "C7"]));
    assert_eq!(s.app.document_state.engines[&s.path].revision(), revision);
    assert_eq!(s.undo_position(), position);
}

/// Review of #4148: a wire drawn from a junction an earlier edit placed uses
/// it, so taking the junction back alone is refused and nothing changes. A
/// wire from operands may not run over a lone junction (#2199, "Wire
/// intent"), so the wire starts on it; the run-over order is pinned in
/// `signex_engine::sub_steps_tests`.
#[test]
fn reverting_a_junction_a_later_wire_starts_on_is_refused_naming_the_wire() {
    let mut s = scene();
    let edits = json!([
        {"id": "place_junction", "args": {"at": "25.4,25.4"}},
        {"id": "place_wire", "args": {"start": "25.4,25.4", "end": "38.1,25.4", "allow_open": true}},
    ]);
    let path = s.path.clone();
    let group = answered(apply(&mut s.app, &path, edits))["group"]
        .as_u64()
        .expect("a group");
    let sheet = |s: &Scene| {
        let held = s.app.document_state.engines[&s.path].document();
        serde_json::to_value(held).expect("the sheet encodes")
    };
    let revision = |s: &Scene| s.app.document_state.engines[&s.path].revision();
    let (before, at, position) = (sheet(&s), revision(&s), s.undo_position());
    let reason = refusal(s.revert(&group.to_string(), &[format!("{group}.0")], &[]));
    assert_eq!(
        reason,
        format!(
            "Edit {group}.0 made or changed objects that later edits in this group use: {group}.1. Revert those edits too, or pass with_dependents."
        )
    );
    assert_eq!(s.code(), Some("edit_has_dependents"));
    assert_eq!(sheet(&s), before, "nothing changed");
    assert_eq!(revision(&s), at);
    assert_eq!(s.undo_position(), position);
}

#[test]
fn with_dependents_reverts_the_wire_edit_too_and_lists_both() {
    let mut s = scene();
    let wired = strings(&s.answer["edit_steps"][3]["added"]);
    let answer = answered(s.revert_edits(&[1], &["with_dependents=true"]));
    assert_eq!(answer["reverted"], json!([s.step_id(1), s.step_id(3)]));
    assert_eq!(s.designators(), names(&["U3", "C7"]));
    let now = s.ids();
    assert!(
        wired.iter().all(|id| !now.contains(id)),
        "the wire went with L2"
    );
}

#[test]
fn a_whole_group_revert_takes_back_every_edit_as_today() {
    let mut s = scene();
    let operands = [
        format!("document={}", s.path.display()),
        format!("group={}", s.group),
    ];
    let answer = answered(run(&mut s.app, "revert", &operands));
    assert_eq!(answer["reverted"], true, "{answer}");
    assert!(answer.get("step").is_none(), "{answer}");
    assert_eq!(s.ids(), s.before);
}

#[test]
fn a_refused_call_rolls_back_every_edit_and_lists_no_edits() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let lib = library();
    app.library.open_library(lib.snxlib.clone()).expect("mount");
    let path = app
        .document_state
        .edit_path()
        .expect("a sheet")
        .to_path_buf();
    let before = ids_on(app.document_state.engines[&path].document());
    // The third part takes a designator the first one has.
    let edits = json!([
        part(&lib, "U3", 25.4),
        part(&lib, "L2", 50.8),
        part(&lib, "U3", 76.2)
    ]);
    let reason = refusal(apply(&mut app, &path, edits));
    assert!(reason.contains("Nothing was applied"), "{reason}");
    assert_eq!(ids_on(app.document_state.engines[&path].document()), before);
    assert!(app.document_state.agent_edits.sub_steps.is_empty());
}

#[test]
fn an_unknown_step_id_is_refused_by_name() {
    let mut s = scene();
    let group = s.group.to_string();
    let unknown = format!("{}.9", s.group);
    let reason = refusal(s.revert(&group, std::slice::from_ref(&unknown), &[]));
    assert!(reason.contains(&unknown), "{reason}");
    assert_eq!(s.code(), Some("unknown_edit"));
    assert_eq!(s.designators(), names(&["U3", "L2", "C7"]));
}

#[test]
fn an_edit_listed_twice_is_refused_by_name() {
    let mut s = scene();
    let reason = refusal(s.revert_edits(&[0, 0], &[]));
    assert!(reason.contains(&s.step_id(0)), "{reason}");
    assert_eq!(s.code(), Some("edit_listed_twice"));
}

#[test]
fn an_edit_already_reverted_is_refused_by_name() {
    let mut s = scene();
    answered(s.revert_edits(&[0], &[]));
    let reason = refusal(s.revert_edits(&[0], &[]));
    assert!(reason.contains(&s.step_id(0)), "{reason}");
    assert_eq!(s.code(), Some("edit_already_reverted"));
}

#[test]
fn edits_with_a_list_of_groups_is_refused_by_name() {
    let mut s = scene();
    let groups = json!([s.group, s.group + 1]).to_string();
    let ids = [s.step_id(0)];
    refusal(s.revert(&groups, &ids, &["allow_older=true"]));
    assert_eq!(s.code(), Some("edits_need_a_group"));
}

#[test]
fn a_later_step_touching_a_reverted_edits_object_blocks_it_as_today() {
    let mut s = scene();
    let u3 = strings(&s.answer["edit_steps"][0]["added"]);
    let later = answered(apply(
        &mut s.app,
        &s.path.clone(),
        json!([{"id": "delete_selection", "args": {"ids": u3}}]),
    ));
    let later = later["group"].as_u64().expect("a group");
    let reason = refusal(s.revert_edits(&[0], &[]));
    assert!(reason.contains("a later step sits on top"), "{reason}");
    assert!(reason.contains(&format!("group {later}")), "{reason}");
    assert_eq!(s.code(), None, "a refusal without a name carries no code");
    // An edit the later step does not touch is still taken back.
    answered(s.revert_edits(&[2], &["with_dependents=true"]));
}

#[test]
fn an_edit_that_pulls_in_another_sheet_lists_that_sheets_objects() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    let path = app
        .document_state
        .edit_path()
        .expect("a sheet")
        .to_path_buf();
    let edits = json!([
        {"id": "place_sheet_entry", "args": {"sheet": "U", "at": "0,65", "name": "VIN"}},
        {"id": "sync_sheet_entries", "args": {"symbol": "U", "direction": "to_sheet"}},
    ]);
    let answer = answered(apply(&mut app, &path, edits));
    let sheets = answer["edit_steps"][1]["sheets"]
        .as_array()
        .unwrap_or_else(|| panic!("the sync lists the child: {answer}"));
    let child = (sheets.iter())
        .find(|sheet| sheet["document"] == "child.snxsch")
        .expect("the child sheet");
    let added = strings(&child["added"]);
    assert!(!added.is_empty(), "{answer}");
    let child_path = PathBuf::from(child["path"].as_str().expect("a path"));
    let held = ids_on(app.document_state.engines[&child_path].document());
    for id in &added {
        assert!(held.contains(id), "{id} is on the child");
    }
}

#[test]
fn the_persons_undo_after_a_partial_revert_brings_the_edits_back() {
    let mut s = scene();
    answered(s.revert_edits(&[0], &[]));
    assert_eq!(s.designators(), names(&["L2", "C7"]));
    assert!(s.app.apply_engine_undo(false));
    assert_eq!(s.designators(), names(&["U3", "L2", "C7"]));
}

/// A removed object comes back where it stood: taking back the middle edit
/// leaves the sheet as the other two edits alone leave it, byte for byte.
#[test]
fn reverting_the_middle_edit_saves_the_same_bytes_as_never_making_it() {
    let sheet = path("a.snxsch");
    let start = || {
        let mut app = app_with(&[("a.snxsch", 100)]);
        app.ui_state.snap_enabled = false;
        app
    };
    let mut app = start();
    let doc = app.document_state.engines[&sheet].document();
    let (note, child) = (doc.text_notes[0].uuid, doc.child_sheets[0].uuid);
    // Not the last wire: put back at the end, it would change the order.
    let wire = doc.wires[1].uuid;
    assert!(doc.wires.len() > 2, "a wire after the removed one");
    let move_to = |id: uuid::Uuid, at: &str| json!({"id": "set_object_position", "args": {"id": id.to_string(), "at": at}});
    let first = move_to(note, "5.08,40.64");
    let last = move_to(child, "63.5,50.8");
    let removal = json!({"id": "delete_selection", "args": {"ids": [wire.to_string()]}});
    let edits = json!([first.clone(), removal, last.clone()]);
    let answer = answered(apply(&mut app, &sheet, edits));
    let group = answer["group"].as_u64().expect("a group");
    let middle = answer["edit_steps"][1]["step_id"].clone();
    let operands = [
        format!("document={}", sheet.display()),
        format!("group={group}"),
        format!("edits={}", json!([middle])),
    ];
    answered(run(&mut app, "revert", &operands));

    let mut never = start();
    answered(apply(&mut never, &sheet, json!([first, last])));
    let saved = |app: &Signex| {
        let engine = &app.document_state.engines[&sheet];
        engine.serialize().expect("the sheet encodes")
    };
    assert_eq!(saved(&app), saved(&never));
}

/// A second call on the scene's sheet: a junction apart from the rest, then
/// `setting`, an edit that changes only the sheet's settings. Its group.
fn junction_then(s: &mut Scene, setting: Value) -> u64 {
    let edits = json!([
        {"id": "place_junction", "args": {"at": "25.4,25.4"}},
        setting,
    ]);
    let path = s.path.clone();
    let answer = answered(apply(&mut s.app, &path, edits));
    answer["group"].as_u64().expect("a group")
}

/// A partial revert cannot put settings back: an edit that changed them is
/// refused by name, alone or listed with another, and the sheet is kept.
fn settings_edit_is_refused(setting: Value) {
    let mut s = scene();
    let group = junction_then(&mut s, setting);
    let sheet = |s: &Scene| {
        let held = s.app.document_state.engines[&s.path].document();
        serde_json::to_value(held).expect("the sheet encodes")
    };
    let (before, position) = (sheet(&s), s.undo_position());
    let id = |index: usize| format!("{group}.{index}");
    for ids in [vec![id(1)], vec![id(0), id(1)]] {
        let reason = refusal(s.revert(&group.to_string(), &ids, &[]));
        assert!(reason.contains("settings"), "{reason}");
        assert!(reason.contains("nothing was changed"), "{reason}");
        assert_eq!(s.code(), Some("edit_changed_sheet_settings"));
        assert_eq!(sheet(&s), before, "nothing changed");
        assert_eq!(s.undo_position(), position);
    }
    // The object edit alone is still taken back.
    let answer = answered(s.revert(&group.to_string(), &[id(0)], &[]));
    assert_eq!(answer["reverted"], json!([id(0)]), "{answer}");
}

#[test]
fn reverting_a_net_colour_edit_is_refused_by_name() {
    settings_edit_is_refused(
        json!({"id": "color_net", "args": {"at": "63.5,101.6", "color": "#336699"}}),
    );
}

#[test]
fn reverting_a_sheet_variable_edit_is_refused_by_name() {
    settings_edit_is_refused(
        json!({"id": "set_sheet_variable", "args": {"name": "REV", "value": "B"}}),
    );
}

/// Ruling B: the partial revert is a later step on the call's objects, so a
/// whole-group revert after it is refused naming it.
#[test]
fn a_whole_group_revert_after_a_partial_one_is_refused_naming_it() {
    let mut s = scene();
    let partial = answered(s.revert_edits(&[0], &[]));
    let step = partial["step"].as_u64().expect("the partial revert's step");
    let operands = [
        format!("document={}", s.path.display()),
        format!("group={}", s.group),
        "allow_older=true".to_string(),
    ];
    let reason = refusal(run(&mut s.app, "revert", &operands));
    assert!(reason.contains(&format!("group {step}")), "{reason}");
    assert_eq!(s.designators(), names(&["L2", "C7"]), "nothing changed");
}
