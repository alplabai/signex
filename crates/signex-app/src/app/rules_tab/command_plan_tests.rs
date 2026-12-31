//! #2326: the `rules_*` edits as the core plans them say the same refusals,
//! write the same rules and record the same steps as before the move, and
//! share one plan with the tab. What each edit does is in `tests.rs`,
//! `matrix_tests.rs` and `set_use_tests.rs`.

use serde_json::json;
use signex_i18n::RenderTranslatable;

use super::RulesTabMsg;
use super::matrix_tests::{answer, app_with_board, command, dsl, open, run, send, undo_steps};
use crate::app::Signex;
use crate::app::command::CommandOutcome;

fn refusal(app: &mut Signex, id: &str, operands: &[&str]) -> String {
    match run(app, id, operands) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("{id} was not refused: {other:?}"),
    }
}

#[test]
fn a_refused_rules_command_says_why_and_records_no_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    let before = dsl(&app);
    let kinds = "`kind` is one of clearance, track, via, hole, edge, silk, mask, paste, \
                 courtyard, component, matched_length";
    let no_rule = "no rule is called 'nope'";
    let no_set = "no constraint set is called 'nope'";
    let cases: &[(&str, &[&str], &str)] = &[
        ("rules_add", &["kind=nope", "values=0.2mm"], kinds),
        (
            "rules_set",
            &["id=nope", "field=severity", "value=error"],
            no_rule,
        ),
        ("rules_remove", &["id=nope"], no_rule),
        ("rules_enable", &["id=nope", "on=true"], no_rule),
        (
            "rules_matrix_set",
            &["class_a=HV", "class_b=Nope", "value=wide"],
            "the project has no net class 'Nope'",
        ),
        (
            "rules_set_create",
            &["name=1hv", "values=min_clearance=0.8mm"],
            "a set name is letters, digits and _, not starting with a digit",
        ),
        (
            "rules_set_edit",
            &["set=nope", "values=min_clearance=0.8mm"],
            no_set,
        ),
        ("rules_set_apply", &["set=nope", "scope=all"], no_set),
        ("rules_set_unapply", &["set=nope", "scope=all"], no_set),
    ];
    for (command, operands, why) in cases {
        assert_eq!(refusal(&mut app, command, operands), *why, "{command}");
    }
    let field = refusal(&mut app, "rules_set", &["id=base", "field=nope"]);
    assert!(field.starts_with("`field` is one of enabled, "), "{field}");
    assert_eq!(dsl(&app), before);
    assert_eq!(undo_steps(&app, id), 0);
}

/// A project that stores no rules has this machine's stored first, in the
/// step of the command.
#[test]
fn a_command_on_a_project_without_rules_stores_the_machine_rules_in_its_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    let machine = "rule base on clearance require clearance >= 0.2mm then error\n";
    app.document_state.projects[0].data.rules = None;
    app.document_state.machine_rules.drc.dsl = Some(machine.into());
    open(&mut app);
    let added = answer(
        &mut app,
        "rules_add",
        &["kind=track", "values=0.15mm", "name=thin"],
    );
    assert_eq!(added, json!({ "id": "user::thin", "name": "thin" }));
    let text = dsl(&app);
    assert!(text.starts_with(machine), "{text}");
    assert!(text.contains("rule thin on track"), "{text}");
    assert_eq!(undo_steps(&app, id), 1);
    command(&mut app, "undo");
    assert!(app.document_state.projects[0].data.rules.is_none());
}

/// Clearing a cell that has no rule answers `unchanged` and is no step.
#[test]
fn a_matrix_cell_that_does_not_change_records_no_step() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    let before = dsl(&app);
    let cleared = answer(&mut app, "rules_matrix_set", &["class_a=HV", "class_b=LV"]);
    assert_eq!(
        cleared,
        json!({ "change": "unchanged", "rule": null, "cell": null })
    );
    assert_eq!(dsl(&app), before);
    assert_eq!(undo_steps(&app, id), 0);
}

/// A new name is answered with the row under that name, also when the rule
/// is named by its id.
#[test]
fn a_renamed_rule_is_answered_under_its_new_name() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    let set = answer(
        &mut app,
        "rules_set",
        &["id=user::base", "field=name", "value= floor "],
    );
    assert_eq!(set["rule"]["name"], "floor");
    let set = answer(
        &mut app,
        "rules_set",
        &["id=user::floor", "field=severity", "value=warning"],
    );
    assert_eq!(set["rule"]["name"], "floor");
    assert_eq!(set["rule"]["severity"], "warning");
}

/// The tab's set card and the command make the same edit.
#[test]
fn the_tab_and_the_command_apply_a_set_alike() {
    let applied = |by_command: bool| {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, id) = app_with_board(&dir);
        let set = ["name=hv", "values=min_clearance=0.8mm"];
        let _ = answer(&mut app, "rules_set_create", &set);
        if by_command {
            let _ = answer(
                &mut app,
                "rules_set_apply",
                &["set=hv", "scope=class == \"HV\""],
            );
        } else {
            open(&mut app);
            send(
                &mut app,
                RulesTabMsg::SetFormEdited {
                    project_id: id,
                    field: super::SetFormField::Scope,
                    text: "class == \"HV\"".into(),
                },
            );
            send(
                &mut app,
                RulesTabMsg::SetApplied {
                    project_id: id,
                    set: "hv".into(),
                },
            );
        }
        let rules = app.document_state.projects[0].data.rules.clone();
        (rules, undo_steps(&app, id))
    };
    let (rules, steps) = applied(true);
    assert_eq!(steps, 2, "the set, then its use");
    assert_eq!(applied(false), (rules, steps));
}

/// Rules from a newer build are never replaced, whatever the edit.
#[test]
fn rules_from_a_newer_build_are_not_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, id) = app_with_board(&dir);
    let project = &mut app.document_state.projects[0];
    let reread = crate::app::project_open_notes::tests::reread;
    project.data = reread(&project.data, &project.path, |v: &mut serde_json::Value| {
        v["rules"]["schema"] = json!(999);
    });
    assert!(project.data.has_unreadable_rules());
    let why = refusal(&mut app, "rules_add", &["kind=track", "values=0.15mm"]);
    assert!(why.contains("a rule set from a newer Signex"), "{why}");
    assert_eq!(undo_steps(&app, id), 0);
}
