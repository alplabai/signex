//! #4059: `place_junction` on a point that already has a junction runs
//! without a change and names the junction, so an edit list keeps its other
//! items. Its other refusals stay.

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;

use super::queries::tests::{app_with_grid, path};
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::keymap::AppCommandId;
use crate::test_scope::OwnLines;

const FILE: &str = "a.snxsch";

fn run(app: &mut Signex, name: &str, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new(name).expect("a valid id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

/// The fixture sheet on a 1 mm grid; its junction sits at 10,0.
fn app() -> Signex {
    app_with_grid(&[(FILE, 100)], 1.0)
}

fn the_junction(app: &Signex) -> uuid::Uuid {
    let sheet = app.document_state.engines[&path(FILE)].document();
    assert_eq!(sheet.junctions.len(), 1, "the fixture has one junction");
    sheet.junctions[0].uuid
}

/// What a no-change run must leave alone: the revision, the undo position,
/// the dirty flag and every object on the sheet.
fn state(app: &Signex) -> (u64, usize, bool, String) {
    let engine = &app.document_state.engines[&path(FILE)];
    (
        engine.revision(),
        engine.undo_position(),
        app.document_state.is_document_dirty(&path(FILE)),
        serde_json::to_string(engine.document()).expect("the sheet serializes"),
    )
}

fn apply(app: &mut Signex, edits: Value) -> CommandOutcome {
    let revision = app.document_state.engines[&path(FILE)].revision();
    run(
        app,
        "apply_edits",
        &[
            format!("document={}", path(FILE).display()),
            format!("expect_revision={revision}"),
            format!("edits={edits}"),
        ],
    )
}

#[test]
fn a_junction_on_an_existing_junction_runs_and_changes_nothing() {
    let caught = OwnLines::begin();
    let mut app = app();
    let id = the_junction(&app);
    let before = state(&app);
    let outcome = run(&mut app, "place_junction", &["at=10,0".to_string()]);
    assert_eq!(outcome, CommandOutcome::Ran);
    assert_eq!(state(&app), before, "no junction, undo step or dirty flag");
    assert_eq!(the_junction(&app), id, "still the one junction");
    let id_text = id.to_string();
    assert!(
        caught
            .lines()
            .iter()
            .any(|entry| entry.message.contains(&id_text)
                && entry.message.contains("nothing was added")),
        "the answer names junction {id_text}"
    );
}

#[test]
fn an_edit_list_with_an_existing_junction_applies_its_other_items() {
    let mut app = app();
    let id = the_junction(&app);
    let undo_before = app.document_state.engines[&path(FILE)].undo_position();
    let wires_before = app.document_state.engines[&path(FILE)]
        .document()
        .wires
        .len();
    let outcome = apply(
        &mut app,
        json!([
            {"id": "place_wire", "args": {"start": [60, 80], "end": [64, 80], "allow_open": true}},
            {"id": "place_junction", "args": {"at": [10, 0]}},
            {"id": "place_wire", "args": {"start": [60, 90], "end": [64, 90], "allow_open": true}},
        ]),
    );
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "the list ran: {outcome:?}"
    );
    let engine = &app.document_state.engines[&path(FILE)];
    assert_eq!(engine.document().wires.len(), wires_before + 2);
    assert_eq!(the_junction(&app), id, "no second junction");
    assert_eq!(
        app.document_state.engines[&path(FILE)].undo_position(),
        undo_before + 1,
        "the list is one undo step"
    );
}

#[test]
fn a_junction_off_the_grid_still_refuses_the_list() {
    let mut app = app();
    let before = state(&app);
    let outcome = apply(
        &mut app,
        json!([
            {"id": "place_wire", "args": {"start": [60, 80], "end": [64, 80], "allow_open": true}},
            {"id": "place_junction", "args": {"at": [10.3, 0]}},
        ]),
    );
    match outcome {
        CommandOutcome::Disabled { reason } => {
            assert!(
                reason.render_en_us().contains("grid"),
                "{}",
                reason.render_en_us()
            );
        }
        other => panic!("not refused: {other:?}"),
    }
    assert_eq!(state(&app), before, "nothing of the list stays");
}
