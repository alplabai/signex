//! The provenance of a sheet's and a project's steps through undo and redo.

use std::sync::Arc;

use signex_types::schematic::{Point, SelectedItem, SelectedKind, TextNote};
use uuid::Uuid;

use super::*;
use crate::test_support::test_sheet;
use crate::{Command, Engine, ProjectGeneralCommand, ProjectGeneralHistory, TextTarget};

fn project() -> signex_types::project::ProjectData {
    serde_json::from_str(r#"{"name":"P","dir":"","schematic_root":null,"pcb_file":null}"#)
        .expect("a project")
}

fn note(id: Uuid) -> TextNote {
    TextNote {
        uuid: id,
        text: "first".to_string(),
        position: Point::new(10.0, 10.0),
        rotation: 0.0,
        font_size: 1.27,
        font_family: None,
        justify_h: Default::default(),
        justify_v: Default::default(),
        locked: false,
        format: Default::default(),
        rich: Default::default(),
    }
}

fn by(command: &str, origin: StepOrigin) -> Arc<StepProvenance> {
    Arc::new(StepProvenance {
        command: command.to_string(),
        operands: vec![("document".to_string(), "sheet".to_string())],
        origin,
        client: None,
        rule: "ceiling-holds",
    })
}

/// Run `command` as a request from `origin` would: mark, run, stamp.
fn run(engine: &mut Engine, command: Command, by: &Arc<StepProvenance>) {
    let mark = step_mark();
    assert!(engine.execute(command).unwrap().changed);
    assert_eq!(engine.stamp_steps_after(mark, by), 1);
}

fn listed(engine: &Engine, since: u64) -> Vec<(Option<String>, Option<StepOrigin>)> {
    engine
        .applied_steps_since(since)
        .into_iter()
        .map(|step| {
            let p = step.provenance;
            (
                p.as_ref().map(|p| p.command.clone()),
                p.as_ref().map(|p| p.origin),
            )
        })
        .collect()
}

fn three_origins() -> (Engine, Uuid) {
    let id = Uuid::now_v7();
    let mut engine = Engine::new(test_sheet()).unwrap();
    let text = TextTarget::TextNote(id);
    run(
        &mut engine,
        Command::PlaceTextNote {
            text_note: note(id),
        },
        &by("place_text", StepOrigin::Window),
    );
    run(
        &mut engine,
        Command::UpdateText {
            target: text,
            value: "second".to_string(),
        },
        &by("set_text", StepOrigin::Cli),
    );
    run(
        &mut engine,
        Command::DeleteSelection {
            items: vec![SelectedItem::new(id, SelectedKind::TextNote)],
        },
        &by("delete", StepOrigin::Socket),
    );
    (engine, id)
}

#[test]
fn steps_from_each_origin_are_listed_with_their_objects() {
    let (engine, id) = three_origins();
    let steps = engine.applied_steps_since(0);
    let note = ObjectRef::new("text_note", id.to_string());
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0].changes.added, vec![note.clone()]);
    assert_eq!(steps[1].changes.changed, vec![note.clone()]);
    assert_eq!(steps[2].changes.removed, vec![note]);
    let origins: Vec<_> = steps
        .iter()
        .map(|s| s.provenance.as_ref().unwrap().origin)
        .collect();
    assert_eq!(
        origins,
        [StepOrigin::Window, StepOrigin::Cli, StepOrigin::Socket]
    );
    assert_eq!(
        steps[2].revision,
        engine.revision(),
        "the last step left now"
    );
    assert_eq!(
        steps[1].provenance.as_ref().unwrap().operands,
        [("document".to_string(), "sheet".to_string())]
    );
}

#[test]
fn since_a_revision_lists_only_the_later_steps() {
    let (engine, _) = three_origins();
    let all = engine.applied_steps_since(0);
    let later = engine.applied_steps_since(all[0].revision);
    assert_eq!(later.len(), 2);
    assert_eq!(later, all[1..]);
    assert!(engine.applied_steps_since(engine.revision()).is_empty());
}

#[test]
fn undo_and_redo_keep_the_list_consistent() {
    let (mut engine, _) = three_origins();
    let before = engine.applied_steps_since(0);
    engine.undo().unwrap();
    assert_eq!(
        listed(&engine, 0),
        [
            (Some("place_text".into()), Some(StepOrigin::Window)),
            (Some("set_text".into()), Some(StepOrigin::Cli)),
        ]
    );
    // The undone step's object is no longer reported as removed.
    assert_eq!(engine.applied_steps_since(0), before[..2]);
    engine.redo().unwrap();
    let after = engine.applied_steps_since(0);
    assert_eq!(after.len(), 3);
    assert_eq!(
        after[2].provenance, before[2].provenance,
        "the redo keeps it"
    );
    assert_eq!(after[2].changes, before[2].changes);
    assert_eq!(after[2].revision, engine.revision(), "applied again now");
    // A redo is not a new step: a request that only redoes stamps nothing.
    let mark = step_mark();
    engine.undo().unwrap();
    engine.redo().unwrap();
    assert_eq!(
        engine.stamp_steps_after(mark, &by("redo", StepOrigin::Cli)),
        0
    );
    assert_eq!(listed(&engine, 0)[2].0.as_deref(), Some("delete"));
}

#[test]
fn a_new_step_after_an_undo_drops_the_undone_one() {
    let (mut engine, _) = three_origins();
    engine.undo().unwrap();
    run(
        &mut engine,
        Command::PlaceTextNote {
            text_note: note(Uuid::now_v7()),
        },
        &by("place_text", StepOrigin::Socket),
    );
    let commands: Vec<_> = listed(&engine, 0).into_iter().map(|(c, _)| c).collect();
    assert_eq!(
        commands,
        [
            Some("place_text".into()),
            Some("set_text".into()),
            Some("place_text".into())
        ]
    );
}

#[test]
fn a_step_no_request_made_has_no_provenance() {
    let mut engine = Engine::new(test_sheet()).unwrap();
    engine
        .execute(Command::PlaceTextNote {
            text_note: note(Uuid::now_v7()),
        })
        .unwrap();
    let steps = engine.applied_steps_since(0);
    assert_eq!(steps.len(), 1);
    assert!(steps[0].provenance.is_none());
    assert_eq!(steps[0].changes.added.len(), 1);
}

#[test]
fn a_stamp_never_replaces_one_already_given() {
    let mut engine = Engine::new(test_sheet()).unwrap();
    let mark = step_mark();
    run(
        &mut engine,
        Command::PlaceTextNote {
            text_note: note(Uuid::now_v7()),
        },
        &by("inner", StepOrigin::Socket),
    );
    // The outer request stamps after the inner one: it does not take over.
    assert_eq!(
        engine.stamp_steps_after(mark, &by("outer", StepOrigin::Window)),
        0
    );
    assert_eq!(listed(&engine, 0)[0].0.as_deref(), Some("inner"));
}

#[test]
fn project_steps_carry_their_provenance_through_undo_and_redo() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let start = history.revision();
    let mark = step_mark();
    assert!(history.apply(
        &mut data,
        ProjectGeneralCommand::SetParameter {
            name: "rev".into(),
            value: "A".into(),
        }
    ));
    history.close_run();
    assert_eq!(
        history.stamp_steps_after(mark, &by("set_param", StepOrigin::Cli)),
        1
    );
    let mark = step_mark();
    assert!(history.apply(&mut data, ProjectGeneralCommand::SetDescription("d".into())));
    assert_eq!(
        history.stamp_steps_after(mark, &by("set_desc", StepOrigin::Socket)),
        1
    );

    let steps = history.applied_steps_since(&data, start);
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0].changes.added, [ObjectRef::new("parameter", "rev")]);
    assert_eq!(
        steps[1].changes.changed,
        [ObjectRef::new("setting", "description")]
    );
    assert_eq!(steps[1].revision, history.revision());

    assert!(history.undo(&mut data));
    let after_undo = history.applied_steps_since(&data, 0);
    assert_eq!(after_undo, steps[..1]);
    assert!(history.redo(&mut data));
    let redone = history.applied_steps_since(&data, 0);
    assert_eq!(redone.len(), 2);
    assert_eq!(redone[1].provenance, steps[1].provenance);
    assert_eq!(redone[1].changes, steps[1].changes);
    assert_eq!(redone[1].revision, history.revision());
}

#[test]
fn a_typing_run_keeps_one_step_that_moves_with_the_settings() {
    let mut data = project();
    let mut history = ProjectGeneralHistory::default();
    let mark = step_mark();
    history.apply(&mut data, ProjectGeneralCommand::SetDescription("a".into()));
    history.apply(
        &mut data,
        ProjectGeneralCommand::SetDescription("ab".into()),
    );
    history.stamp_steps_after(mark, &by("set_desc", StepOrigin::Window));
    let steps = history.applied_steps_since(&data, 0);
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].revision, history.revision());
}

/// #4074: the sheets around each step that touched an object of the
/// netlist; the text note steps are left out.
#[test]
fn the_sheets_around_a_net_step_are_read_and_a_note_step_is_left_out() {
    let (mut engine, _) = three_origins();
    assert!(engine.net_steps_since(0).is_empty(), "notes only");
    let wire = signex_types::schematic::Wire {
        uuid: Uuid::now_v7(),
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
        ..Default::default()
    };
    run(
        &mut engine,
        Command::PlaceWireSegment { wire: wire.clone() },
        &by("place_wire", StepOrigin::Cli),
    );
    let steps = engine.net_steps_since(0);
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].revision, engine.revision());
    let has_wire = |sheet: &signex_types::schematic::SchematicSheet| {
        sheet.wires.iter().any(|w| w.uuid == wire.uuid)
    };
    assert!(!has_wire(&steps[0].before), "the sheet before the step");
    assert!(has_wire(&steps[0].after), "the sheet after it");
    assert!(engine.net_steps_since(engine.revision()).is_empty());
}
