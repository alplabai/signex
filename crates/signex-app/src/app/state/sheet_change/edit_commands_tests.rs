//! The core half of a handler's commands on its own (#2704): one undo step or
//! nothing, and what the run hands back. The projected behaviour is pinned by
//! `command/placed_run_order_tests.rs` and `command/placed_move_tests.rs`.

use std::collections::HashMap;

use signex_engine::{Command, Engine, EngineError};
use signex_i18n_ids::ids;
use signex_types::schematic::{NoConnect, Point, SelectedItem, SelectedKind};

use super::edit_commands::{OneCommand, engine_notices_of};
use super::step::StepLanding;
use crate::app::Signex;
use crate::app::command::placed_move_tests::blocked_resistor;
use crate::app::command::queries::tests::{app_with, path};
use crate::app::core::event::{CoreEvent, NoticeBody};
use crate::app::core::mutation_outcome::MutationOutcome;
use crate::app::edit_tail_seam_tests::messages::{crossing_sheet, kept_move};
use crate::app::handlers::editing_commands::net_color_driver as fixture;

const FILE: &str = "a.snxsch";
const REFUSED: OneCommand = OneCommand::Alone(ids::NOTICE_EDIT_COMMAND_EXECUTION_FAILED);

fn place(x: f64) -> Command {
    Command::PlaceNoConnect {
        no_connect: NoConnect {
            uuid: uuid::Uuid::now_v7(),
            position: Point::new(x, 40.0),
        },
    }
}

fn engine(app: &Signex) -> &Engine {
    &app.document_state.engines[&path(FILE)]
}

fn no_connects(app: &Signex) -> usize {
    engine(app).document().no_connects.len()
}

fn is_dirty(app: &Signex) -> bool {
    app.document_state.is_document_dirty(&path(FILE))
}

fn undo(app: &mut Signex) {
    let engine = (app.document_state.engines.get_mut(&path(FILE))).expect("open");
    assert!(engine.undo().expect("it undoes").is_some());
}

#[test]
fn several_commands_are_one_undo_step() {
    let mut app = app_with(&[(FILE, 100)]);

    let run = (app.document_state).run_edit_commands(
        &path(FILE),
        vec![place(10.0), place(20.0), place(30.0)],
        REFUSED,
    );

    assert_eq!(run.outcome, MutationOutcome::Changed);
    assert_eq!(run.refusal, None);
    assert_eq!(run.events.len(), 1, "one change: {:?}", run.events);
    assert_eq!(no_connects(&app), 3);
    assert!(is_dirty(&app));
    undo(&mut app);
    assert_eq!(no_connects(&app), 0);
    assert!(!engine(&app).can_undo());
}

/// The commands before and after the refused one leave nothing behind.
#[test]
fn a_refused_command_takes_the_whole_list_back() {
    let (sheet, _part) = blocked_resistor();
    let wire_id = sheet.wires[0].uuid;
    let mut app = app_with(&[]);
    fixture::add_sheet_with(&mut app, &path(FILE), sheet);
    app.document_state.mark_document_clean(&path(FILE));
    let content =
        |app: &Signex| serde_json::to_value(engine(app).document()).expect("a sheet serialises");
    let before = content(&app);
    let bad = Command::SetWireWidth {
        wire_id,
        width_mm: -1.0,
    };

    let run = (app.document_state).run_edit_commands(
        &path(FILE),
        vec![place(10.0), bad, place(20.0)],
        REFUSED,
    );

    assert_eq!(run.outcome, MutationOutcome::Failed);
    let why = EngineError::InvalidWireWidth(-1.0).to_string();
    assert_eq!(run.refusal, Some(why));
    assert!(matches!(run.events[..], [CoreEvent::Notice(_)]));
    assert_eq!(content(&app), before);
    assert!(!engine(&app).can_undo() && !is_dirty(&app));
}

/// Inside a transaction the run answers its notices and the engine keeps
/// them: they are said once, by the step that lands.
#[test]
fn a_run_inside_a_transaction_answers_its_notices_and_the_landing_says_them() {
    let (doc, part) = crossing_sheet("TP1");
    let mut app = app_with(&[]);
    fixture::add_sheet_with(&mut app, &path(FILE), doc);
    let sheets = [path(FILE)];
    app.document_state.begin_sheets(&sheets).expect("it begins");

    let first = (app.document_state).run_edit_commands(&path(FILE), vec![kept_move(part)], REFUSED);
    let second = (app.document_state).run_edit_commands(&path(FILE), vec![place(10.0)], REFUSED);

    assert!(!first.notices.is_empty());
    let said = |event: &CoreEvent| matches!(event, CoreEvent::Notice(_));
    assert!(!first.events.iter().any(said), "{:?}", first.events);
    assert!(second.notices.is_empty(), "only its own notices");
    let landed = (app.document_state)
        .land_step(StepLanding {
            sheets: &sheets,
            owed: HashMap::new(),
            says_notices: true,
        })
        .expect("it lands");
    assert_eq!(engine_notices_of(&landed.events), first.notices);
}

/// Outside one, the notices answered are the ones the events say.
#[test]
fn a_run_on_its_own_says_the_notices_it_answers() {
    let (doc, part) = crossing_sheet("TP1");
    let mut app = app_with(&[]);
    fixture::add_sheet_with(&mut app, &path(FILE), doc);

    let run = (app.document_state).run_edit_commands(&path(FILE), vec![kept_move(part)], REFUSED);

    assert!(!run.notices.is_empty());
    assert_eq!(engine_notices_of(&run.events), run.notices);
}

/// A locked part is passed over and named, and the rest of the list lands. A
/// list of one that moves only the locked part is refused, or skips it when
/// the caller says the list is a batch.
#[test]
fn a_locked_part_is_skipped_in_a_batch_and_refused_alone() {
    let (mut sheet, part) = blocked_resistor();
    sheet.symbols[0].locked = true;
    let mut app = app_with(&[]);
    fixture::add_sheet_with(&mut app, &path(FILE), sheet);
    let moved = Command::MoveSelection {
        items: vec![SelectedItem::new(part, SelectedKind::Symbol)],
        dx: 0.0,
        dy: 10.0,
        keep_wires: false,
        wiring: signex_types::corner::DragWiringMode::Auto,
    };
    let at = engine(&app).document().symbols[0].position;

    let run = (app.document_state).run_edit_commands(
        &path(FILE),
        vec![moved.clone(), place(10.0)],
        REFUSED,
    );

    assert_eq!(run.outcome, MutationOutcome::Changed);
    let [CoreEvent::Notice(skipped), CoreEvent::DocumentChanged(_)] = &run.events[..] else {
        panic!("a skip line, then the change: {:?}", run.events);
    };
    assert!(matches!(skipped.body, NoticeBody::Text(_)));
    assert_eq!(engine(&app).document().symbols[0].position, at);
    assert_eq!(no_connects(&app), 1);

    let steps = engine(&app).undo_position();
    let batch =
        (app.document_state).run_edit_commands(&path(FILE), vec![moved.clone()], OneCommand::Batch);
    assert_eq!(batch.outcome, MutationOutcome::Unchanged);
    assert_eq!(batch.refusal, None);
    assert!(
        matches!(&batch.events[..], [CoreEvent::Notice(_)]),
        "the skip line alone: {:?}",
        batch.events
    );
    assert_eq!(engine(&app).undo_position(), steps);

    let alone = (app.document_state).run_edit_commands(&path(FILE), vec![moved], REFUSED);
    assert_eq!(alone.outcome, MutationOutcome::Failed);
    let refusal = alone.refusal.expect("a reason");
    assert!(refusal.contains("R1 is locked"), "{refusal}");
}

/// The sheet is the caller's to name: the one in view takes no part.
#[test]
fn commands_land_on_the_sheet_named_and_not_on_the_one_in_view() {
    let mut app = app_with(&[(FILE, 100), ("in-view.snxsch", 101)]);
    let in_view = path("in-view.snxsch");
    let revision = app.document_state.engines[&in_view].revision();

    let run = (app.document_state).run_edit_commands(&path(FILE), vec![place(10.0)], REFUSED);

    assert_eq!(run.outcome, MutationOutcome::Changed);
    assert_eq!(no_connects(&app), 1);
    assert!(is_dirty(&app) && engine(&app).can_undo());
    let docs = &app.document_state;
    assert_eq!(docs.engines[&in_view].revision(), revision);
    assert!(!docs.is_document_dirty(&in_view));
}

/// Maintenance at load: one command lands with no undo step. A list and a
/// sheet with a history are refused, because either would leave or break one.
#[test]
fn an_unrecorded_run_leaves_no_undo_step_and_is_one_command() {
    let one = OneCommand::Unrecorded(ids::NOTICE_EDIT_COMMAND_FAILED);
    let mut app = app_with(&[(FILE, 100)]);

    let list =
        (app.document_state).run_edit_commands(&path(FILE), vec![place(10.0), place(20.0)], one);
    assert_eq!(list.outcome, MutationOutcome::Failed);
    assert_eq!(no_connects(&app), 0);

    let run = (app.document_state).run_edit_commands(&path(FILE), vec![place(10.0)], one);
    assert_eq!(run.outcome, MutationOutcome::Changed);
    assert_eq!(no_connects(&app), 1);
    assert!(is_dirty(&app) && !engine(&app).can_undo());

    let edit = (app.document_state).run_edit_commands(&path(FILE), vec![place(20.0)], REFUSED);
    assert_eq!(edit.outcome, MutationOutcome::Changed);
    let late = (app.document_state).run_edit_commands(&path(FILE), vec![place(30.0)], one);
    assert_eq!(late.outcome, MutationOutcome::Failed);
    assert_eq!(no_connects(&app), 2);
}

#[test]
fn an_empty_list_changes_nothing_and_a_read_only_sheet_takes_none() {
    let mut app = app_with(&[(FILE, 100)]);
    let run = app
        .document_state
        .run_edit_commands(&path(FILE), Vec::new(), REFUSED);
    assert_eq!(run.outcome, MutationOutcome::Unchanged);
    assert!(run.events.is_empty() && !engine(&app).can_undo());

    let mut sheet = engine(&app).document().clone();
    sheet.unknown.newer_minor_source = Some("snxsch/9.9".into());
    let held = Engine::new(sheet).expect("engine");
    app.document_state.engines.insert(path(FILE), held);
    for commands in [vec![place(10.0)], vec![place(10.0), place(20.0)]] {
        let run = app
            .document_state
            .run_edit_commands(&path(FILE), commands, REFUSED);
        assert_eq!(run.outcome, MutationOutcome::Failed);
        assert!(run.refusal.expect("a reason").contains("read-only"));
        assert_eq!(no_connects(&app), 0);
    }
}
