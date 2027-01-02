//! #4259: the design rule check status a Generate states, from the board's
//! last check: its counts while the board, its net classes and the rules
//! are as the check saw them, else not checked.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use pcb_geom::PointNm;
use signex_drc::{DrcReport, DrcRules, Violation, ViolationKind};
use signex_types::output_job::{DrcStatus, RulesSource};
use signex_types::project::ProjectRules;

use super::last_drc_status;
use crate::app::Signex;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::DrcInput;

pub(crate) fn clearance(n: i64) -> Violation {
    Violation {
        kind: ViolationKind::Clearance,
        items: Vec::new(),
        nets: (1, 2),
        layers: 1,
        at: PointNm::new(n * 1_000_000, 0),
        measured_nm: 100_000,
        required_nm: 200_000,
        keepout: None,
        rule: None,
        length_group: None,
        courtyard: None,
    }
}

fn report(violations: Vec<Violation>) -> DrcReport {
    DrcReport {
        rules: DrcRules::new(200_000),
        violations,
        skipped: Vec::new(),
        skipped_keepouts: Vec::new(),
        skipped_drawings: Vec::new(),
        edge_unchecked: None,
        failed_fills: Vec::new(),
        unbuildable_pads: Vec::new(),
        unbuildable_openings: Vec::new(),
        unmeasured_lengths: Vec::new(),
        pending_strings: 0,
        stale_stock_lands: Vec::new(),
        unknown_layers: Vec::new(),
        mask_strings: Vec::new(),
        source_fills: Vec::new(),
    }
}

/// An app with a board open at `dir/file`, named by the project when
/// `listed`, else loose.
pub(crate) fn app_with_board(dir: &Path, file: &str, listed: bool) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    if listed {
        app.document_state.projects[0].data.pcb_file = Some(file.into());
    }
    let path = dir.join(file);
    let board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    app.open_pcb_tab(path.clone(), file.into(), board);
    (app, path)
}

/// A finished check of `path` that found `violations`, under the rules the
/// board's check applies now.
pub(crate) fn checked(app: &mut Signex, path: &Path, violations: Vec<Violation>) {
    let revision = app.board_revision(path);
    let docs = &app.document_state;
    let rules = docs.checked_drc_rules_of(docs.board_project(path, None));
    let drc = &mut app.document_state.pcb_drc;
    let generation = drc.begin(DrcInput {
        path: path.to_path_buf(),
        revision,
        net_classes: Vec::new(),
        rules: Some(rules),
    });
    let done = drc.finish(
        generation,
        report(violations),
        BTreeMap::new(),
        SystemTime::now(),
    );
    assert!(done, "the check lands");
}

#[test]
fn a_board_never_checked_states_not_checked() {
    let dir = tempfile::tempdir().unwrap();
    let (app, path) = app_with_board(dir.path(), "board.snxpcb", true);
    assert_eq!(last_drc_status(&app, &path), DrcStatus::NotChecked);
}

#[test]
fn the_last_check_states_its_counts_and_the_project_rules() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path(), "board.snxpcb", true);
    app.document_state.projects[0].data.rules = Some(ProjectRules::default());

    checked(&mut app, &path, Vec::new());
    let DrcStatus::Checked(clean) = last_drc_status(&app, &path) else {
        panic!("a check that ran is stated")
    };
    assert!(clean.counts.is_clean(), "{clean:?}");
    assert_eq!(clean.rules.source, RulesSource::Project);

    checked(&mut app, &path, vec![clearance(1), clearance(2)]);
    let failing = last_drc_status(&app, &path);
    assert_eq!(failing.word(), "Failing");
    let DrcStatus::Checked(failing) = failing else {
        unreachable!("checked")
    };
    assert_eq!(failing.counts.errors, 2, "{failing:?}");
}

/// (a): an edit of the project's rules after the check makes it not the
/// board's check any more.
#[test]
fn a_project_rules_edit_after_the_check_states_not_checked() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path(), "board.snxpcb", true);
    app.document_state.projects[0].data.rules = Some(ProjectRules::default());
    checked(&mut app, &path, Vec::new());
    assert_eq!(last_drc_status(&app, &path).word(), "Clean");

    let rules = app.document_state.projects[0].data.rules.as_mut();
    rules.expect("stored rules").drc.dsl = Some("(rule tight (constraint clearance 0.3mm))".into());

    assert_eq!(last_drc_status(&app, &path), DrcStatus::NotChecked);
}

/// #4536 review point 2: a project whose stored rules this build cannot
/// read is checked with this machine's profile; the check says so and
/// counts it as an item not checked, as `signex-batch` counts it, so the
/// files never state `Clean` with nothing not checked. The same project
/// with no rules section at all is clean (the control).
#[test]
fn unreadable_project_rules_state_an_item_not_checked() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path(), "board.snxpcb", true);
    checked(&mut app, &path, Vec::new());
    assert_eq!(last_drc_status(&app, &path).word(), "Clean", "control");

    let project = &mut app.document_state.projects[0].data;
    project.rules = None;
    project.unknown = serde_json::from_value(serde_json::json!({
        "rules": {"schema": 99, "drc": {}}
    }))
    .expect("unknown keys");
    assert!(project.has_unreadable_rules(), "fixture");

    let DrcStatus::Checked(status) = last_drc_status(&app, &path) else {
        panic!("the machine's rules did not change: the check still holds")
    };
    assert_eq!(status.rules.source, RulesSource::MachineProfile);
    assert_eq!(status.counts.errors, 0, "{status:?}");
    assert_eq!(status.counts.not_checked, 1, "{status:?}");
    assert!(!status.counts.is_clean());
    let project = app.document_state.board_project(&path, None);
    let mut rule_set = serde_json::Map::new();
    let warnings = super::pcb_drc_check::drc_leading_warnings(&app, project, &mut rule_set);
    assert_eq!(warnings, [app.unreadable_rules_note()]);
}

/// (a): a board no project names is checked under this machine's rule
/// profile; an edit of that profile after the check states not checked.
/// Its check ran without net classes, which Validate counts as an item not
/// checked, so it is not clean either.
#[test]
fn a_loose_board_follows_the_machine_profile() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path(), "loose.snxpcb", false);
    checked(&mut app, &path, Vec::new());
    let DrcStatus::Checked(loose) = last_drc_status(&app, &path) else {
        panic!("a check that ran is stated")
    };
    assert_eq!(loose.rules.source, RulesSource::MachineProfile);
    assert_eq!(loose.counts.errors, 0, "{loose:?}");
    assert!(
        loose.counts.not_checked >= 1,
        "the loose board note: {loose:?}"
    );

    app.document_state.machine_rules.drc.dsl =
        Some("(rule tight (constraint clearance 0.3mm))".into());

    assert_eq!(last_drc_status(&app, &path), DrcStatus::NotChecked);
}
