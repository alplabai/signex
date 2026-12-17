//! The layout policy rules (#3666) in the project run: the project's rules
//! reach the run through `config_for`, each sheet of the project is checked
//! with the sheet rule of its template, else its size, else `other`, and the
//! net policy findings are filed under the sheet they are on, overrides
//! applied. A loose sheet takes no sheet rule.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;

use signex_net::assemble::{project_graph, project_roots, sheet_key_with};
use signex_types::path_key::CaseFold;
use signex_types::project::{ChannelNaming, ProjectData};
use signex_types::schematic::{Aabb, LabelType, SchematicSheet};

use super::{ProjectErcInput, ProjectErcReport, run_project};
use crate::net_policy::fixtures::{Draw, dir, pt};
use crate::{ErcConfig, RuleKind, Severity, SheetLayout, Violation};

const FOLD: CaseFold = CaseFold::PRESERVE;

/// A project whose rules set `SDA` Direct and three sheet rules: template
/// `wide` 10 mm, size `A3` 7 mm and `other` 4 mm.
const PROJECT: &str = r#"{
  "name": "p",
  "dir": "",
  "schematic_root": "root.snxsch",
  "pcb_file": null,
  "rules": {
    "schema": 3,
    "layout": {
      "net_policies": { "nets": { "SDA": "direct" } },
      "sheet": [
        { "applies": "other", "min_spacing_mm": 4.0 },
        { "applies": { "size": "A3" }, "min_spacing_mm": 7.0 },
        { "applies": { "template": "wide" }, "min_spacing_mm": 10.0 }
      ]
    }
  }
}"#;

fn config() -> ErcConfig {
    let data: ProjectData = serde_json::from_str(PROJECT).expect("the project reads");
    crate::project_rules::config_for(Some(&data), &HashMap::new())
}

/// Two parts 5 mm apart: closer than the template's and the size's rule,
/// further than `other`'s.
fn spaced(mut d: Draw, paper: &str, template: Option<&str>) -> (SchematicSheet, SheetLayout) {
    let u1 = d.part("U1", pt(100.0, 100.0));
    let u2 = d.part("U2", pt(120.0, 100.0));
    d.sheet.paper_size = paper.into();
    d.sheet.page_template = template.map(str::to_string);
    let mut layout = SheetLayout::default();
    layout
        .symbol_bodies
        .insert(u1, Aabb::new(95.0, 95.0, 105.0, 105.0));
    layout
        .symbol_bodies
        .insert(u2, Aabb::new(110.0, 95.0, 120.0, 105.0));
    (d.sheet, layout)
}

fn run(
    sheets: &HashMap<PathBuf, SchematicSheet>,
    project_paths: &HashSet<PathBuf>,
    layouts: HashMap<PathBuf, SheetLayout>,
    overrides: &HashMap<RuleKind, Severity>,
) -> ProjectErcReport {
    let dir = dir();
    let root = dir.join("root.snxsch");
    let graph = project_graph(sheets, Some(&dir), Some(&root), FOLD, |_| {});
    let roots = project_roots(
        sheet_key_with(&root, Some(&dir), FOLD),
        &[],
        &graph,
        Some(&dir),
        FOLD,
    );
    let naming = ChannelNaming::default();
    run_project(ProjectErcInput {
        sheets,
        project_paths,
        graph: &graph,
        roots: &roots,
        base_dir: Some(&dir),
        fold: FOLD,
        dsl_rules: &[],
        config: &config(),
        overrides,
        missing_images: &HashMap::<PathBuf, BTreeSet<(String, String)>>::new(),
        layouts,
        channel_naming: Some(&naming),
        net_waivers: &Default::default(),
        violation_waivers: &[],
    })
}

fn of_kind(list: &[Violation], kind: RuleKind) -> Vec<&Violation> {
    list.iter()
        .filter(|v| v.builtin_kind() == Some(kind))
        .collect()
}

#[test]
fn each_project_sheet_takes_the_sheet_rule_of_its_template_then_size_then_other() {
    let pages = [
        ("root.snxsch", "A4", Some("wide"), Some("10")),
        ("a3.snxsch", "A3", None, Some("7")),
        ("a3_wide.snxsch", "A3 portrait", Some("wide"), Some("10")),
        ("a3_tall.snxsch", "A3 portrait", None, Some("7")),
        ("plain.snxsch", "A4", Some("narrow"), None),
    ];
    let mut sheets = HashMap::new();
    let mut layouts = HashMap::new();
    for (i, (name, paper, template, _)) in pages.iter().enumerate() {
        let (sheet, layout) = spaced(Draw::new(0x100 + i as u128), paper, *template);
        sheets.insert(dir().join(name), sheet);
        layouts.insert(dir().join(name), layout);
    }
    let project_paths: HashSet<PathBuf> = sheets.keys().cloned().collect();
    let report = run(&sheets, &project_paths, layouts, &HashMap::new());
    for (name, _, _, asks) in pages {
        let list = &report.by_path[&dir().join(name)];
        let found = of_kind(list, RuleKind::SheetMinSpacing);
        match asks {
            Some(min) => {
                assert_eq!(found.len(), 1, "{name}: {list:?}");
                assert_eq!(
                    found[0].message,
                    format!("Parts 'U1' and 'U2' are 5.00 mm apart; the sheet rule asks {min} mm")
                );
            }
            None => assert!(found.is_empty(), "{name}: {found:?}"),
        }
    }
}

#[test]
fn a_loose_sheet_takes_no_sheet_rule() {
    let (root, root_layout) = spaced(Draw::new(0x200), "A4", Some("wide"));
    let (loose, loose_layout) = spaced(Draw::new(0x201), "A4", Some("wide"));
    let sheets = HashMap::from([
        (dir().join("root.snxsch"), root),
        (PathBuf::from("/elsewhere/loose.snxsch"), loose),
    ]);
    let layouts = HashMap::from([
        (dir().join("root.snxsch"), root_layout),
        (PathBuf::from("/elsewhere/loose.snxsch"), loose_layout),
    ]);
    let project_paths = HashSet::from([dir().join("root.snxsch")]);
    let report = run(&sheets, &project_paths, layouts, &HashMap::new());
    let root = &report.by_path[&dir().join("root.snxsch")];
    assert_eq!(of_kind(root, RuleKind::SheetMinSpacing).len(), 1);
    let loose = &report.by_path[&PathBuf::from("/elsewhere/loose.snxsch")];
    assert!(of_kind(loose, RuleKind::SheetMinSpacing).is_empty());
}

#[test]
fn a_net_policy_finding_is_filed_under_its_sheet_with_the_override() {
    let mut d = Draw::new(0x300);
    d.part("R1", pt(0.0, 0.0));
    d.wire(pt(0.0, 0.0), pt(10.0, 0.0));
    d.label("SDA", pt(10.0, 0.0), LabelType::Net);
    d.part("R2", pt(50.0, 0.0));
    d.wire(pt(50.0, 0.0), pt(60.0, 0.0));
    d.label("SDA", pt(60.0, 0.0), LabelType::Net);
    let sheets = HashMap::from([(dir().join("root.snxsch"), d.sheet)]);
    let project_paths: HashSet<PathBuf> = sheets.keys().cloned().collect();

    let report = run(&sheets, &project_paths, HashMap::new(), &HashMap::new());
    let list = &report.by_path[&dir().join("root.snxsch")];
    let found = of_kind(list, RuleKind::NetPolicyDirect);
    assert_eq!(found.len(), 1, "{list:?}");
    assert_eq!(found[0].severity, Severity::Warning);

    let overrides = HashMap::from([(RuleKind::NetPolicyDirect, Severity::Error)]);
    let report = run(&sheets, &project_paths, HashMap::new(), &overrides);
    let list = &report.by_path[&dir().join("root.snxsch")];
    assert_eq!(
        of_kind(list, RuleKind::NetPolicyDirect)[0].severity,
        Severity::Error
    );
    assert!(report.fails(Severity::Error));
}
