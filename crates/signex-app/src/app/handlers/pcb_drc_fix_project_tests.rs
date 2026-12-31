//! #4332: `fix_drc` checks a board in the project its target was named
//! through, as `check_drc` does, so the two agree on the rules, the
//! loose-board warning and the rule source when two open projects list the
//! same board. Here the board's tab is in the first project, which lists it;
//! with the tab in the second project, see `board_project_rule_tests` (#4338).

use std::path::PathBuf;

use serde_json::Value;
use signex_types::project::{DrcRuleSet, ProjectRules};

use super::tests::{answer, board, document, run};
use crate::app::Signex;
use crate::app::command::queries::check_drc_tests::{drc_serial, report};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::ProjectId;

const BOARD: &str = "board.snxpcb";

/// The second project's own rule: clearance of 1 mm, wider than the
/// Standard setup's 0.15 mm the first project checks with.
const WIDE: &str = "rule wide on clearance require clearance >= 1mm then warning";

pub(super) fn wide() -> DrcRuleSet {
    DrcRuleSet {
        dsl: Some(WIDE.into()),
        ..DrcRuleSet::default()
    }
}

/// The second project's rule: a clearance no gap on the board misses, so a
/// check that read it would find nothing.
pub(super) const NARROW: &str = "rule narrow on clearance require clearance >= 0.01mm then warning";

/// The board open in its tab, listed by the workspace's project A, which
/// stores [`WIDE`], and by a second project B, which stores [`NARROW`].
/// A target named by the board's path is named through A, the first
/// project that lists it (`DocumentEntry::named_project`).
pub(super) fn two_projects(dir: &tempfile::TempDir) -> (Signex, PathBuf, ProjectId) {
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.machine_rules.drc = Default::default();
    app.document_state.projects[0].data.pcb_file = Some(BOARD.into());
    app.document_state.projects[0].data.rules = Some(ProjectRules {
        drc: wide(),
        ..ProjectRules::default()
    });
    let first = app.document_state.projects[0].id;
    let mut second = app.document_state.projects[0].clone();
    second.id = app.document_state.mint_project_id();
    second.path = dir.path().join("B.snxprj");
    second.data.name = "B".into();
    second.data.rules = Some(ProjectRules {
        drc: DrcRuleSet {
            dsl: Some(NARROW.into()),
            ..DrcRuleSet::default()
        },
        ..ProjectRules::default()
    });
    app.document_state.projects.push(second);
    let path = dir.path().join(BOARD);
    app.open_pcb_tab(path.clone(), BOARD.into(), board(false));
    (app, path, first)
}

fn answered(app: &mut Signex, command: &str, operands: &[&str]) -> Value {
    answer(run(app, command, operands))
}

/// The rule of each finding in `findings`, sorted.
pub(super) fn rules(findings: &Value) -> Vec<String> {
    let mut out: Vec<String> = (findings.as_array().expect("findings").iter())
        .map(|f| f["rule"].as_str().expect("a rule").to_string())
        .collect();
    out.sort();
    out
}

/// Named by the board's path, `fix_drc` and `check_drc` read the same
/// project: the fix acts on that project's rule, what it says remains is
/// what `check_drc` finds afterwards, and the check reads that project's
/// stored rules, not the other project's that lists the same board.
#[test]
fn fix_drc_reads_the_project_its_target_was_named_through() {
    let _serial = drc_serial();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path, first) = two_projects(&dir);
    let named = app.document_state.board_project(&path, None);
    assert_eq!(named.map(|p| p.id), Some(first), "A is the first listed");

    let fixed = answered(&mut app, "fix_drc", &[&document(&path)]);
    let remaining = &fixed["remaining"];
    // check_drc is a query: it runs as the check_drc tests run it.
    let checked = report(&mut app, &path, &[]);
    // The fix acted on the named project's 1 mm rule: B's 0.01 mm rule
    // finds no gap on this board, so a fix that read B would fix nothing.
    assert!(
        rules(&fixed["fixed"]).contains(&"user::wide".to_string()),
        "{fixed}"
    );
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
