//! #4095 (hkngln's comment): a board with no outline and a real copper
//! violation, through `check_drc` and Run DRC. Both keep the copper
//! findings, add the missing-outline finding and name the edge rules left
//! unchecked. Waiving the finding leaves the gap, which still reaches the
//! layout plan's Checks stage (#4093); an outline set by `set_board_outline`
//! (#4092) clears it only once a check runs again.

use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_drc::ViolationKind;
use signex_drc_dsl::fixture::BaseRule;

use super::check_drc_tests::{
    BOARD, open_board, report, rules_and_items, run_drc, run_drc_rules_and_items, sample_board,
    write_board,
};
use crate::app::Signex;
use crate::app::command::project_name_tests::project_app;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::keymap::AppCommandId;

const PART_RULE: &str = "builtin::part_outside_board";
const FINDING_RULE: &str = "builtin::missing_board_outline";
/// What the gap says, up to the rules it names.
const GAP: &str = "the board has no outline, so these edge rules were not checked";

/// The sample board (a clearance and a short between tracks) with the two
/// parts of the courtyard fixture, and no outline, open in its project.
fn outline_app(dir: &tempfile::TempDir) -> (Signex, PathBuf) {
    let mut app = project_app(dir);
    // The built-in rules alone: no written edge rule.
    app.document_state.machine_rules.drc = Default::default();
    let path = dir.path().join(BOARD);
    let mut board = sample_board();
    board.footprints = BaseRule::Courtyard.board(false).footprints;
    // The sample board has an outline for the other checks; this one is
    // about a board without.
    board.outline.clear();
    assert!(board.outline.is_empty());
    write_board(&path, board);
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    open_board(&mut app, &path);
    (app, path)
}

fn plain(text: &str) -> String {
    text.replace(['\u{2068}', '\u{2069}'], "")
}

/// The rules of a check report's open findings.
fn finding_rules(report: &Value) -> Vec<String> {
    (report["findings"].as_array().expect("findings").iter())
        .filter_map(|f| f["rule"].as_str().map(str::to_string))
        .collect()
}

/// The check report's warning that names the unchecked edge rules.
fn gap_warning(report: &Value) -> Option<String> {
    (report["warnings"].as_array().expect("warnings").iter())
        .filter_map(|w| w.as_str().map(plain))
        .find(|w| w.contains(GAP))
}

/// The command `id` on the board at `path` with `operands`, settled.
fn command(app: &mut Signex, id: &str, path: &Path, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let document = format!("document={}", path.display());
    let mut texts = vec![document.as_str()];
    texts.extend_from_slice(operands);
    let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

/// `layout_plan_status` of the board at `path`.
fn plan(app: &mut Signex, path: &Path) -> Value {
    let id = AppCommandId::new("layout_plan_status").expect("a catalog id");
    let document = format!("document={}", path.display());
    let args = CommandArgs::parse_operands(&id, &[&document]).expect("operands parse");
    match app.run_headless_command_in_test(&id, args).0 {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("not answered: {other:?}"),
    }
}

fn checks_stage(plan: &Value) -> &Value {
    let stage = &plan["stages"][3];
    assert_eq!(stage["stage"], "checks", "{plan}");
    stage
}

fn names_the_gap(stage: &Value) -> bool {
    (stage["reasons"].as_array().expect("reasons").iter())
        .filter_map(Value::as_str)
        .any(|reason| reason.contains(GAP) && reason.contains(PART_RULE))
}

#[test]
fn no_outline_keeps_the_copper_findings_and_its_gap_outlives_a_waiver() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = outline_app(&dir);

    // Both entry points: the copper findings stay, the outline finding is
    // added, and the unchecked edge rule is named.
    let checked = report(&mut app, &path, &[]);
    let rules = finding_rules(&checked);
    for rule in ["builtin::short", "builtin::clearance", FINDING_RULE] {
        assert!(rules.iter().any(|r| r == rule), "{rule}: {checked}");
    }
    let gap = gap_warning(&checked).expect("check_drc names the gap");
    assert!(gap.contains(PART_RULE), "{gap}");
    assert_eq!(checked["incomplete"], true, "{checked}");
    let ran = run_drc(&mut app, &path);
    assert_eq!(rules_and_items(&checked), run_drc_rules_and_items(&ran));
    assert_eq!(ran.count(ViolationKind::MissingBoardOutline), 1);
    assert_eq!(ran.edge_rules_unchecked, [PART_RULE]);
    let panel = app.pcb_drc_panel().expect("the board's panel");
    assert!(panel.outline_missing, "{panel:?}");

    // Waive the outline finding: it moves to `waived`, the gap stays, in
    // the check's report and in the layout plan's Checks stage.
    let key = (checked["findings"].as_array().unwrap().iter())
        .find(|f| f["rule"] == FINDING_RULE)
        .and_then(|f| f["evidence"]["waiver_key"].as_str())
        .expect("its waiver key")
        .to_string();
    let id = format!("id={key}");
    let waived = command(
        &mut app,
        "waive_drc_violation",
        &path,
        &[id.as_str(), "text=outline comes later"],
    );
    assert!(matches!(waived, CommandOutcome::Answered(_)), "{waived:?}");
    let after_waiver = report(&mut app, &path, &[]);
    assert!(
        finding_rules(&after_waiver)
            .iter()
            .all(|r| r != FINDING_RULE),
        "{after_waiver}"
    );
    assert_eq!(
        after_waiver["waived"][0]["finding"]["rule"], FINDING_RULE,
        "{after_waiver}"
    );
    assert!(gap_warning(&after_waiver).is_some(), "{after_waiver}");
    let status = plan(&mut app, &path);
    assert_eq!(status["drc_current"], true, "{status}");
    let stage = checks_stage(&status);
    assert_eq!(stage["state"], "failing", "{status}");
    assert!(names_the_gap(stage), "{status}");

    // An outline set: the run before it is not current, so the plan reads
    // no gap and no pass until a check runs; then the gap is gone and the
    // copper findings remain.
    let set = command(
        &mut app,
        "set_board_outline",
        &path,
        &["start=-100,-100", "end=100,100"],
    );
    assert!(matches!(set, CommandOutcome::Answered(_)), "{set:?}");
    let status = plan(&mut app, &path);
    assert_eq!(status["drc_current"], false, "{status}");
    assert!(!names_the_gap(checks_stage(&status)), "{status}");
    assert_ne!(checks_stage(&status)["state"], "done", "{status}");
    let rechecked = report(&mut app, &path, &[]);
    assert_eq!(gap_warning(&rechecked), None, "{rechecked}");
    let rules = finding_rules(&rechecked);
    assert!(rules.iter().all(|r| r != FINDING_RULE), "{rechecked}");
    assert!(rules.iter().any(|r| r == "builtin::short"), "{rechecked}");
    let status = plan(&mut app, &path);
    assert_eq!(status["drc_current"], true, "{status}");
    assert!(!names_the_gap(checks_stage(&status)), "{status}");
}
