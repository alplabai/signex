//! Which histories take the stamp of the request that ran (#3067), and
//! whose typing runs end around it, so that a client's edit never joins what
//! the person types.

use std::sync::Arc;

use signex_engine::{
    Command, Engine, NetClassCommand, ProjectGeneralCommand, StepMark, StepOrigin, StepProvenance,
    step_mark,
};
use signex_types::net_class::NetClass;
use signex_types::schematic::{SchematicSheet, Symbol};

use super::steps::KEYED;
use super::{Doc, World};
use crate::app::DocumentState;
use crate::app::state::document_kinds::in_reverse_order;

fn a_request() -> Arc<StepProvenance> {
    Arc::new(StepProvenance {
        command: "apply_edits".into(),
        operands: Vec::new(),
        origin: StepOrigin::Cli,
        client: None,
        rule: "ceiling-holds",
    })
}

/// How many steps took the stamp of a request that began at `mark`.
fn stamped(docs: &mut DocumentState, mark: StepMark) -> usize {
    let request = a_request();
    docs.stamp_steps_after(mark, &request);
    // Each stamped step keeps the request; the last count is this one's.
    Arc::strong_count(&request) - 1
}

#[test]
fn the_step_of_every_kind_takes_the_stamp_of_its_request() {
    for doc in KEYED {
        let mut world = World::new();
        world.show(doc);
        let before = step_mark();
        world.give_step(doc);
        let after = step_mark();
        let docs = &mut world.app.document_state;
        assert_eq!(stamped(docs, after), 0, "{doc:?}: an earlier step");
        assert_eq!(stamped(docs, before), 1, "{doc:?}");
        assert_eq!(stamped(docs, before), 0, "{doc:?}: it keeps the first");
    }
}

#[test]
fn a_board_kept_without_its_tab_takes_the_stamp_too() {
    let mut world = World::new();
    let mark = step_mark();
    world.give_step(Doc::Board);
    let _ = world.app.close_tab_parking_dirty(world.tab_of(Doc::Board));
    assert_eq!(stamped(&mut world.app.document_state, mark), 1);
}

fn describe(docs: &mut DocumentState, text: &str) {
    let project = &mut docs.projects[0];
    let history = docs.general_history.entry(project.id).or_default();
    let set = ProjectGeneralCommand::SetDescription(text.into());
    assert!(history.apply(&mut project.data, set));
}

/// The rule history is the one [`World::give_step`] steps.
#[test]
fn a_project_stamps_its_general_and_net_class_histories_too() {
    let mut world = World::new();
    let docs = &mut world.app.document_state;
    let id = docs.projects[0].id;
    let mark = step_mark();
    describe(docs, "Motor");
    assert_eq!(stamped(docs, mark), 1, "General");

    let mark = step_mark();
    let class = NetClass::named("Power");
    let classes = docs.net_class_history.entry(id).or_default();
    let add = NetClassCommand::Add { class };
    classes.apply(&mut Vec::new(), add).expect("a new class");
    assert_eq!(stamped(docs, mark), 1, "net classes");
}

fn type_field(engine: &mut Engine, symbol_id: uuid::Uuid, value: &str) {
    let edit = Command::SetSymbolField {
        symbol_id,
        key: "MPN".into(),
        value: value.into(),
    };
    engine.execute(edit).expect("it types");
}

#[test]
fn a_run_typed_in_a_sheet_ends() {
    for is_ended in [false, true] {
        let mut world = World::new();
        let path = world.path(Doc::Sheet);
        let part = uuid::Uuid::now_v7();
        let symbol = Symbol {
            uuid: part,
            ..Symbol::default()
        };
        let sheet = SchematicSheet {
            symbols: vec![symbol],
            ..SchematicSheet::default()
        };
        let docs = &mut world.app.document_state;
        docs.insert_engine(path.clone(), Engine::new(sheet).unwrap());
        type_field(docs.engines.get_mut(&path).unwrap(), part, "a");
        if is_ended {
            docs.end_typing_runs();
        }
        let engine = docs.engines.get_mut(&path).unwrap();
        type_field(engine, part, "ab");
        assert_eq!(engine.undo_position(), 1 + usize::from(is_ended));
    }
}

#[test]
fn a_run_typed_in_a_library_draft_ends() {
    let mut world = World::new();
    let (symbol, footprint) = (world.path(Doc::Symbol), world.path(Doc::Footprint));
    let docs = &mut world.app.document_state;
    let run = Some((("name", 0), 0));
    let editor = docs.symbol_editors.get_mut(&symbol).unwrap();
    editor.draft.last_edit_key = run;
    let editor = docs.footprint_editors.get_mut(&footprint).unwrap();
    editor.draft.last_edit_key = run;

    docs.end_typing_runs();

    assert!(docs.symbol_editors[&symbol].draft.last_edit_key.is_none());
    let editor = &docs.footprint_editors[&footprint];
    assert!(editor.draft.last_edit_key.is_none());
}

#[test]
fn a_run_typed_in_a_project_ends() {
    for is_ended in [false, true] {
        let mut world = World::new();
        let docs = &mut world.app.document_state;
        describe(docs, "M");
        if is_ended {
            docs.end_typing_runs();
        }
        describe(docs, "Mo");
        let project = &mut docs.projects[0];
        let history = docs.general_history.get_mut(&project.id).unwrap();
        assert!(history.undo(&mut project.data));
        let want = is_ended.then_some("M");
        assert_eq!(project.data.description.as_deref(), want);
    }
}

#[test]
fn a_request_stamps_the_same_with_the_kinds_in_reverse_order() {
    let checks: [fn(); 6] = [
        the_step_of_every_kind_takes_the_stamp_of_its_request,
        a_board_kept_without_its_tab_takes_the_stamp_too,
        a_project_stamps_its_general_and_net_class_histories_too,
        a_run_typed_in_a_sheet_ends,
        a_run_typed_in_a_library_draft_ends,
        a_run_typed_in_a_project_ends,
    ];
    for check in checks {
        in_reverse_order(check);
    }
}
