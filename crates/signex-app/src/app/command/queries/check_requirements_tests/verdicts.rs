//! #3066: `check_requirements` answers one verdict per requirement (pass,
//! fail or not checked) with evidence, runs one requirement with `id=`, and
//! reports a waived shortfall under `waived`.

use signex_types::project::RequirementField;

use super::*;

fn set_requirement(app: &mut Signex, operands: &[&str]) {
    let project = project_path(app);
    let document = format!("document={}", project.display());
    let mut all = vec![document.as_str()];
    all.extend_from_slice(operands);
    let id = AppCommandId::new("project_set_requirement").expect("a catalog id");
    let args = CommandArgs::parse_operands(&id, &all).expect("operands parse");
    let (outcome, task) = app.run_operands(&id, &args);
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the task settles");
    assert!(
        !matches!(outcome, CommandOutcome::Disabled { .. }),
        "refused: {outcome:?}"
    );
}

fn statuses(value: &Value) -> Vec<(String, String)> {
    value["verdicts"]
        .as_array()
        .expect("verdicts")
        .iter()
        .map(|v| {
            let id = v["id"].as_str().unwrap_or_default().to_string();
            (id, v["status"].as_str().unwrap().to_string())
        })
        .collect()
}

fn pair(id: &str, status: &str) -> (String, String) {
    (id.to_string(), status.to_string())
}

#[test]
fn every_requirement_gets_a_verdict_with_its_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    list_board(&mut app, &dir, 120.0, 50.0);
    set_requirements(
        &mut app,
        json!([
            {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
            {"id": "tall", "kind": "board_size", "max_width_mm": 200, "max_height_mm": 60},
            {"id": "thermal", "kind": "thermal_budget"},
        ]),
    );
    let project = project_path(&app);
    let value = report(&mut app, &project, &[]);
    assert_eq!(
        statuses(&value),
        [
            pair("size", "fail"),
            pair("tall", "pass"),
            pair("thermal", "not_checked")
        ]
    );
    let size = &value["verdicts"][0];
    assert_eq!(size["kind"], "board_size");
    assert_eq!(size["evidence"][0]["evidence"]["width_mm"], json!(120.0));
    assert!(
        value["verdicts"][2]["reason"]
            .as_str()
            .unwrap()
            .contains("could not be read")
    );
}

#[test]
fn id_runs_one_requirement_and_an_unknown_id_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    list_board(&mut app, &dir, 120.0, 50.0);
    set_requirements(
        &mut app,
        json!([
            {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
            {"id": "tall", "kind": "board_size", "max_width_mm": 200, "max_height_mm": 60},
        ]),
    );
    let project = project_path(&app);
    let one = report(&mut app, &project, &["id=tall"]);
    assert_eq!(statuses(&one), [pair("tall", "pass")]);
    assert_eq!(one["findings"], json!([]));
    assert_eq!(one["passed"], json!(["req::tall"]));
    assert_eq!(one["rule_set"]["only"], "tall");

    let reason = refusal(check(&mut app, &project, &["id=nope"]));
    assert!(reason.contains("no requirement `nope`"), "{reason}");

    // A run of the whole list is no baseline for a run of one.
    let whole = report(&mut app, &project, &[]);
    let baseline = format!("baseline={}", whole["run"]);
    let reason = refusal(check(&mut app, &project, &["id=size", baseline.as_str()]));
    assert!(reason.contains("not this one"), "{reason}");
    let again = report(&mut app, &project, &["id=tall"]);
    let baseline = format!("baseline={}", again["run"]);
    let compared = report(&mut app, &project, &["id=tall", baseline.as_str()]);
    assert_eq!(compared["baseline"]["new"], json!([]));
}

#[test]
fn a_waiver_set_by_command_moves_the_shortfall_to_waived() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    list_board(&mut app, &dir, 120.0, 50.0);
    set_requirements(
        &mut app,
        json!([{"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80}]),
    );
    set_requirement(
        &mut app,
        &["requirement=size", "field=waiver", "value=Enclosure grew"],
    );
    let stored = app.document_state.projects[0].data.requirements[0].raw();
    assert_eq!(stored["waiver"], json!({"reason": "Enclosure grew"}));
    assert_eq!(
        signex_types::project::snxprj_token(&app.document_state.projects[0].data),
        signex_types::project::SNXPRJ_FORMAT_V1_2
    );

    let project = project_path(&app);
    let value = report(&mut app, &project, &[]);
    assert_eq!(value["findings"], json!([]));
    assert_eq!(value["waived"][0]["finding"]["rule"], "req::size");
    assert_eq!(value["waived"][0]["waiver"]["reason"], "Enclosure grew");
    let verdict = &value["verdicts"][0];
    assert_eq!(verdict["status"], "fail");
    assert_eq!(verdict["waiver"]["kind"], "requirement");
    assert!(
        value.get("passed").is_none(),
        "a waived requirement never passes"
    );

    // Clearing the waiver brings the finding back. A blank `value` operand
    // is refused by the operand parser, so the edit goes through the model.
    app.document_state.projects[0]
        .data
        .set_requirement_field(0, RequirementField::Waiver, "")
        .expect("cleared");
    let value = report(&mut app, &project, &[]);
    assert_eq!(value["findings"][0]["rule"], "req::size");
    assert_eq!(value["waived"], json!([]));
}

#[test]
fn an_id_two_requirements_share_is_refused_before_a_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    list_board(&mut app, &dir, 120.0, 50.0);
    set_requirements(
        &mut app,
        json!([
            {"id": "size", "kind": "board_size", "max_width_mm": 100, "max_height_mm": 80},
            {"id": "size", "kind": "board_size", "max_width_mm": 200, "max_height_mm": 60},
        ]),
    );
    let project = project_path(&app);
    let reason = refusal(check(&mut app, &project, &["id=size"]));
    assert!(
        reason.contains("more than one requirement has the id `size`"),
        "{reason}"
    );
    assert_eq!(app.document_state.agent_edits.tickets, 0, "no run started");
    let first = report(&mut app, &project, &[]);
    assert_eq!(first["run"], json!(1), "the refused run was not recorded");
}
