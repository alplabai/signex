//! #3918: `revert` takes a change and its dependents in one call, as one new
//! undo step that leaves an unrelated later step in place; a list that
//! leaves out a dependent is refused naming the blocking step.

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;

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

fn app() -> Signex {
    let mut app = app_with_grid(&[(SHEET, 100), ("b.snxsch", 101)], 1.0);
    app.ui_state.snap_enabled = false;
    fixture::activate(&mut app, &path(SHEET));
    app
}

/// `apply_edits` on the sheet at its revision; the group it answered.
fn agent_step(app: &mut Signex, edits: Value) -> u64 {
    let revision = app.document_state.engines[&path(SHEET)].revision();
    let outcome = run(
        app,
        "apply_edits",
        &[
            format!("document={}", path(SHEET).display()),
            format!("expect_revision={revision}"),
            format!("edits={edits}"),
        ],
    );
    match outcome {
        CommandOutcome::Answered(answer) => answer["group"].as_u64().expect("a group"),
        other => panic!("apply_edits was not answered: {other:?}"),
    }
}

fn revert(app: &mut Signex, groups: &[u64]) -> CommandOutcome {
    run(
        app,
        "revert",
        &[
            format!("document={}", path(SHEET).display()),
            format!("group={}", json!(groups)),
            "allow_older=true".to_string(),
        ],
    )
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// The junctions of the sheet, as `x,y` in whole mm, sorted; the fixture's
/// own at 10,0 left out.
fn junctions(app: &Signex) -> Vec<String> {
    let sheet = app.document_state.engines[&path(SHEET)].document();
    let mut at: Vec<String> = (sheet.junctions.iter())
        .map(|j| format!("{:.0},{:.0}", j.position.x, j.position.y))
        .filter(|at| at != "10,0")
        .collect();
    at.sort();
    at
}

fn junction_id(app: &Signex, x: f64) -> String {
    let sheet = app.document_state.engines[&path(SHEET)].document();
    (sheet.junctions.iter())
        .find(|j| j.position.x == x && j.position.y == x)
        .expect("the junction")
        .uuid
        .to_string()
}

fn delete(id: &str) -> Value {
    json!([{"id": "delete_selection", "args": {"ids": [id]}}])
}

/// The issue's example: step 1 places junctions at 20 and 30, step 2
/// changes what step 1 placed (deletes the one at 20), step 3 is unrelated
/// (a junction at 50). The three groups.
fn change_with_a_dependent(app: &mut Signex) -> [u64; 3] {
    let first = agent_step(
        app,
        json!([
            {"id": "place_junction", "args": {"at": [20, 20]}},
            {"id": "place_junction", "args": {"at": [30, 30]}},
        ]),
    );
    let at_20 = junction_id(app, 20.0);
    let second = agent_step(app, delete(&at_20));
    let third = agent_step(
        app,
        json!([{"id": "place_junction", "args": {"at": [50, 50]}}]),
    );
    [first, second, third]
}

#[test]
fn a_change_and_its_dependent_revert_in_one_call_as_one_step() {
    let mut app = app();
    let [first, second, third] = change_with_a_dependent(&mut app);
    assert_eq!(junctions(&app), ["30,30", "50,50"]);
    let reason = refusal(revert(&mut app, &[first]));
    assert!(reason.contains(&format!("group {second}")), "{reason}");

    let position = app.document_state.engines[&path(SHEET)].undo_position();
    let CommandOutcome::Answered(answer) = revert(&mut app, &[first, second]) else {
        panic!("the change and its dependent revert together");
    };
    assert_eq!(answer["reverted"], true, "{answer}");
    assert_eq!(answer["groups"], json!([first, second]), "{answer}");
    assert!(answer["step"].as_u64().is_some(), "a new step: {answer}");
    assert_eq!(junctions(&app), ["50,50"], "step 3 stays");
    let engine = &app.document_state.engines[&path(SHEET)];
    assert_eq!(engine.undo_position(), position + 1, "one new step");
    assert!(engine.has_undo_group(signex_engine::UndoGroupId::new(third)));

    assert!(app.apply_engine_undo(false));
    assert_eq!(junctions(&app), ["30,30", "50,50"], "one undo brings both");
}

#[test]
fn a_list_that_leaves_out_a_dependent_is_refused_naming_the_blocking_step() {
    let mut app = app();
    let [first, second, _] = change_with_a_dependent(&mut app);
    let at_30 = junction_id(&app, 30.0);
    let fourth = agent_step(&mut app, delete(&at_30));
    let position = app.document_state.engines[&path(SHEET)].undo_position();

    let reason = refusal(revert(&mut app, &[first, second]));
    assert!(reason.contains("a later step sits on top"), "{reason}");
    assert!(reason.contains(&format!("group {fourth}")), "{reason}");
    assert!(reason.contains(&at_30), "{reason}");
    assert_eq!(junctions(&app), ["50,50"], "nothing changed");
    let engine = &app.document_state.engines[&path(SHEET)];
    assert_eq!(engine.undo_position(), position);
}

#[test]
fn a_list_without_allow_older_is_refused() {
    let mut app = app();
    let [first, second, _] = change_with_a_dependent(&mut app);
    let outcome = run(
        &mut app,
        "revert",
        &[
            format!("document={}", path(SHEET).display()),
            format!("group={}", json!([first, second])),
        ],
    );
    assert!(refusal(outcome).contains("allow_older=true"));
    assert_eq!(junctions(&app), ["30,30", "50,50"], "nothing changed");
}

/// PR #4148 review: a junction placed, then deleted, and an unrelated later
/// step. Taking back the first two leaves the sheet as it is, so nothing
/// lands on it; the answer still carries its revision as it is now, the
/// next edit's expected revision, never 0.
#[test]
fn a_take_back_that_lands_nothing_answers_the_sheets_live_revision() {
    let mut app = app();
    let placed = agent_step(
        &mut app,
        json!([{"id": "place_junction", "args": {"at": [20, 20]}}]),
    );
    let at_20 = junction_id(&app, 20.0);
    let deleted = agent_step(&mut app, delete(&at_20));
    agent_step(
        &mut app,
        json!([{"id": "place_junction", "args": {"at": [50, 50]}}]),
    );
    let now = app.document_state.engines[&path(SHEET)].revision();
    let position = app.document_state.engines[&path(SHEET)].undo_position();
    assert_ne!(now, 0);

    let CommandOutcome::Answered(answer) = revert(&mut app, &[placed, deleted]) else {
        panic!("the placement and its deletion revert together");
    };
    assert_eq!(junctions(&app), ["50,50"], "the sheet is as it was");
    let live = app.document_state.engines[&path(SHEET)].revision();
    assert_eq!(live, now, "nothing landed");
    let engine = &app.document_state.engines[&path(SHEET)];
    assert_eq!(engine.undo_position(), position, "no step landed");
    assert_eq!(answer["revision"], live, "{answer}");
}
