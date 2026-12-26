//! #4332: `fix_drc` checks a board in the project its target was named
//! through, as `check_drc` does, so the two agree on the rules, the
//! loose-board warning and the rule source when two open projects list the
//! same board.

use std::path::{Path, PathBuf};

use serde_json::Value;
use signex_types::project::{DrcRuleSet, ProjectRules};

use super::tests::board;
use crate::app::Signex;
use crate::app::command::queries::check_drc_tests::drc_serial;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::ProjectId;
use crate::keymap::AppCommandId;

const BOARD: &str = "board.snxpcb";

/// The second project's own rule: clearance of 1 mm, wider than the
/// Standard setup's 0.15 mm the first project checks with.
const WIDE: &str = "rule wide on clearance require clearance >= 1mm then warning";

fn wide() -> DrcRuleSet {
    DrcRuleSet {
        dsl: Some(WIDE.into()),
        ..DrcRuleSet::default()
    }
}

/// The board open in its tab, listed by the workspace's project A and by a
/// second project B that stores [`WIDE`]; the board's tab is B's, so a
/// target named by the board's path is named through B.
fn two_projects(dir: &tempfile::TempDir) -> (Signex, PathBuf, ProjectId) {
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.machine_rules.drc = Default::default();
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    let mut second = app.document_state.projects[0].clone();
    second.id = app.document_state.mint_project_id();
    second.path = dir.path().join("B.snxprj");
    second.data.name = "B".into();
    second.data.rules = Some(ProjectRules {
        drc: wide(),
        ..ProjectRules::default()
    });
    let id = second.id;
    app.document_state.projects.push(second);
    let path = dir.path().join(BOARD);
    app.open_pcb_tab(path.clone(), BOARD.into(), board(false));
    let tab = (app.document_state.tabs.iter_mut())
        .find(|tab| tab.path == path)
        .expect("the board's tab");
    tab.project_id = Some(id);
    (app, path, id)
}

fn answered(app: &mut Signex, command: &str, operands: &[&str]) -> Value {
    let id = AppCommandId::new(command).expect("a catalog id");
    let args = CommandArgs::parse_operands(&id, operands).expect("operands parse");
    match app.run_operands_settled(&id, &args).0 {
        CommandOutcome::Answered(value) => value,
        other => panic!("{command} not answered: {other:?}"),
    }
}

fn document(path: &Path) -> String {
    format!("document={}", path.display())
}

/// The rule of each finding in `findings`, sorted.
fn rules(findings: &Value) -> Vec<String> {
    let mut out: Vec<String> = (findings.as_array().expect("findings").iter())
        .map(|f| f["rule"].as_str().expect("a rule").to_string())
        .collect();
    out.sort();
    out
}

/// Named through the second project, `fix_drc` and `check_drc` read the
/// same project: what `fix_drc` says remains is what `check_drc` finds
/// afterwards, and the check reads the second project's stored rules.
#[test]
fn fix_drc_reads_the_project_its_target_was_named_through() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path, second) = two_projects(&dir);
    let named = app.document_state.board_project(&path, None);
    assert_ne!(
        named.map(|p| p.id),
        Some(second),
        "B is not the first listed"
    );

    let fixed = answered(&mut app, "fix_drc", &[&document(&path)]);
    let remaining = &fixed["remaining"];
    let checked = answered(&mut app, "check_drc", &[&document(&path)]);
    assert_eq!(checked["rule_set"]["source"], "project", "{checked}");
    assert_eq!(
        checked["rule_set"]["sha256"],
        wide().sha256_hex(),
        "{checked}"
    );
    // The same project, so the same rules and the same completeness (no
    // loose-board warning on either side).
    assert_eq!(
        remaining["complete"].as_bool(),
        checked["incomplete"]
            .as_bool()
            .map(|incomplete| !incomplete),
        "{fixed}\n{checked}"
    );
    assert_eq!(
        rules(&remaining["findings"]),
        rules(&checked["findings"]),
        "{fixed}\n{checked}"
    );
}
