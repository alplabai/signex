//! `LocalLabelMissesGlobalNet` (#4051): a local net label whose name is a
//! power port, power label or Port on another sheet, while its own sheet has
//! none, is told it is a separate net. Judged on the stitched project
//! netlist, through the shared #4046 fixture.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_erc::{
    ErcConfig, ProjectErcInput, RuleId, RuleKind, Severity, Violation,
    project_local_labels_off_global_nets, run_project, run_with_project,
};
use signex_net::SheetKey;
use signex_net::assemble::{project_graph, project_roots, sheet_key_with};
use signex_net::join_cases::label_port_join::{
    self as fixture, CHILD, CHILD_GND, GND, LABEL_R2_2, LABEL_R3_2, Project, SHEET_A, SHEET_B, TOP,
    place_child,
};
use signex_types::path_key::CaseFold;
use signex_types::project::ChannelNaming;
use signex_types::schematic::{
    BlanketPour, Label, LabelType, NoErcDirective, Point, SchDirective, SchematicSheet,
    SelectedKind,
};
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

/// `apart_project` with sheet A replaced by `a`.
fn apart_with(a: SchematicSheet) -> Project {
    Project::of_pages(vec![(SHEET_A, a), (SHEET_B, fixture::port_sheet())])
}

fn primaries(found: &[(SheetKey, Violation)]) -> Vec<Uuid> {
    (found.iter())
        .filter_map(|(_, v)| v.primary.as_ref().map(|p| p.uuid))
        .collect()
}

/// A No-ERC directive on one of sheet A's two GND labels moves the finding
/// to the other; the sheet is still reported.
#[test]
fn no_erc_on_one_of_two_labels_leaves_the_finding_on_the_other() {
    // Both orders: whichever label is visited first, silencing it must not
    // hide the other.
    for (silenced_y, expected) in [(40.0, LABEL_R3_2), (60.0, LABEL_R2_2)] {
        let mut a = fixture::labels_only();
        a.no_erc_directives.push(NoErcDirective::new(
            Uuid::from_u128(0x4051_0200),
            Point::new(35.0, silenced_y),
        ));
        let found = found(&apart_with(a));
        assert_eq!(primaries(&found), [expected], "{found:?}");
    }
    let mut both = fixture::labels_only();
    for (n, y) in [(0x201, 40.0), (0x202, 60.0)] {
        both.no_erc_directives.push(NoErcDirective::new(
            Uuid::from_u128(0x4051_0000 + n),
            Point::new(35.0, y),
        ));
    }
    assert!(found_none(&apart_with(both)));
}

fn found_none(project: &Project) -> bool {
    found(project).is_empty()
}

/// A Blanket that excludes the rule over sheet A's labels silences it; one
/// that excludes another rule does not.
#[test]
fn a_blanket_excluding_the_rule_silences_it() {
    let blanket = |rule: &str| SchDirective::Blanket {
        uuid: Uuid::from_u128(0x4051_0300),
        start: Point::new(30.0, 35.0),
        end: Point::new(40.0, 65.0),
        net_class: None,
        erc_exclusions: vec![rule.to_string()],
        track_width: None,
        pour: BlanketPour::Normal,
        include_edge_nets: false,
        board_pour: None,
        display: Default::default(),
        color: None,
        fill: None,
        line_style: None,
    };
    let rule = RuleId::builtin(RuleKind::LocalLabelMissesGlobalNet);
    let mut a = fixture::labels_only();
    a.directives.push(blanket(rule.as_str()));
    assert!(found_none(&apart_with(a)));
    let mut other = fixture::labels_only();
    other.directives.push(blanket("builtin::unused_pin"));
    assert_eq!(found(&apart_with(other)).len(), 1);
}

/// Sheet A's own GND port inside a Compile Mask carries nothing: the netlist
/// skips it, and so does the rule's own-sheet test.
#[test]
fn a_port_under_a_compile_mask_does_not_carry_the_name() {
    let mut a = fixture::one_sheet();
    a.directives.push(SchDirective::CompileMask {
        uuid: Uuid::from_u128(0x4051_0400),
        start: Point::new(33.0, 18.0),
        end: Point::new(37.0, 22.0),
    });
    let found = found(&apart_with(a));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, SheetKey::new(SHEET_A));
}

/// A GND port on sheet A whose tip only touches a VCC port names no net
/// (`touching_port_conflicts`), so sheet A does not carry GND.
#[test]
fn a_port_that_only_touches_another_value_does_not_carry_the_name() {
    let mut a = fixture::labels_only();
    let tip = Point::new(70.0, 70.0);
    fixture::port(&mut a, Uuid::from_u128(0x4051_0500), "#PWR8", GND, tip);
    fixture::port(&mut a, Uuid::from_u128(0x4051_0501), "#PWR9", "VCC", tip);
    let found = found(&apart_with(a));
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, SheetKey::new(SHEET_A));
}

/// A power label on sheet B carries GND as a power port does.
#[test]
fn a_power_label_on_another_sheet_is_a_carrier() {
    let mut b = fixture::port_sheet();
    b.symbols.retain(|s| !s.is_power);
    b.labels.push(Label::with_id(
        Uuid::from_u128(0x4051_0600),
        GND,
        Point::new(35.0, 20.0),
        LabelType::Power,
    ));
    let project = Project::of_pages(vec![(SHEET_A, fixture::labels_only()), (SHEET_B, b)]);
    let found = found(&project);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].1.message.contains(&format!("'{SHEET_B}'")),
        "{}",
        found[0].1.message
    );
}

/// The child placed twice, one placement wired to the GND net through its
/// sheet entry and one not: the second placement's local GND misses the
/// net, so the child gets one finding (one per sheet and name, whatever the
/// other placement does).
#[test]
fn a_child_missing_the_net_in_one_of_two_placements_warns_once() {
    let mut project = fixture::sheet_entry_project();
    let top = project
        .sheets
        .get_mut(&SheetKey::new(TOP))
        .expect("the top sheet");
    place_child(top, Uuid::from_u128(0x4051_0700), CHILD, 90.0, Vec::new());
    let found = found(&project);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, SheetKey::new(CHILD));
    assert_eq!(primaries(&found), [CHILD_GND]);
}
