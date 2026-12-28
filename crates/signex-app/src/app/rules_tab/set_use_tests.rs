//! #4329: one use of a constraint set is removed again, through the command
//! channel (`rules_set_unapply`) and the set card, as one undo step that
//! is the exact inverse of applying it; and applying a set with a width
//! between two classes says at once that only the clearance applies there.

use signex_types::project::encode_project;

use super::RulesTabMsg;
use super::matrix_tests::{answer, app_with_board, dsl, open, run, send, undo_steps};
use crate::app::Signex;
use crate::app::command::CommandOutcome;

const PAIR: &str = "scope=class == \"HV\" and other_class == \"LV\"";

/// The open project as its file holds it.
fn project_bytes(app: &Signex) -> Vec<u8> {
    encode_project(&app.document_state.projects[0].data).expect("the project encodes")
}

/// Set `hv` with a clearance and a width, applied nowhere yet.
fn with_set(app: &mut Signex) {
    let _ = answer(
        app,
        "rules_set_create",
        &["name=hv", "values=min_clearance=0.8mm, min_width=0.3mm"],
    );
}

#[test]
fn apply_then_remove_gives_back_the_project_byte_for_byte() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    with_set(&mut app);
    let before = project_bytes(&app);
    let _ = answer(&mut app, "rules_set_apply", &["set=hv", PAIR]);
    assert_ne!(project_bytes(&app), before, "the use was written");
    let steps = undo_steps(&app, id);
    let removed = answer(&mut app, "rules_set_unapply", &["set=hv", PAIR]);
    assert_eq!(removed["set"]["uses"], serde_json::json!([]));
    assert_eq!(undo_steps(&app, id), steps + 1, "one undo step");
    assert_eq!(project_bytes(&app), before);
}

#[test]
fn removing_one_use_of_two_leaves_the_other() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    with_set(&mut app);
    let _ = answer(&mut app, "rules_set_apply", &["set=hv", PAIR]);
    let net = answer(
        &mut app,
        "rules_set_apply",
        &["set=hv", "scope=net == \"LV_A\""],
    );
    let kept = net["set"]["uses"][1].clone();
    let removed = answer(&mut app, "rules_set_unapply", &["set=hv", PAIR]);
    assert_eq!(removed["set"]["uses"], serde_json::json!([kept]));
    assert_eq!(removed["set"]["limits"]["min_width"], "0.3mm");
    let text = dsl(&app);
    assert!(text.contains("hv_LV_A_clearance"), "{text}");
    assert!(!text.contains("hv_HV_LV_clearance"), "{text}");
}

#[test]
fn removing_a_use_that_does_not_exist_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    with_set(&mut app);
    let _ = answer(&mut app, "rules_set_apply", &["set=hv", PAIR]);
    let (before, steps) = (project_bytes(&app), undo_steps(&app, id));
    for operands in [["set=hv", "scope=net == \"LV_A\""], ["set=nope", PAIR]] {
        let refused = run(&mut app, "rules_set_unapply", &operands);
        assert!(
            matches!(refused, CommandOutcome::Disabled { .. }),
            "{refused:?}"
        );
    }
    assert_eq!(project_bytes(&app), before);
    assert_eq!(undo_steps(&app, id), steps);
}

#[test]
fn the_apply_answer_names_the_width_a_class_pair_does_not_take() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    with_set(&mut app);
    let applied = answer(&mut app, "rules_set_apply", &["set=hv", PAIR]);
    let notes = applied["notes"].as_array().expect("notes");
    assert_eq!(notes.len(), 1, "{notes:?}");
    let note = notes[0].as_str().unwrap_or_default();
    assert!(note.contains("min_width"), "{note}");
    assert!(note.contains("only the clearance applies"), "{note}");
    // A net use takes every limit: nothing to say.
    let net = answer(
        &mut app,
        "rules_set_apply",
        &["set=hv", "scope=net == \"LV_A\""],
    );
    assert_eq!(net["notes"], serde_json::json!([]));
}

/// The set card's remove button takes the same path as the command.
#[test]
fn the_card_removes_a_use() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    with_set(&mut app);
    let before = project_bytes(&app);
    let _ = answer(&mut app, "rules_set_apply", &["set=hv", PAIR]);
    open(&mut app);
    // The card draws its remove button beside the scope.
    let _ = app.view_rules_tab(id);
    send(
        &mut app,
        RulesTabMsg::SetUseRemoved {
            project_id: id,
            set: "hv".into(),
            scope: "class == \"HV\" and other_class == \"LV\"".into(),
        },
    );
    assert_eq!(project_bytes(&app), before);
}

#[test]
fn rev4369_removing_a_use_whose_rule_was_renamed_removes_the_rule() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    with_set(&mut app);
    let _ = answer(&mut app, "rules_set_apply", &["set=hv", PAIR]);
    let _ = answer(
        &mut app,
        "rules_set",
        &["id=hv_HV_LV_clearance", "field=name", "value=mains_gap"],
    );
    assert!(dsl(&app).contains("mains_gap"), "renamed");
    let removed = answer(&mut app, "rules_set_unapply", &["set=hv", PAIR]);
    assert_eq!(removed["set"]["uses"], serde_json::json!([]));
    assert!(
        !dsl(&app).contains("mains_gap"),
        "still enforced: {}",
        dsl(&app)
    );
}
