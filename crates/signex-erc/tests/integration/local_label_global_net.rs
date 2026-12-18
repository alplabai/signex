//! `LocalLabelMissesGlobalNet` (#4051): a local net label whose name is a
//! power port, power label or Port on another sheet, while its own sheet has
//! none, is told it is a separate net. Judged on the stitched project
//! netlist, through the shared #4046 fixture.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_erc::{
    ErcConfig, ProjectErcInput, RuleKind, Severity, Violation,
    project_local_labels_off_global_nets, run_project, run_with_project,
};
use signex_net::SheetKey;
use signex_net::assemble::{project_graph, project_roots, sheet_key_with};
use signex_net::test_support::label_port_join::{
    self as fixture, CHILD, CHILD_GND, Project, SHEET_A, SHEET_B, TOP, place_child,
};
use signex_types::path_key::CaseFold;
use signex_types::project::ChannelNaming;
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet, SelectedKind};
use uuid::Uuid;

fn found(project: &Project) -> Vec<(SheetKey, Violation)> {
    project_local_labels_off_global_nets(&project.graph())
}

#[test]
fn a_local_label_with_the_port_only_on_another_sheet_warns_once() {
    let found = found(&fixture::apart_project());
    assert_eq!(
        found.len(),
        1,
        "two labels of one name, one finding: {found:?}"
    );
    let (sheet, v) = &found[0];
    assert_eq!(sheet, &SheetKey::new(SHEET_A));
    assert_eq!(v.rule, RuleKind::LocalLabelMissesGlobalNet);
    assert_eq!(v.severity, Severity::Warning);
    assert!(
        v.message.contains("'GND'") && v.message.contains(&format!("'{SHEET_B}'")),
        "{}",
        v.message
    );
    assert_eq!(
        v.primary.as_ref().map(|p| p.kind),
        Some(SelectedKind::Label)
    );
}

#[test]
fn a_local_label_beside_its_sheets_own_port_is_quiet() {
    assert!(found(&fixture::joined_project()).is_empty());
}

#[test]
fn a_local_label_on_the_named_net_through_a_sheet_entry_is_quiet() {
    assert!(found(&fixture::sheet_entry_project()).is_empty());
}

#[test]
fn a_sheet_placed_twice_warns_once() {
    let found = found(&fixture::twice_placed_project());
    assert_eq!(found.len(), 1, "{found:?}");
    let (sheet, v) = &found[0];
    assert_eq!(sheet, &SheetKey::new(CHILD));
    assert_eq!(v.primary.as_ref().map(|p| p.uuid), Some(CHILD_GND));
    assert!(v.message.contains(&format!("'{TOP}'")), "{}", v.message);
}

/// The project run files the finding under the label's sheet, and an Off
/// override drops it.
#[test]
fn the_project_run_reports_it_under_the_labels_sheet() {
    let dir = Path::new("/proj");
    let project = fixture::apart_project();
    let sheets: HashMap<PathBuf, SchematicSheet> = (project.sheets.iter())
        .map(|(key, sheet)| (dir.join(key.as_str()), sheet.clone()))
        .collect();
    let (a, b) = (dir.join(SHEET_A), dir.join(SHEET_B));
    let fold = CaseFold::PRESERVE;
    let graph = project_graph(&sheets, Some(dir), Some(&a), fold, |_| {});
    let roots = project_roots(
        sheet_key_with(&a, Some(dir), fold),
        std::slice::from_ref(&b),
        &graph,
        Some(dir),
        fold,
    );
    let project_paths: HashSet<PathBuf> = sheets.keys().cloned().collect();
    let naming = ChannelNaming::default();
    let run = |overrides: &HashMap<RuleKind, Severity>| {
        let report = run_project(ProjectErcInput {
            sheets: &sheets,
            project_paths: &project_paths,
            graph: &graph,
            roots: &roots,
            base_dir: Some(dir),
            fold,
            dsl_rules: &[],
            config: &ErcConfig::default(),
            overrides,
            missing_images: &HashMap::<PathBuf, BTreeSet<(String, String)>>::new(),
            layouts: HashMap::new(),
            channel_naming: Some(&naming),
            net_waivers: &Default::default(),
            violation_waivers: &[],
        });
        let of = |path: &PathBuf| {
            (report.by_path.get(path).into_iter().flatten())
                .filter(|v| v.rule == RuleKind::LocalLabelMissesGlobalNet)
                .count()
        };
        (of(&a), of(&b))
    };
    assert_eq!(run(&HashMap::new()), (1, 0));
    let off = HashMap::from([(RuleKind::LocalLabelMissesGlobalNet, Severity::Off)]);
    assert_eq!(run(&off), (0, 0));
}

fn local(text: &str, label_type: LabelType, n: u128) -> Label {
    Label::with_id(
        Uuid::from_u128(0x4051_0000 + n),
        text,
        Point::new(10.0, 10.0 + n as f64 * 5.0),
        label_type,
    )
}

/// `top` with local `SDA`, placing `a.snxsch` with `child_labels`.
fn sda_project(child_labels: Vec<Label>) -> Project {
    let mut top = SchematicSheet {
        labels: vec![local("SDA", LabelType::Net, 1)],
        ..Default::default()
    };
    place_child(
        &mut top,
        Uuid::from_u128(0x4051_0100),
        "a.snxsch",
        60.0,
        Vec::new(),
    );
    let child = SchematicSheet {
        labels: child_labels,
        ..Default::default()
    };
    Project::of_hierarchy("top", top, vec![("a.snxsch", child)])
}

fn other_sheets_findings(project: &Project) -> Vec<Violation> {
    let top = SheetKey::new("top");
    run_with_project(
        &project.sheets[&top],
        Some(&top),
        &project.resolved,
        &project.sheets,
    )
    .into_iter()
    .filter(|v| v.rule == RuleKind::LocalLabelNameOnOtherSheets)
    .collect()
}

/// `LocalLabelNameOnOtherSheets` keeps every case it reported: a local `SDA`
/// on two sheets still warns, and the new rule adds nothing there (no global
/// `SDA` anywhere).
#[test]
fn local_label_name_on_other_sheets_still_reports_its_cases() {
    let project = sda_project(vec![local("SDA", LabelType::Net, 2)]);
    assert_eq!(other_sheets_findings(&project).len(), 1);
    assert!(found(&project).is_empty());
}

/// Where a Port on the other sheet keeps `LocalLabelNameOnOtherSheets` quiet
/// (as before), the top's local `SDA` still misses that Port's net, and the
/// new rule says so; the child's own local `SDA` joins its Port and is quiet.
#[test]
fn a_port_that_silences_the_name_rule_is_reported_by_the_net_rule() {
    let project = sda_project(vec![
        local("SDA", LabelType::Net, 2),
        local("SDA", LabelType::Global, 3),
    ]);
    assert!(other_sheets_findings(&project).is_empty());
    let found = found(&project);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, SheetKey::new("top"));
}
