//! #2326: the six reads of the Rules manager (`rules_list`, `rules_get`,
//! `rules_effective`, `rules_explain`, `rules_conflicts`,
//! `rules_matrix_get`): each answer whole, and each refusal word for word.
//! That none of them starts the read of a missing head is pinned in
//! `command/queries/core_queries_tests.rs`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_drc_dsl::table::{self, matrix::OBJECT_PAIRS};
use signex_i18n::RenderTranslatable;

use super::matrix_tests::{answer, app_with_board, run};
use crate::app::Signex;
use crate::app::command::queries::pins_tests::pin_sheet;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::keymap::AppCommandId;

const BASE: &str = "rule base  on clearance\n  require clearance >= 0.2mm then error";

fn board_path(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().join("board.snxpcb")
}

fn words(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn refusal(app: &mut Signex, id: &str, operands: &[&str]) -> String {
    words(run(app, id, operands))
}

/// Why `id` is refused for the document at `path`.
fn refusal_for(app: &mut Signex, id: &str, path: &Path) -> String {
    let command = AppCommandId::new(id).expect("a catalog id");
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&command, &[&document]).expect("operands parse");
    words(app.run_query(&command, &args).expect("a query").0)
}

fn store(app: &mut Signex, text: &str) {
    let data = &mut app.document_state.projects[0].data;
    data.rules.as_mut().expect("stored rules").drc.dsl = Some(text.into());
}

/// `base` as a row of an answer.
fn base_row() -> Value {
    json!({
        "id": "user::base",
        "name": "base",
        "enabled": true,
        "applied": true,
        "kind": "clearance",
        "domain": "clearance",
        "scope": "",
        "layer": null,
        "pair": null,
        "limits": { "min_clearance": "0.2mm" },
        "severity": "error",
        "effective_severity": "error",
        "message": null,
        "text_only": false,
        "problems": [],
        "text": BASE,
    })
}

/// `base` lowers what class `HV` asks: its one flag.
fn base_flags() -> Value {
    json!([{
        "rule": "base",
        "flag": "lowers_class",
        "class": "HV",
        "from_mm": 0.5,
        "to_mm": 0.2,
    }])
}

fn run_drc(app: &mut Signex) {
    let task = app.handle_pcb_drc_requested();
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the run lands");
}

#[test]
fn rules_list_answers_the_project_rules_then_this_machines() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    let listed = |origin: &str| {
        json!({
            "stored_in": origin,
            "board": board_path(&dir).display().to_string(),
            "syntax_errors": [],
            "rules": [base_row()],
            "sets": [],
        })
    };
    assert_eq!(answer(&mut app, "rules_list", &[]), listed("project"));
    let filtered = answer(&mut app, "rules_list", &["kind=via"]);
    assert_eq!(filtered["rules"], json!([]));
    let disabled = answer(&mut app, "rules_list", &["enabled=false"]);
    assert_eq!(disabled["rules"], json!([]));

    app.document_state.projects[0].data.rules = None;
    app.document_state.machine_rules.drc.dsl = Some(format!("{BASE}\n"));
    app.document_state.machine_rules.drc.severity.clear();
    app.document_state.machine_rules.drc.sets.clear();
    assert_eq!(answer(&mut app, "rules_list", &[]), listed("machine"));
}

/// The compiler's messages are in the answer in English, each at its rule.
#[test]
fn rules_list_and_rules_get_say_what_is_wrong_with_a_rule() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    let text = format!("{BASE}\nrule odd on glue require width >= 1mm then error\n");
    store(&mut app, &text);
    let rows = table::table(&text).rows;
    let problems: Vec<Value> = (rows[1].problems.iter())
        .map(|d| {
            let (line, column) = d.line_col(&text);
            json!({
                "level": "error",
                "message": d.message.render_en_us(),
                "line": line,
                "column": column,
            })
        })
        .collect();
    let first = problems[0]["message"].as_str().expect("a message");
    assert!(first.starts_with("unknown target 'glue'"), "{first}");

    let listed = answer(&mut app, "rules_list", &[]);
    assert_eq!(listed["rules"][0]["problems"], json!([]));
    assert_eq!(listed["rules"][1]["problems"], json!(problems));
    assert_eq!(listed["rules"][1]["kind"], Value::Null);
    let got = answer(&mut app, "rules_get", &["id=user::odd"]);
    assert_eq!(got["problems"], json!(problems));
}

#[test]
fn rules_list_names_the_syntax_errors_of_a_text_it_cannot_read() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    let text = "rule base on\n";
    store(&mut app, text);
    let errors: Vec<String> = (table::table(text).syntax.iter())
        .map(|d| d.render(text).render_en_us())
        .collect();
    assert!(errors[0].starts_with("line "), "{errors:?}");
    let listed = answer(&mut app, "rules_list", &[]);
    assert_eq!(listed["syntax_errors"], json!(errors));
    assert_eq!(listed["rules"], json!([]));
    assert_eq!(
        refusal(&mut app, "rules_get", &["id=base"]),
        "no rule is called 'base'"
    );
}

#[test]
fn rules_get_answers_the_rule_its_flags_its_objects_and_its_last_result() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    let mut expected = base_row();
    expected["flags"] = base_flags();
    expected["scope_objects"] = json!(2);
    expected["result"] = Value::Null;
    assert_eq!(answer(&mut app, "rules_get", &["id=base"]), expected);

    run_drc(&mut app);
    // The tracks are 0.4 mm apart and 0.25 mm wide.
    expected["result"] = json!({
        "violations": 1,
        "measured_mm": 0.15,
        "required_mm": 0.2,
        "margin_mm": -0.05,
        "stale": false,
    });
    assert_eq!(answer(&mut app, "rules_get", &["id=base"]), expected);

    *app.document_state
        .pcb_revisions
        .entry(board_path(&dir))
        .or_default() += 1;
    let got = answer(&mut app, "rules_get", &["id=base"]);
    assert_eq!(got["result"]["stale"], true);
}

/// Without its board a rule is its row alone.
#[test]
fn rules_get_answers_the_row_alone_while_the_board_is_closed() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    app.document_state.projects[0].data.pcb_file = None;
    app.document_state.tabs.clear();
    assert_eq!(answer(&mut app, "rules_get", &["id=base"]), base_row());
    let listed = answer(&mut app, "rules_list", &[]);
    assert_eq!(listed["board"], Value::Null);
}

#[test]
fn rules_effective_and_rules_conflicts_answer_from_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    assert_eq!(
        answer(&mut app, "rules_effective", &["net=HV_A"]),
        json!({
            "net": "HV_A",
            "kind": "min_clearance",
            "layer": "TopCopper",
            "value_mm": 0.2,
            "source": { "kind": "rule", "rule": "base" },
            "without_rules_mm": 0.5,
            "chain": [{
                "rule": "base",
                "value_mm": 0.2,
                "specificity": [0, 0],
                "verdict": "won",
            }],
        })
    );
    assert_eq!(
        answer(&mut app, "rules_conflicts", &[]),
        json!({ "flags": base_flags() })
    );
}

/// `base` covers both nets on every layer, so each side of the finding is
/// what `rules_effective` answers for its net.
#[test]
fn rules_explain_answers_each_side_of_a_finding() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    assert_eq!(
        refusal(&mut app, "rules_explain", &["violation=0"]),
        "the board has not been checked: run DRC first"
    );
    run_drc(&mut app);
    let done = app.document_state.pcb_drc.done_for(&board_path(&dir));
    let found = &done.expect("a run").report.violations;
    let index = found
        .iter()
        .position(|v| v.rule.as_deref() == Some("user::base"))
        .expect("the 0.15 mm gap breaks base");
    let (first, past) = (found[index].nets.0, found.len());
    let mut nets = ["net=HV_A", "net=LV_A"];
    if first == 2 {
        nets.reverse();
    }
    let sides = nets.map(|net| answer(&mut app, "rules_effective", &[net]));
    assert_eq!(
        answer(&mut app, "rules_explain", &[&format!("violation={index}")]),
        json!({
            "violation": index,
            "kind": "min_clearance",
            "required_mm": 0.2,
            "rule": "user::base",
            "sides": sides,
        })
    );
    assert_eq!(
        refusal(&mut app, "rules_explain", &[&format!("violation={past}")]),
        format!("the last run has no finding {past}")
    );
    assert_eq!(
        refusal(&mut app, "rules_explain", &["violation=one"]),
        "`violation` is the index of a finding of the last DRC run"
    );
}

/// Every pair falls back to `base`, for the whole cell and each object pair.
#[test]
fn rules_matrix_get_answers_the_classes_the_cells_and_the_fallbacks() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    let mut defaults = Vec::new();
    for (a, b) in [("HV", "HV"), ("HV", "LV"), ("LV", "LV")] {
        let pairs = OBJECT_PAIRS.iter().map(|pair| Some(pair.join("-")));
        for pair in std::iter::once(None).chain(pairs) {
            defaults.push(json!({
                "class_a": a,
                "class_b": b,
                "object_pair": pair,
                "value_mm": 0.2,
            }));
        }
    }
    assert_eq!(
        answer(&mut app, "rules_matrix_get", &[]),
        json!({
            "classes": ["HV", "LV"],
            "cells": [],
            "defaults": defaults,
            "defaults_from_board": true,
        })
    );

    // With no board open the classes alone say what a pair falls back to.
    app.document_state.projects[0].data.pcb_file = None;
    app.document_state.tabs.clear();
    let of_classes = |a: &str, b: &str| json!({ "class_a": a, "class_b": b, "object_pair": null, "value_mm": 0.5 });
    let got = answer(&mut app, "rules_matrix_get", &[]);
    assert_eq!(got["defaults_from_board"], false);
    assert_eq!(
        got["defaults"],
        json!([of_classes("HV", "HV"), of_classes("HV", "LV")])
    );
}

#[test]
fn the_rules_reads_refuse_in_the_words_they_had() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    assert_eq!(
        refusal(&mut app, "rules_get", &["id=none"]),
        "no rule is called 'none'"
    );
    assert_eq!(
        refusal(&mut app, "rules_effective", &["net=none"]),
        "the board has no net 'none'"
    );
    let kind = refusal(&mut app, "rules_effective", &["net=none", "kind=none"]);
    assert!(
        kind.starts_with("`kind` is one of min_clearance, "),
        "{kind}"
    );

    // A class clearance no rule can use.
    app.document_state.projects[0].data.net_classes[0].clearance = f64::INFINITY;
    for (id, operands) in [
        ("rules_effective", &["net=none"][..]),
        ("rules_conflicts", &[]),
    ] {
        let why = refusal(&mut app, id, operands);
        let words = "the board's clearance rules are not usable: ";
        assert!(why.starts_with(words), "{id}: {why}");
    }

    app.document_state.projects[0].data.pcb_file = None;
    app.document_state.tabs.clear();
    for (id, operands) in [
        ("rules_effective", &["net=HV_A"][..]),
        ("rules_explain", &["violation=0"]),
        ("rules_conflicts", &[]),
    ] {
        assert_eq!(
            refusal(&mut app, id, operands),
            "the project's board is not open",
            "{id}"
        );
    }
}

#[test]
fn a_rules_read_of_no_open_project_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(&dir);
    let elsewhere = tempfile::tempdir().unwrap();
    let loose = elsewhere.path().join("loose.snxsch");
    add_sheet_with(&mut app, &loose, pin_sheet());
    let gone = elsewhere.path().join("gone.snxsch");
    for id in ["rules_list", "rules_conflicts", "rules_matrix_get"] {
        assert_eq!(
            refusal_for(&mut app, id, &gone),
            format!("not an open or referenced document: {}", gone.display())
        );
        assert_eq!(
            refusal_for(&mut app, id, &loose),
            "loose is not part of an open project"
        );
    }
}
