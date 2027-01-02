//! The variant commands that find a part on the sheets of the project go by
//! one state of it (#4445). A part edit is refused while that changes: its
//! designator was chosen from what the caller read before. A copy of a
//! variant names no part and waits.

use std::time::Duration;

use iced::Task;
use serde_json::{Value, json};

use super::{
    BEFORE, CLOSED, OPEN, PROJECT, Scene, bound_project, closed_sheet, person, refused, write_sheet,
};
use crate::app::Message;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;

const DUPLICATE: &str = "project_duplicate_variant";

/// Each part edit, with what it sets on a part.
const PART_EDITS: [(&str, &[&str]); 3] = [
    ("project_set_variant_fit", &["fitted=false"]),
    ("project_set_variant_alternate", &["mpn=ALT-1"]),
    (
        "project_set_variant_override",
        &["field=Value", "value=10k"],
    ),
];

/// Its folder is bound: a variant edit reads the closed sheet there.
fn variant_scene() -> Scene {
    let mut scene = Scene::new();
    let data = &mut scene.app.document_state.projects[0].data;
    data.variant_definitions = vec!["Lite".to_string()];
    bound_project(&mut scene.app, &scene.folder);
    scene
}

fn send(scene: &mut Scene, id: &str, operands: &[&str]) -> (CommandOutcome, Task<Message>) {
    let command = AppCommandId::new(id).expect("a catalog id");
    let document = format!("document={}", scene.folder.join(PROJECT).display());
    let mut all = vec![document.as_str()];
    all.extend_from_slice(operands);
    let args = CommandArgs::parse_operands(&command, &all).expect("operands parse");
    scene.app.run_operands(&command, &args)
}

/// The edit `id` of the part `designator` in `Lite`.
fn edit_part(
    scene: &mut Scene,
    (id, sets): (&str, &[&str]),
    designator: &str,
) -> (CommandOutcome, Task<Message>) {
    let part = format!("designator={designator}");
    let mut operands = vec!["variant=Lite", part.as_str()];
    operands.extend_from_slice(sets);
    send(scene, id, &operands)
}

fn duplicate(scene: &mut Scene) -> (CommandOutcome, Task<Message>) {
    send(scene, DUPLICATE, &["name=Lite", "value=Copy"])
}

fn variants(scene: &Scene) -> &[String] {
    &scene.app.document_state.projects[0]
        .data
        .variant_definitions
}

fn assert_untouched(scene: &Scene, id: &str) {
    let data = &scene.app.document_state.projects[0].data;
    assert!(data.variant_settings.is_empty(), "`{id}` set a part");
    assert_eq!(variants(scene), ["Lite"], "{id}");
}

fn assert_refused(scene: &Scene, id: &str, outcome: CommandOutcome, words: &[&str]) {
    let text = refused(id, outcome);
    for word in words {
        assert!(text.contains(word), "`{id}` does not say {word:?}: {text}");
    }
    assert_untouched(scene, id);
    assert!(scene.app.agent.readings.is_empty(), "{id}");
}

/// The part is still in memory, but the other branch has none of its name.
#[test]
fn a_part_edit_is_refused_before_the_reload_lands() {
    for edit in PART_EDITS {
        let mut scene = variant_scene();
        let _reloads = scene.switch();
        scene.assert_sheets_are_of_two_branches();

        let asked = edit_part(&mut scene, edit, BEFORE[0]);

        assert!(!scene.is_waiting(), "`{}` waits", edit.0);
        let outcome = scene.outcome(asked, Task::none());
        let words = [
            "Nothing was changed",
            "is still being read again",
            "choose from the new answer",
            OPEN,
        ];
        assert_refused(&scene, edit.0, outcome, &words);
    }
}

#[test]
fn a_variant_command_beside_a_sheet_left_behind_is_refused_by_its_name() {
    let words = ["Nothing was changed", "before the branch switch", OPEN];
    let behind = || {
        let mut scene = variant_scene();
        let reloads = scene.switch();
        std::fs::remove_file(scene.folder.join(OPEN)).expect("remove the sheet");
        scene.settle(reloads);
        scene
    };
    for edit in PART_EDITS {
        let mut scene = behind();
        let asked = edit_part(&mut scene, edit, BEFORE[0]);
        let outcome = scene.outcome(asked, Task::none());
        assert_refused(&scene, edit.0, outcome, &words);
    }
    let mut scene = behind();
    let asked = duplicate(&mut scene);
    let outcome = scene.outcome(asked, Task::none());
    assert_refused(&scene, DUPLICATE, outcome, &words);
}

#[test]
fn a_part_edit_with_no_switch_sets_the_part() {
    for edit in PART_EDITS {
        let mut scene = variant_scene();
        scene.app.agent.read_wait = Duration::ZERO;

        let asked = edit_part(&mut scene, edit, BEFORE[1]);
        let outcome = scene.outcome(asked, Task::none());

        let is_answered = matches!(outcome, CommandOutcome::Answered(_));
        assert!(is_answered, "`{}`: {outcome:?}", edit.0);
        let data = &scene.app.document_state.projects[0].data;
        assert!(!data.variant_settings.is_empty(), "{}", edit.0);
    }
}

/// The channel names a project by one of its documents.
fn person_args(scene: &Scene, sets: &[&str]) -> Value {
    let mut args = json!({
        "document": scene.folder.join(OPEN).display().to_string(),
        "variant": "Lite",
        "designator": BEFORE[1],
    });
    for set in sets {
        let (name, value) = set.split_once('=').expect("name=value");
        args[name] = json!(value);
    }
    args
}

/// The closed sheet has a part of the same name on the other branch, with
/// another value.
fn change_closed_part(scene: &mut Scene) {
    scene.begin_switch();
    let mut page = closed_sheet(BEFORE);
    page.symbols[0].value = "47k".to_string();
    write_sheet(&scene.folder, CLOSED, page);
    let _probes = scene.land_switch(&[CLOSED]);
}

#[test]
fn a_part_edit_is_refused_when_the_branch_changed_before_the_allow() {
    for (id, sets) in PART_EDITS {
        let mut scene = variant_scene();
        let args = person_args(&scene, sets);
        let reply = person::ask(&mut scene, id, args);
        change_closed_part(&mut scene);

        let work = person::allow(&mut scene);
        scene.settle(work);

        let words = ["Nothing was changed", "choose from the new answer"];
        person::assert_turned_away(&person::read(reply), &words);
        assert_untouched(&scene, id);
    }
}

#[test]
fn a_part_edit_with_no_switch_sets_the_part_after_the_allow() {
    for (id, sets) in PART_EDITS {
        let mut scene = variant_scene();
        let args = person_args(&scene, sets);
        let reply = person::ask(&mut scene, id, args);

        let work = person::allow(&mut scene);
        scene.settle(work);

        person::assert_ran(&person::read(reply));
        let data = &scene.app.document_state.projects[0].data;
        assert!(!data.variant_settings.is_empty(), "{id}");
    }
}

#[test]
fn a_copy_of_a_variant_waits_for_the_reload() {
    let mut scene = variant_scene();
    let reloads = scene.switch();

    let asked = duplicate(&mut scene);
    assert!(scene.is_waiting(), "it did not wait: {:?}", asked.0);
    assert_untouched(&scene, DUPLICATE);
    let outcome = scene.outcome(asked, reloads);

    let is_answered = matches!(outcome, CommandOutcome::Answered(_));
    assert!(is_answered, "{outcome:?}");
    assert_eq!(variants(&scene), ["Lite", "Copy"]);
    assert!(scene.app.agent.readings.is_empty());
}

#[test]
fn a_copy_of_a_variant_with_no_time_left_is_refused() {
    let mut scene = variant_scene();
    scene.app.agent.read_wait = Duration::ZERO;
    let _reloads = scene.switch();

    let asked = duplicate(&mut scene);
    let outcome = scene.outcome(asked, Task::none());

    let words = ["Nothing was changed", "is still being read again", OPEN];
    assert_refused(&scene, DUPLICATE, outcome, &words);
}
