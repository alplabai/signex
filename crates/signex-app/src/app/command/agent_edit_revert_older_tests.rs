//! #3895: `revert allow_older=true` takes back an agent's older step when no
//! later step touches its objects, as one new step the person can undo; a
//! later step that depends on it is named in the refusal; the newest step
//! reverts as it always did.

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

fn revert_older(app: &mut Signex, group: u64) -> CommandOutcome {
    run(
        app,
        "revert",
        &[
            format!("document={}", path(SHEET).display()),
            format!("group={group}"),
            "allow_older=true".to_string(),
        ],
    )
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

/// The uuid of the junction at `x`, `x`.
fn junction_id(app: &Signex, x: f64) -> uuid::Uuid {
    let sheet = app.document_state.engines[&path(SHEET)].document();
    (sheet.junctions.iter())
        .find(|j| j.position.x == x && j.position.y == x)
        .expect("the junction")
        .uuid
}

fn junction_at(x: i32) -> Value {
    json!([{"id": "place_junction", "args": {"at": [x, x]}}])
}

#[test]
fn an_independent_older_step_is_taken_back_and_the_later_step_kept() {
    let mut app = app();
    let older = agent_step(&mut app, junction_at(20));
    assert_eq!(
        run(&mut app, "place_junction", &["at=50,50".to_string()]),
        CommandOutcome::Ran
    );
    let CommandOutcome::Answered(answer) = revert_older(&mut app, older) else {
        panic!("the older step is independent of the later one");
    };
    assert_eq!(answer["reverted"], true, "{answer}");
    assert!(answer["step"].as_u64().is_some(), "a new step: {answer}");
    assert_eq!(junctions(&app), ["50,50"], "the later step stays");
    assert!(app.document_state.is_document_dirty(&path(SHEET)));
}

#[test]
fn the_revert_of_an_older_step_is_one_step_the_person_can_undo() {
    let mut app = app();
    let older = agent_step(&mut app, junction_at(20));
    run(&mut app, "place_junction", &["at=50,50".to_string()]);
    let position = app.document_state.engines[&path(SHEET)].undo_position();
    assert!(matches!(
        revert_older(&mut app, older),
        CommandOutcome::Answered(_)
    ));
    let engine = &app.document_state.engines[&path(SHEET)];
    assert_eq!(engine.undo_position(), position + 1, "one new step");
    assert!(app.apply_engine_undo(false));
    assert_eq!(junctions(&app), ["20,20", "50,50"], "undo brings it back");
    assert!(app.apply_engine_redo(false));
    assert_eq!(junctions(&app), ["50,50"]);
}

#[test]
fn a_later_step_that_depends_on_the_older_one_blocks_it_and_is_named() {
    let mut app = app();
    let older = agent_step(&mut app, junction_at(20));
    let junction = junction_id(&app, 20.0);
    let later = agent_step(
        &mut app,
        json!([{"id": "delete_selection", "args": {"ids": [junction.to_string()]}}]),
    );
    let position = app.document_state.engines[&path(SHEET)].undo_position();
    let reason = match revert_older(&mut app, older) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    };
    assert!(reason.contains("a later step sits on top"), "{reason}");
    assert!(reason.contains(&format!("group {later}")), "{reason}");
    assert!(reason.contains(&junction.to_string()), "{reason}");
    assert!(junctions(&app).is_empty(), "nothing changed");
    let engine = &app.document_state.engines[&path(SHEET)];
    assert_eq!(engine.undo_position(), position);
}

/// The refusal names a replayed later step by its command (#2326); it read
/// "made in the window".
#[test]
fn a_later_step_replayed_from_the_command_log_is_named_by_its_command() {
    use signex_types::schematic::{SelectedItem, SelectedKind};
    let mut app = app();
    let older = agent_step(&mut app, junction_at(20));
    let junction = junction_id(&app, 20.0);
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(junction, SelectedKind::Junction)];
    let delete = AppCommandId::new("delete_selection").expect("a valid id");
    let (ran, _task) = app.dispatch_command_reporting(&delete, CommandArgs::none(), None);
    assert!(junctions(&app).is_empty(), "deleted: {ran:?}");
    let newest = app.ui_state.command_log.log.rows().next_back();
    let row = newest.expect("a row").seq;
    assert!(app.apply_engine_undo(false));
    assert_eq!(junctions(&app), ["20,20"]);

    let replay = crate::panels::command_log::CommandLogMsg::ReplayRequested(row);
    let _replayed = app.handle_command_log_message(replay);

    assert!(junctions(&app).is_empty(), "the replay deleted it");
    let reason = match revert_older(&mut app, older) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    };
    assert!(reason.contains("(`delete_selection`"), "{reason}");
}

/// The newest step reverts as it always did: discarded, not on the redo
/// stack, no new step.
#[test]
fn the_newest_step_reverts_as_before_with_or_without_allow_older() {
    let mut app = app();
    let position = app.document_state.engines[&path(SHEET)].undo_position();
    let group = agent_step(&mut app, junction_at(20));
    let CommandOutcome::Answered(answer) = revert_older(&mut app, group) else {
        panic!("the newest step reverts");
    };
    assert_eq!(answer["reverted"], true);
    assert!(answer.get("step").is_none(), "no new step: {answer}");
    let engine = &app.document_state.engines[&path(SHEET)];
    assert_eq!(engine.undo_position(), position);
    assert!(!engine.can_redo());
    assert!(junctions(&app).is_empty());
    assert!(!app.document_state.is_document_dirty(&path(SHEET)));
}
