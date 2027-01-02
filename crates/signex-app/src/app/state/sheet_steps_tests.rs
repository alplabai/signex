//! Which step of a sheet's one timeline is next: a typed value, a net-class
//! pick that is still its project's newest class edit, or an edit.

use std::path::{Path, PathBuf};

use signex_engine::{ClassPickMarker, Command, NetClassCommand};
use signex_types::net_class::NetClass;
use signex_types::schematic::{FillType, Point, SchDrawing, SchematicSheet};

use super::typed_value_was_the_step;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::state::DocumentState;

fn sheet_path() -> PathBuf {
    PathBuf::from("/w/p/a.snxsch")
}

fn docs() -> DocumentState {
    let mut docs = app_workspace("/w/p", &["a.snxsch"]).document_state;
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    open_with(&mut docs, &sheet_path(), sheet);
    docs
}

/// Add the class `name` to the project and put the pick on the sheet.
fn pick(docs: &mut DocumentState, name: &str) {
    let project = &mut docs.projects[0];
    let id = project.id;
    let history = docs.net_class_history.entry(id).or_default();
    let add = NetClassCommand::Add {
        class: NetClass::named(name),
    };
    (history.apply(&mut project.data.net_classes, add)).expect("a new class");
    let step = history.top_undo_id().expect("its step");
    let engine = docs.engines.get_mut(&sheet_path()).expect("open");
    engine.record_class_pick(ClassPickMarker {
        project: id.raw(),
        step,
    });
}

fn edit(docs: &mut DocumentState, path: &Path) {
    let command = Command::SetTitleBlockField {
        key: "drawn_by".into(),
        value: "X".into(),
    };
    let engine = docs.engines.get_mut(path).expect("open");
    assert!(engine.execute(command).expect("edited").changed);
}

fn classes(docs: &DocumentState) -> usize {
    docs.projects[0].data.net_classes.len()
}

#[test]
fn only_an_undo_is_done_when_a_typed_value_goes_back() {
    assert!(typed_value_was_the_step(true, true));
    assert!(!typed_value_was_the_step(true, false));
    assert!(!typed_value_was_the_step(false, true), "a redo goes on");
}

#[test]
fn a_live_pick_is_stepped_through_its_projects_class_table() {
    let (mut docs, path) = (docs(), sheet_path());
    let project = docs.projects[0].id;
    let before = classes(&docs);
    pick(&mut docs, "Power");
    assert_eq!(docs.project_of_next_pick(&path, true), Some(project));
    assert_eq!(docs.project_of_next_pick(&path, false), None);

    assert!(docs.step_net_class_pick(&path, true));
    assert_eq!(classes(&docs), before, "undone");
    assert!(!docs.sheet_has_step(&path, true));
    assert!(docs.sheet_has_step(&path, false));
    assert!(docs.step_net_class_pick(&path, false));
    assert_eq!(classes(&docs), before + 1, "brought back");
}

#[test]
fn an_edit_on_top_comes_before_the_pick_under_it() {
    let (mut docs, path) = (docs(), sheet_path());
    pick(&mut docs, "Power");
    edit(&mut docs, &path);
    let held = classes(&docs);

    assert_eq!(docs.project_of_next_pick(&path, true), None);
    assert!(!docs.step_net_class_pick(&path, true), "the edit is next");
    assert_eq!(classes(&docs), held);
    assert!(docs.sheet_has_step(&path, true));
}

/// Another class edit made elsewhere is now the project's newest.
#[test]
fn a_pick_its_projects_history_moved_past_is_no_step() {
    let (mut docs, path) = (docs(), sheet_path());
    pick(&mut docs, "Power");
    let project = &mut docs.projects[0];
    let history = docs.net_class_history.entry(project.id).or_default();
    let add = NetClassCommand::Add {
        class: NetClass::named("Signal"),
    };
    (history.apply(&mut project.data.net_classes, add)).expect("a new class");
    let held = classes(&docs);

    assert!(!docs.sheet_has_step(&path, true));
    assert_eq!(docs.project_of_next_pick(&path, true), None);
    assert!(!docs.step_net_class_pick(&path, true));
    assert_eq!(classes(&docs), held, "the table stays");
    assert!(!docs.sheet_has_step(&path, false), "it left the timeline");
}

#[test]
fn a_value_being_typed_is_the_next_undo_and_ends_the_redo() {
    let (mut docs, path) = (docs(), sheet_path());
    let engine = docs.engines.get_mut(&path).expect("open");
    let rect = |right: f64| SchDrawing::Rect {
        uuid: uuid::Uuid::from_u128(7),
        start: Point::new(0.0, 0.0),
        end: Point::new(right, 10.0),
        width: 0.2,
        fill: FillType::None,
        stroke_color: None,
        locked: false,
    };
    let place = Command::PlaceSchDrawing {
        drawing: rect(10.0),
    };
    engine.execute(place).expect("placed");
    let command = Command::SetTitleBlockField {
        key: "drawn_by".into(),
        value: "Y".into(),
    };
    engine.execute(command).expect("edited");
    engine.undo().expect("undone");
    assert!(docs.sheet_has_step(&path, false), "a step to redo");

    let engine = docs.engines.get_mut(&path).expect("open");
    let _ = engine.preview_drawing(rect(20.0)).expect("previewed");
    assert!(docs.sheet_has_step(&path, true));
    assert!(!docs.sheet_has_step(&path, false));
}
