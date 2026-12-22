//! Two adjacent junctions B and C of [A, B, C, D], deleted by a command
//! client and each taken back by its own `revert`, come back in their order
//! whichever goes back first: as two edits of one call (`edits`), and as two
//! calls (`allow_older=true`).

use serde_json::{Value, json};

use super::queries::tests::{app_with_grid, path};
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::handlers::editing_commands::net_color_driver as fixture;
use crate::keymap::AppCommandId;

const SHEET: &str = "a.snxsch";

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

fn document() -> String {
    format!("document={}", path(SHEET).display())
}

/// The sheet with junctions A, B, C and D placed by the person, in that
/// order, and their ids.
fn scene() -> (Signex, [uuid::Uuid; 4]) {
    let mut app = app_with_grid(&[(SHEET, 100)], 1.0);
    app.ui_state.snap_enabled = false;
    fixture::activate(&mut app, &path(SHEET));
    for x in [20, 30, 40, 50] {
        let at = format!("at={x},{x}");
        assert_eq!(run(&mut app, "place_junction", &[at]), CommandOutcome::Ran);
    }
    let id = |x: f64| {
        let sheet = app.document_state.engines[&path(SHEET)].document();
        (sheet.junctions.iter())
            .find(|j| j.position.x == x && j.position.y == x)
            .expect("the junction")
            .uuid
    };
    let ids = [id(20.0), id(30.0), id(40.0), id(50.0)];
    assert_eq!(placed(&app, &ids), ids, "placed in order");
    (app, ids)
}

/// Those of `ids` on the sheet, in the sheet's order.
fn placed(app: &Signex, ids: &[uuid::Uuid]) -> Vec<uuid::Uuid> {
    let sheet = app.document_state.engines[&path(SHEET)].document();
    (sheet.junctions.iter())
        .map(|j| j.uuid)
        .filter(|id| ids.contains(id))
        .collect()
}

fn delete(id: uuid::Uuid) -> Value {
    json!({"id": "delete_selection", "args": {"ids": [id.to_string()]}})
}

/// `apply_edits` with `edits` on the sheet; the group it answered.
fn apply(app: &mut Signex, edits: Value) -> u64 {
    let revision = app.document_state.engines[&path(SHEET)].revision();
    let operands = [
        document(),
        format!("expect_revision={revision}"),
        format!("edits={edits}"),
    ];
    let answer = answered(run(app, "apply_edits", &operands));
    answer["group"].as_u64().expect("a group")
}

/// Take back the edit `index` of the call `group`.
fn revert_edit(app: &mut Signex, group: u64, index: usize) {
    let operands = [
        document(),
        format!("group={group}"),
        format!("edits={}", json!([format!("{group}.{index}")])),
    ];
    answered(run(app, "revert", &operands));
}

/// Take back the call `group`, a later step on top.
fn revert_older(app: &mut Signex, group: u64) {
    let operands = [
        document(),
        format!("group={group}"),
        "allow_older=true".to_string(),
    ];
    let answer = answered(run(app, "revert", &operands));
    assert!(answer["step"].as_u64().is_some(), "a new step: {answer}");
}

/// One call deletes B, then C; each edit is reverted on its own, in `order`.
fn edits_reverted_in(order: [usize; 2]) {
    let (mut app, [a, b, c, d]) = scene();
    let group = apply(&mut app, json!([delete(b), delete(c)]));
    assert_eq!(placed(&app, &[a, b, c, d]), [a, d]);
    for index in order {
        revert_edit(&mut app, group, index);
    }
    assert_eq!(placed(&app, &[a, b, c, d]), [a, b, c, d], "{order:?}");
}

#[test]
fn adjacent_deletions_of_one_call_reverted_earlier_first_keep_their_order() {
    edits_reverted_in([0, 1]);
}

#[test]
fn adjacent_deletions_of_one_call_reverted_later_first_keep_their_order() {
    edits_reverted_in([1, 0]);
}

/// One call deletes B, the next C, and the person places a junction after
/// them, so each goes back with `allow_older=true`, in `order` (0 for B's
/// call).
fn calls_reverted_in(order: [usize; 2]) {
    let (mut app, [a, b, c, d]) = scene();
    let calls = [
        apply(&mut app, json!([delete(b)])),
        apply(&mut app, json!([delete(c)])),
    ];
    let at = "at=60,60".to_string();
    assert_eq!(run(&mut app, "place_junction", &[at]), CommandOutcome::Ran);
    assert_eq!(placed(&app, &[a, b, c, d]), [a, d]);
    for index in order {
        revert_older(&mut app, calls[index]);
    }
    assert_eq!(placed(&app, &[a, b, c, d]), [a, b, c, d], "{order:?}");
}

#[test]
fn adjacent_deletions_reverted_with_allow_older_earlier_first_keep_their_order() {
    calls_reverted_in([0, 1]);
}

#[test]
fn adjacent_deletions_reverted_with_allow_older_later_first_keep_their_order() {
    calls_reverted_in([1, 0]);
}
