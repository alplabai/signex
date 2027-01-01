//! [`run_project`] (#1304): the summary a headless caller gates on, waived
//! findings counted apart, and one memo across the sheets of a run.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_net::assemble::{AssembledGraph, project_graph, project_roots, sheet_key_with};
use signex_types::path_key::CaseFold;
use signex_types::project::{ChannelNaming, ErcWaiver};
use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet, Symbol};
use uuid::Uuid;

use super::{ProjectErcInput, ProjectErcReport, SeverityCounts, run_project};
use crate::{ErcConfig, RuleKind, Severity};

const FOLD: CaseFold = CaseFold::PRESERVE;

fn dir() -> PathBuf {
    Path::new("/proj").to_path_buf()
}

/// A sheet holding part `R1` with no value, the one finding every rule but
/// `PartWithoutValue` turned off leaves.
fn valueless_part() -> SchematicSheet {
    SchematicSheet {
        symbols: vec![Symbol {
            uuid: Uuid::from_u128(0x1304_0001),
            lib_id: "R".to_string(),
            reference: "R1".to_string(),
            position: Point::new(25.4, 25.4),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// Every rule off but `PartWithoutValue`, which is `severity`.
fn only_part_without_value(severity: Severity) -> HashMap<RuleKind, Severity> {
    let mut overrides: HashMap<RuleKind, Severity> =
        RuleKind::ALL.iter().map(|k| (*k, Severity::Off)).collect();
    overrides.insert(RuleKind::PartWithoutValue, severity);
    overrides
}

/// A placement of `child.snxsch`.
fn placement(uuid: u128) -> ChildSheet {
    ChildSheet {
        uuid: Uuid::from_u128(uuid),
        name: "child".to_string(),
        filename: "child.snxsch".to_string(),
        position: Point::new(0.0, 0.0),
        size: (10.0, 10.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: Vec::new(),
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    }
}

/// The run over `sheets` (all the project's, `root.snxsch` the root) with
/// `overrides` and `waivers`.
fn run(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    overrides: &HashMap<RuleKind, Severity>,
    waivers: &[ErcWaiver],
) -> ProjectErcReport {
    let dir = dir();
    let root = dir.join("root.snxsch");
    let graph: AssembledGraph = project_graph(sheets, Some(&dir), Some(&root), FOLD, |_| {});
    let roots = project_roots(
        sheet_key_with(&root, Some(&dir), FOLD),
        &[],
        &graph,
        Some(&dir),
        FOLD,
    );
    let project_paths: HashSet<PathBuf> = sheets.keys().cloned().collect();
    let naming = ChannelNaming::default();
    run_project(ProjectErcInput {
        sheets,
        project_paths: &project_paths,
        graph: &graph,
        roots: &roots,
        base_dir: Some(&dir),
        fold: FOLD,
        dsl_rules: &[],
        config: &ErcConfig::default(),
        overrides,
        missing_images: &HashMap::<PathBuf, BTreeSet<(String, String)>>::new(),
        layouts: HashMap::new(),
        channel_naming: Some(&naming),
        net_waivers: &Default::default(),
        violation_waivers: waivers,
    })
}

fn one_sheet(sheet: SchematicSheet) -> HashMap<PathBuf, SchematicSheet> {
    HashMap::from([(dir().join("root.snxsch"), sheet)])
}

#[test]
fn a_clean_project_fails_at_no_threshold() {
    let mut sheets = one_sheet(SchematicSheet::default());
    sheets.insert(dir().join("page2.snxsch"), SchematicSheet::default());

    let report = run(&sheets, &HashMap::new(), &[]);

    assert_eq!(report.summary.unwaived, SeverityCounts::default());
    assert_eq!(report.summary.waived, SeverityCounts::default());
    assert!(!report.fails(Severity::Info));
    assert_eq!(report.checked[0], 2, "both sheets are checked");
}

#[test]
fn an_unwaived_error_fails_the_run() {
    let sheets = one_sheet(valueless_part());

    let report = run(&sheets, &only_part_without_value(Severity::Error), &[]);

    assert_eq!(report.summary.unwaived.error, 1, "{:?}", report.by_path);
    assert_eq!(report.summary.waived, SeverityCounts::default());
    assert!(report.fails(Severity::Error));
    assert!(!report.fails(Severity::Off), "Off is never reached");
}

#[test]
fn a_waived_error_is_counted_as_waived_and_does_not_fail() {
    let sheets = one_sheet(valueless_part());
    let overrides = only_part_without_value(Severity::Error);
    let first = run(&sheets, &overrides, &[]);
    let finding = first
        .by_path
        .values()
        .flatten()
        .next()
        .expect("the error to waive");
    let key = finding.waiver_key.as_ref().expect("the run stamps the key");
    let waiver =
        crate::waivers::violation::new_waiver(key, &finding.message, "fitted later", "", "")
            .expect("a waivable finding");

    let report = run(&sheets, &overrides, &[waiver]);

    assert_eq!(report.summary.unwaived, SeverityCounts::default());
    assert_eq!(report.summary.waived.error, 1);
    assert_eq!(report.waived_findings.len(), 1);
    assert!(!report.fails(Severity::Error));
    assert!(!report.fails(Severity::Info));
}

#[test]
fn a_warning_fails_only_at_the_warning_threshold() {
    let sheets = one_sheet(valueless_part());

    let report = run(&sheets, &only_part_without_value(Severity::Warning), &[]);

    assert_eq!(report.summary.unwaived.warning, 1, "{:?}", report.by_path);
    assert!(!report.fails(Severity::Error));
    assert!(report.fails(Severity::Warning));
    assert!(report.fails(Severity::Info));
}

/// A sheet reached from two parents (`root` places `left` and `right`, each
/// placing `child`) is projected once in the whole run: a sheet's own run
/// reuses the context it was projected as under a parent, and a parent
/// reuses the context of a sheet whose own run came first.
#[test]
fn a_sheet_reached_from_two_parents_is_projected_once_in_the_run() {
    let dir = dir();
    let parent = |name: &str, uuid: u128| SchematicSheet {
        child_sheets: vec![ChildSheet {
            name: name.to_string(),
            ..placement(uuid)
        }],
        ..Default::default()
    };
    let mut to_left = placement(0x1304_0010);
    to_left.filename = "left.snxsch".to_string();
    let mut to_right = placement(0x1304_0011);
    to_right.filename = "right.snxsch".to_string();
    let root = SchematicSheet {
        child_sheets: vec![to_left, to_right],
        ..Default::default()
    };
    let sheets: HashMap<PathBuf, SchematicSheet> = [
        (dir.join("root.snxsch"), root),
        (dir.join("left.snxsch"), parent("left_child", 0x1304_0012)),
        (dir.join("right.snxsch"), parent("right_child", 0x1304_0013)),
        (dir.join("child.snxsch"), SchematicSheet::default()),
    ]
    .into_iter()
    .collect();

    let report = run(&sheets, &HashMap::new(), &[]);

    assert_eq!(report.projected_sheets, 4);
}

/// #3665: a sheet is checked with the layout handed in for its path, and a
/// sheet with none with an empty layout.
#[test]
fn each_sheet_is_checked_with_its_own_layout() {
    use crate::{HierarchyMemo, LayoutText, SheetLayout};
    use signex_types::schematic::Aabb;

    let dir = dir();
    let root = dir.join("root.snxsch");
    let sheets = one_sheet(valueless_part());
    let graph: AssembledGraph = project_graph(&sheets, Some(&dir), Some(&root), FOLD, |_| {});
    let key = sheet_key_with(&root, Some(&dir), FOLD);
    let symbol = Uuid::from_u128(0x1304_0001);
    let layout = SheetLayout {
        symbol_bodies: [(symbol, Aabb::new(20.0, 20.0, 30.0, 30.0))].into(),
        text_boxes: [(
            (symbol, LayoutText::Reference),
            Aabb::new(20.0, 15.0, 24.0, 18.0),
        )]
        .into(),
        inner_border: Some(Aabb::new(10.0, 10.0, 287.0, 200.0)),
        title_block: Some(Aabb::new(187.0, 168.0, 287.0, 200.0)),
    };
    let mut memo = HierarchyMemo::new();

    let given = super::sheet_context(
        &mut memo,
        &root,
        &sheets[&root],
        &key,
        &graph,
        Some(layout.clone()),
    );
    // The second run reuses the memo's context, which the first run's
    // layout never reached.
    let none = super::sheet_context(&mut memo, &root, &sheets[&root], &key, &graph, None);

    assert_eq!(given.layout, layout);
    assert_eq!(none.layout, SheetLayout::default());
}

/// The context a collision winner shares (projected from `graph.sheets[key]`)
/// is the one the caller's own snapshot projects to.
#[test]
fn a_shared_sheet_context_equals_the_callers_snapshot_projection() {
    use crate::HierarchyMemo;

    let dir = dir();
    let root = dir.join("root.snxsch");
    let parent = SchematicSheet {
        child_sheets: vec![placement(0x1304_0030)],
        ..valueless_part()
    };
    let sheets: HashMap<PathBuf, SchematicSheet> = [
        (root.clone(), parent),
        (dir.join("child.snxsch"), valueless_part()),
    ]
    .into_iter()
    .collect();
    let graph: AssembledGraph = project_graph(&sheets, Some(&dir), Some(&root), FOLD, |_| {});
    let key = sheet_key_with(&root, Some(&dir), FOLD);
    assert_eq!(
        graph.paths.get(&key),
        Some(&root),
        "root takes the shared path"
    );

    let shared = super::sheet_context(
        &mut HierarchyMemo::new(),
        &root,
        &sheets[&root],
        &key,
        &graph,
        None,
    );
    let own = HierarchyMemo::new().context_for(
        &sheets[&root],
        Some(&key),
        &graph.resolved,
        &graph.sheets,
    );

    assert_eq!(format!("{shared:?}"), format!("{own:?}"));
}

/// A child-space finding re-filed under its child sheet is sorted into that
/// sheet's list, not appended after the child's own findings.
#[test]
fn a_refiled_child_finding_is_sorted_into_the_child_list() {
    use signex_types::schematic::{Label, LabelType};

    let dir = dir();
    let root = SchematicSheet {
        child_sheets: vec![placement(0x1304_0020)],
        ..Default::default()
    };
    // The child's own Info finding, and a hierarchical label the root's
    // sheet symbol does not expose: a Warning the root's run files in the
    // child's space.
    let mut child = valueless_part();
    child.labels.push(Label::new(
        "X",
        Point::new(50.8, 50.8),
        LabelType::Hierarchical,
    ));
    let sheets: HashMap<PathBuf, SchematicSheet> = [
        (dir.join("root.snxsch"), root),
        (dir.join("child.snxsch"), child),
    ]
    .into_iter()
    .collect();
    let mut overrides = only_part_without_value(Severity::Info);
    overrides.insert(RuleKind::BadHierSheetPin, Severity::Warning);

    let report = run(&sheets, &overrides, &[]);

    let rules: Vec<Option<RuleKind>> = report.by_path[&dir.join("child.snxsch")]
        .iter()
        .map(|v| v.builtin_kind())
        .collect();
    assert_eq!(
        rules,
        [
            Some(RuleKind::BadHierSheetPin),
            Some(RuleKind::PartWithoutValue)
        ]
    );
}
