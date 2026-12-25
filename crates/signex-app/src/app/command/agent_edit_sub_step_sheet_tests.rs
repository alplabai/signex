//! #4132, the sheets of a partial revert (review of #4148): the request is
//! checked against the sheets the call changed, a one-sheet call included,
//! and a refusal leaves every sheet and its history as they were.

use std::path::Path;

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;

use super::agent_edit_cross_sheet_tests::{kid, top, two_sheets as top_and_child};
use super::queries::tests::{answer as query, app_with_grid, path};
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::keymap::AppCommandId;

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

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// What a sheet is, for "nothing changed": its bytes, revision, place on
/// the timeline and whether it is dirty.
fn state(app: &Signex, sheet: &Path) -> (String, u64, usize, bool) {
    let engine = &app.document_state.engines[sheet];
    (
        engine.serialize().expect("the sheet encodes"),
        engine.revision(),
        engine.undo_position(),
        app.document_state.is_document_dirty(sheet),
    )
}

/// Two clean sheets, A and B, on a 1 mm grid with snap off.
fn two_sheets() -> Signex {
    let mut app = app_with_grid(&[("a.snxsch", 1), ("b.snxsch", 2)], 1.0);
    app.ui_state.snap_enabled = false;
    app
}

/// One `place_junction` call on `sheet`, in open space, and its answer.
fn junction_on(app: &mut Signex, sheet: &Path) -> Value {
    let revision = app.document_state.engines[sheet].revision();
    let operands = [
        format!("document={}", sheet.display()),
        format!("expect_revision={revision}"),
        format!(
            "edits={}",
            json!([{"id": "place_junction", "args": {"at": [60, 60]}}])
        ),
    ];
    answered(run(app, "apply_edits", &operands))
}

/// `revert` of the edits `ids` of `group`, the call naming `document` and,
/// when given, `documents`.
fn revert_edits(
    app: &mut Signex,
    document: &Path,
    documents: Option<&[&Path]>,
    group: &Value,
    ids: &[&Value],
) -> CommandOutcome {
    let mut operands = vec![
        format!("document={}", document.display()),
        format!("group={group}"),
        format!("edits={}", json!(ids)),
    ];
    if let Some(list) = documents {
        let list: Vec<String> = list.iter().map(|p| p.display().to_string()).collect();
        operands.push(format!("documents={}", json!(list)));
    }
    run(app, "revert", &operands)
}

/// The reviewer's case: a one-junction call on A, its step taken back by a
/// call that names only B. The call is on A, so naming B alone (or B with A
/// as `document` left out) is refused, and neither sheet nor its history
/// moves. Naming A takes it back.
#[test]
fn a_partial_revert_naming_only_another_sheet_is_refused_and_changes_neither() {
    let (a, b) = (path("a.snxsch"), path("b.snxsch"));
    let mut app = two_sheets();
    // The fixture sheet holds a junction of its own (`queries::tests::sheet`).
    let junctions =
        |app: &Signex| format!("{:?}", app.document_state.engines[&a].document().junctions);
    let junctions_before = junctions(&app);
    let answer = junction_on(&mut app, &a);
    assert_ne!(junctions(&app), junctions_before, "the call placed one");
    let group = answer["group"].clone();
    let step = answer["edit_steps"][0]["step_id"].clone();
    let before = (state(&app, &a), state(&app, &b));
    for documents in [None, Some(&[b.as_path()][..])] {
        let reason = refusal(revert_edits(&mut app, &b, documents, &group, &[&step]));
        assert!(reason.contains("does not cover exactly"), "{reason}");
        assert!(reason.contains("nothing was changed"), "{reason}");
        assert_eq!((state(&app, &a), state(&app, &b)), before, "nothing moved");
    }
    // Naming both is one sheet too many for a call on A alone.
    let both = [b.as_path(), a.as_path()];
    let reason = refusal(revert_edits(&mut app, &b, Some(&both), &group, &[&step]));
    assert!(reason.contains("1 named that are not in it"), "{reason}");
    assert_eq!((state(&app, &a), state(&app, &b)), before, "nothing moved");

    let done = answered(revert_edits(&mut app, &a, None, &group, &[&step]));
    assert_eq!(done["reverted"], json!([step]), "{done}");
    assert_eq!(
        junctions(&app),
        junctions_before,
        "only the placed one is gone"
    );
    assert_eq!(state(&app, &b), before.1, "B never moves");
}

/// The reviewer's case: one junction on the top sheet and one on its child
/// in one call; only the child's edit is taken back, the call naming the top
/// as `document` and both in `documents`. The answer carries the top's
/// revision as it is now (untouched) and lists the child with the revision
/// the take-back left, so the next edit expecting both lands.
#[test]
fn a_child_only_revert_answers_both_sheets_real_revisions() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = top_and_child(&dir);
    let (top, kid) = (top(&dir), kid(&dir));
    let kid_name = kid.display().to_string();
    let revision = |app: &Signex, sheet: &Path| app.document_state.engines[sheet].revision();
    // `apply_edits` of a junction on each sheet at `at`, expecting `at_top`
    // on the top and `at_kid` on the child.
    let both = |at: i32, at_top: &Value, at_kid: &Value| {
        let edits = json!([
            {"id": "place_junction", "args": {"at": [at, at]}},
            {"id": "place_junction", "args": {"at": [at, at], "document": kid_name.as_str()}},
        ]);
        vec![
            format!("document={}", top.display()),
            format!("expect_revision={at_top}"),
            format!("expect_revisions={}", json!({ kid_name.as_str(): at_kid })),
            format!("edits={edits}"),
        ]
    };
    let operands = both(
        20,
        &json!(revision(&app, &top)),
        &json!(revision(&app, &kid)),
    );
    let call = answered(run(&mut app, "apply_edits", &operands));
    let group = call["group"].clone();
    let child_step = call["edit_steps"][1]["step_id"].clone();
    let top_at = revision(&app, &top);

    let sheets = [top.as_path(), kid.as_path()];
    let done = answered(revert_edits(
        &mut app,
        &top,
        Some(&sheets),
        &group,
        &[&child_step],
    ));
    assert_eq!(done["reverted"], json!([child_step]), "{done}");
    assert_eq!(revision(&app, &top), top_at, "the top was not landed on");
    assert_eq!(done["revision"], top_at, "the top's revision now: {done}");
    let listed = done["sheets"].as_array().expect("the child is listed");
    assert_eq!(listed.len(), 1, "{done}");
    assert_eq!(listed[0]["document"], "child.snxsch", "{done}");
    assert_eq!(listed[0]["revision"], revision(&app, &kid), "{done}");

    // The next edit expects exactly the answered revisions, and lands.
    let operands = both(30, &done["revision"], &listed[0]["revision"]);
    answered(run(&mut app, "apply_edits", &operands));
}

/// The `query_provenance` step of `sheet` that `group` made, if it lists one.
fn provenance_step(app: &mut Signex, sheet: &Path, group: &Value) -> Option<Value> {
    let document = format!("document={}", sheet.display());
    let answer = query(app, "query_provenance", &[&document]);
    let steps = answer["steps"].as_array().cloned().unwrap_or_default();
    steps.into_iter().find(|step| step["group"] == *group)
}

/// The reviewer's case: a junction on A, A renamed to C, and a different
/// sheet opened under A's old name. The call's edits follow the rename:
/// provenance lists them on C and not on the new A, a revert naming the new
/// A is refused with nothing changed, and one naming C takes the edit back.
#[test]
fn a_renamed_sheets_edits_are_reverted_and_listed_at_its_new_path() {
    let (a, c) = (path("a.snxsch"), path("c.snxsch"));
    let mut app = two_sheets();
    let call = junction_on(&mut app, &a);
    let group = call["group"].clone();
    let step = call["edit_steps"][0]["step_id"].clone();
    let junctions = |app: &Signex, sheet: &Path| {
        let engine = &app.document_state.engines[sheet];
        engine.document().junctions.len()
    };
    let made = junctions(&app, &a);
    app.rekey_document(&a, &c);
    add_sheet_with(
        &mut app,
        &a,
        signex_types::schematic::SchematicSheet::default(),
    );
    app.document_state.mark_document_clean(&a);

    let listed = provenance_step(&mut app, &c, &group).expect("the call's step on C");
    let subs = listed["sub_steps"].as_array().expect("its sub-steps");
    assert_eq!(subs.len(), 1, "{listed}");
    assert_eq!(subs[0]["step_id"], step, "{listed}");
    assert_eq!(subs[0]["added"], call["edit_steps"][0]["added"], "{listed}");
    assert!(
        provenance_step(&mut app, &a, &group).is_none(),
        "the sheet now at A has no step of the call"
    );

    let before = (state(&app, &a), state(&app, &c));
    let reason = refusal(revert_edits(&mut app, &a, None, &group, &[&step]));
    assert!(reason.contains("does not cover exactly"), "{reason}");
    assert_eq!((state(&app, &a), state(&app, &c)), before, "nothing moved");

    let done = answered(revert_edits(&mut app, &c, None, &group, &[&step]));
    assert_eq!(done["reverted"], json!([step]), "{done}");
    assert_eq!(junctions(&app, &c), made - 1, "the junction is gone from C");
    assert_eq!(state(&app, &a), before.0, "the new A never moves");
}
