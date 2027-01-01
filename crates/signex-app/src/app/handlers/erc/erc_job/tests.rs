//! How `run_erc_job` wires up the project-wide passes (#1061, #1286, #2656):
//! the passes themselves are tested with `signex_erc::run_project`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use signex_erc::{RuleKind, Violation};
use signex_types::schematic::{
    ChildSheet, FillType, Label, LabelType, Point, SchematicSheet, SheetPin, Wire,
};
use uuid::Uuid;

use super::{ErcRunInputs, run_erc_job};
use crate::app::state::scope::CaseFold;

fn pt(x: f64, y: f64) -> Point {
    Point::new(x, y)
}

fn label(text: &str, at: Point, label_type: LabelType) -> Label {
    Label {
        ..Label::new(text, at, label_type)
    }
}

/// A pin-less wire `(0,0)-(10,0)` carrying the given labels at its two ends.
fn named_wire(left: (&str, LabelType), right: (&str, LabelType)) -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    sheet.wires.push(Wire {
        start: pt(0.0, 0.0),
        end: pt(10.0, 0.0),
        ..Default::default()
    });
    sheet.labels.push(label(left.0, pt(0.0, 0.0), left.1));
    sheet.labels.push(label(right.0, pt(10.0, 0.0), right.1));
    sheet
}

fn child_with_pin(filename: &str, pin: &str) -> ChildSheet {
    ChildSheet {
        uuid: Uuid::nil(),
        name: "child".to_string(),
        filename: filename.to_string(),
        position: pt(0.0, 0.0),
        size: (10.0, 10.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![SheetPin {
            uuid: Uuid::nil(),
            name: pin.to_string(),
            direction: String::new(),
            position: pt(0.0, 0.0),
            rotation: 0.0,
            auto_generated: false,
            user_moved: false,
            font: Default::default(),
        }],
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    }
}

fn multi_names(list: &[Violation]) -> Vec<&Violation> {
    list.iter()
        .filter(|v| v.builtin_kind() == Some(RuleKind::NetMultipleNames))
        .collect()
}

/// `root.snxsch` (local `ROOT`, sheet pin `SDA` to `child.snxsch`); the child
/// names its side Hierarchical `SDA` and Global `BUS`, which wins; the open
/// tab `Child.snxsch` is a different file whose key folds onto the child's.
fn colliding_job() -> (ErcRunInputs, PathBuf, PathBuf, PathBuf) {
    let dir = Path::new("/proj").to_path_buf();
    let (root_path, child_path, loose_path) = (
        dir.join("root.snxsch"),
        dir.join("child.snxsch"),
        dir.join("Child.snxsch"),
    );
    let mut root = named_wire(("ROOT", LabelType::Net), ("ROOT", LabelType::Net));
    root.child_sheets
        .push(child_with_pin("child.snxsch", "SDA"));
    let child = named_wire(("SDA", LabelType::Hierarchical), ("BUS", LabelType::Global));
    let loose = named_wire(
        ("A", LabelType::Hierarchical),
        ("B", LabelType::Hierarchical),
    );
    let open: crate::app::project_sheets::OpenSheets = [
        (root_path.clone(), root),
        (child_path.clone(), child),
        (loose_path.clone(), loose),
    ]
    .into_iter()
    .collect();
    let inputs = ErcRunInputs {
        tab_paths: open.keys().cloned().collect(),
        open,
        pages: Vec::new(),
        root: Some(root_path.clone()),
        project_dir: Some(dir),
        overrides: HashMap::new(),
        rule_set: signex_output::ErcReportRuleSet {
            profile_name: None,
            sha256: String::new(),
            rule_source: None,
            rule_source_note: None,
        },
        config: signex_erc::ErcConfig::default(),
        net_waivers: Default::default(),
        violation_waivers: Vec::new(),
        channel_naming: Default::default(),
        fold: CaseFold::FOLD,
        images: Default::default(),
        templates: Default::default(),
    };
    (inputs, root_path, child_path, loose_path)
}

/// A one-pin part `R1` at the origin, for a net the netlist exports.
fn with_one_pin_part(mut sheet: SchematicSheet) -> SchematicSheet {
    use signex_types::schematic::{LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Symbol};
    let lib: LibSymbol = serde_json::from_value(serde_json::json!({"id": "P"})).expect("lib");
    let pin = Pin {
        direction: PinDirection::Passive,
        shape_style: PinShapeStyle::Plain,
        inside_mark: None,
        position: pt(0.0, 0.0),
        rotation: 0.0,
        length: 0.0,
        name: String::new(),
        number: "1".to_string(),
        visible: true,
        name_visible: true,
        number_visible: true,
    };
    let pins = vec![LibPin {
        unit: 0,
        body_style: 1,
        pin,
    }];
    sheet
        .lib_symbols
        .insert("P".to_string(), LibSymbol { pins, ..lib });
    sheet.symbols.push(Symbol {
        uuid: Uuid::now_v7(),
        lib_id: "P".to_string(),
        reference: "R1".to_string(),
        position: pt(0.0, 0.0),
        ..Default::default()
    });
    sheet
}

/// A root placing `child.snxsch` as `Repeat(CH, 1, 2)`; the child's one wire
/// has a part and the Hierarchical names `FB` and `SENSE`.
fn repeated_job() -> (ErcRunInputs, PathBuf) {
    let (mut inputs, ..) = colliding_job();
    let dir = Path::new("/proj");
    let (root_path, child_path) = (dir.join("root.snxsch"), dir.join("child.snxsch"));
    let mut placement = child_with_pin("child.snxsch", "UNUSED");
    placement.name = "Repeat(CH, 1, 2)".to_string();
    placement.uuid = Uuid::from_u128(0x2740);
    placement.pins.clear();
    let root = SchematicSheet {
        child_sheets: vec![placement],
        ..Default::default()
    };
    let child = with_one_pin_part(named_wire(
        ("FB", LabelType::Hierarchical),
        ("SENSE", LabelType::Hierarchical),
    ));
    let open: crate::app::project_sheets::OpenSheets =
        [(root_path.clone(), root), (child_path.clone(), child)]
            .into_iter()
            .collect();
    inputs.tab_paths = open.keys().cloned().collect();
    inputs.open = open;
    inputs.root = Some(root_path);
    (inputs, child_path)
}

/// #2740: the run reads the project's saved channel naming. The net count
/// does not depend on a name; it is pinned so the named stitch counts each
/// channel's net.
#[test]
fn the_job_reports_channel_nets_by_the_saved_naming() {
    let (mut inputs, child_path) = repeated_job();
    inputs.channel_naming = signex_types::project::ChannelNaming {
        net_format: "${Channel}_${Net}".to_string(),
        ..Default::default()
    }
    .into();

    let outcome = run_erc_job(inputs);

    let filed = multi_names(&outcome.by_path[&child_path]);
    assert_eq!(filed.len(), 1, "{filed:?}");
    assert!(
        filed[0].message.contains("the netlist uses 'CH1_FB'"),
        "{}",
        filed[0].message
    );
    assert_eq!(outcome.checked[2], 2, "one net per channel");
}

/// #2740: with the saved naming unreadable the run still checks the sheets,
/// says why, and names no exported channel net it cannot know.
#[test]
fn an_unreadable_naming_claims_no_exported_channel_net_name() {
    let (mut inputs, child_path) = repeated_job();
    inputs.channel_naming = crate::app::saved_channel_naming::SavedChannelNaming::unreadable();

    let outcome = run_erc_job(inputs);

    let filed = multi_names(&outcome.by_path[&child_path]);
    assert_eq!(filed.len(), 1, "{filed:?}");
    assert!(
        !filed[0].message.contains("the netlist uses"),
        "{}",
        filed[0].message
    );
    let banner = signex_i18n::I18n::en_us_ref()
        .message_plain(signex_i18n::ids::DIALOG_SCHEMATIC_DESIGN_UNREADABLE, &[]);
    assert!(
        outcome.warnings.iter().any(|w| w.contains(&banner)),
        "{:?}",
        outcome.warnings
    );
    assert_eq!(outcome.checked[2], 2, "the count needs no name");
}

#[test]
fn the_job_files_the_project_finding_under_the_path_the_graph_read() {
    let (inputs, root, child, loose) = colliding_job();

    let outcome = run_erc_job(inputs);

    let filed = multi_names(&outcome.by_path[&child]);
    assert_eq!(filed.len(), 1, "{filed:?}");
    assert!(filed[0].message.contains("'BUS'"), "{}", filed[0].message);
    assert!(
        filed[0].message.contains("'ROOT'"),
        "the root's name is listed"
    );
    assert!(multi_names(&outcome.by_path[&root]).is_empty());
    // The colliding tab is not the sheet the graph holds: its own finding stays.
    let kept = multi_names(&outcome.by_path[&loose]);
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(
        kept[0].message.contains("on this sheet"),
        "{}",
        kept[0].message
    );
}

/// A sheet holding unit `unit` of `U1`, a two-unit `LM358`.
fn sheet_with_unit(unit: u32) -> signex_types::schematic::SchematicSheet {
    use signex_types::schematic::{FillType, Graphic, LibGraphic, LibSymbol, Symbol};
    let lib: LibSymbol =
        serde_json::from_value(serde_json::json!({"id": "Amplifier:LM358"})).expect("lib symbol");
    let graphic = |unit| LibGraphic {
        unit,
        body_style: 1,
        graphic: Graphic::Polyline {
            points: Vec::new(),
            width: 0.0,
            fill: FillType::default(),
        },
        authored_fill: None,
    };
    let mut sheet = signex_types::schematic::SchematicSheet {
        paper_size: "A4".into(),
        symbols: vec![Symbol {
            uuid: Uuid::now_v7(),
            lib_id: "Amplifier:LM358".into(),
            reference: "U1".into(),
            unit,
            position: pt(25.4, 25.4),
            ..Default::default()
        }],
        ..Default::default()
    };
    sheet.lib_symbols.insert(
        "Amplifier:LM358".into(),
        LibSymbol {
            graphics: vec![graphic(1), graphic(2)],
            ..lib
        },
    );
    sheet
}

#[test]
fn the_units_pass_spans_the_project_only_not_loose_tabs() {
    let root_path = Path::new("/proj/root.snxsch").to_path_buf();
    let loose_path = Path::new("/elsewhere/other.snxsch").to_path_buf();
    let open: crate::app::project_sheets::OpenSheets = [
        (root_path.clone(), sheet_with_unit(1)),
        (loose_path.clone(), sheet_with_unit(2)),
    ]
    .into_iter()
    .collect();
    let (mut inputs, ..) = colliding_job();
    inputs.tab_paths = open.keys().cloned().collect();
    inputs.open = open;
    inputs.root = Some(root_path.clone());
    let outcome = run_erc_job(inputs);
    let units = |p: &PathBuf| -> Vec<String> {
        outcome.by_path[p]
            .iter()
            .filter(|v| v.builtin_kind() == Some(RuleKind::UnitsNotPlaced))
            .map(|v| v.message.clone())
            .collect()
    };
    // The loose tab's unit 2 belongs to another design: it neither completes
    // the project's U1 nor loses its own per-sheet finding.
    assert_eq!(units(&root_path).len(), 1, "{:?}", units(&root_path));
    assert!(units(&root_path)[0].ends_with("unit 2"));
    assert_eq!(units(&loose_path).len(), 1);
    assert!(units(&loose_path)[0].ends_with("unit 1"));
}

/// A wire `(0,0)-(10,0)` with uuid `wire`, Global `VBUS` and a one-pin part,
/// carrying `directives`.
fn vbus_sheet(
    wire: u128,
    directives: Vec<signex_types::schematic::SchDirective>,
) -> SchematicSheet {
    let mut sheet = with_one_pin_part(named_wire(
        ("VBUS", LabelType::Global),
        ("VBUS", LabelType::Global),
    ));
    sheet.wires[0].uuid = Uuid::from_u128(wire);
    sheet.directives = directives;
    sheet
}

fn parameters(n: u128, class: &str) -> signex_types::schematic::SchDirective {
    signex_types::schematic::SchDirective::NetParameters {
        uuid: Uuid::from_u128(n),
        position: pt(5.0, 0.0),
        net_class: Some(class.into()),
        diff_pair_class: None,
        rules: Default::default(),
        show_on_flag: false,
        display: Default::default(),
        color: None,
        direction: Default::default(),
    }
}

fn class_conflicts(list: &[Violation]) -> Vec<&Violation> {
    list.iter()
        .filter(|v| v.builtin_kind() == Some(RuleKind::NetClassConflict))
        .collect()
}

/// #2656: the child gives global `VBUS` class POWER, the root SIGNAL, with a
/// SW_NODE Blanket under its flag. The netlist reads the sheets in key order,
/// so the child's POWER wins. The job reports both root directives as
/// overridden by it, the Blanket once (the root's own finding against its
/// SIGNAL flag is replaced, not doubled), and nothing on the child.
#[test]
fn the_job_reports_a_class_conflict_between_two_sheets() {
    let (mut inputs, ..) = colliding_job();
    let dir = Path::new("/proj");
    let (root_path, child_path) = (dir.join("root.snxsch"), dir.join("child.snxsch"));
    let blanket = signex_types::schematic::SchDirective::Blanket {
        uuid: Uuid::from_u128(0x265611),
        start: pt(-1.0, -1.0),
        end: pt(11.0, 1.0),
        net_class: Some("SW_NODE".into()),
        erc_exclusions: Vec::new(),
        track_width: None,
        pour: Default::default(),
        include_edge_nets: false,
        board_pour: None,
        display: Default::default(),
        color: None,
        fill: None,
        line_style: None,
    };
    let mut root = vbus_sheet(0x265601, vec![parameters(0x265612, "SIGNAL"), blanket]);
    let mut placement = child_with_pin("child.snxsch", "UNUSED");
    placement.pins.clear();
    root.child_sheets.push(placement);
    let child = vbus_sheet(0x265602, vec![parameters(0x265613, "POWER")]);
    let open: crate::app::project_sheets::OpenSheets =
        [(root_path.clone(), root), (child_path.clone(), child)]
            .into_iter()
            .collect();
    inputs.tab_paths = open.keys().cloned().collect();
    inputs.open = open;
    inputs.root = Some(root_path.clone());

    let outcome = run_erc_job(inputs);

    let on_child = class_conflicts(&outcome.by_path[&child_path]);
    assert!(
        on_child.is_empty(),
        "the winner is not overridden: {on_child:?}"
    );
    let on_root = class_conflicts(&outcome.by_path[&root_path]);
    let mut primaries: Vec<Uuid> = on_root
        .iter()
        .filter_map(|v| v.primary.map(|p| p.uuid))
        .collect();
    primaries.sort();
    assert_eq!(
        primaries,
        [Uuid::from_u128(0x265611), Uuid::from_u128(0x265612)],
        "{on_root:?}"
    );
    for v in &on_root {
        assert!(
            v.message
                .contains("takes class POWER from a Net Parameters directive on sheet"),
            "{}",
            v.message
        );
        assert_eq!(v.peer, None, "the winner is on the child's canvas");
    }
}

/// #2961: a root page with local nets `N1` (y = 0) and `N2` (y = 5), each
/// with a part, under two overlapping Blankets: HS (0x296111) ranked before
/// PWR (0x296112).
fn two_blankets_page() -> SchematicSheet {
    let mut sheet = with_one_pin_part(named_wire(("N1", LabelType::Net), ("N1", LabelType::Net)));
    sheet.wires[0].uuid = Uuid::now_v7();
    let y = 5.0;
    let mut n2 = named_wire(("N2", LabelType::Net), ("N2", LabelType::Net));
    for w in &mut n2.wires {
        w.uuid = Uuid::now_v7();
        w.start.y = y;
        w.end.y = y;
    }
    for l in &mut n2.labels {
        l.position.y = y;
    }
    sheet.wires.append(&mut n2.wires);
    sheet.labels.append(&mut n2.labels);
    let r2 = signex_types::schematic::Symbol {
        uuid: Uuid::now_v7(),
        reference: "R2".to_string(),
        position: pt(0.0, y),
        ..sheet.symbols[0].clone()
    };
    sheet.symbols.push(r2);
    let blanket =
        |n: u128, inset: f64, class: &str| signex_types::schematic::SchDirective::Blanket {
            uuid: Uuid::from_u128(n),
            start: pt(-1.0 - inset, -1.0 - inset),
            end: pt(11.0 + inset, y + 1.0 + inset),
            net_class: Some(class.into()),
            erc_exclusions: Vec::new(),
            track_width: None,
            pour: Default::default(),
            include_edge_nets: false,
            board_pour: None,
            display: Default::default(),
            color: None,
            fill: None,
            line_style: None,
        };
    sheet.directives = vec![blanket(0x296111, 0.0, "HS"), blanket(0x296112, 1.0, "PWR")];
    sheet
}

/// A class conflict finding's primary, peer and message.
type Conflict = (Uuid, Uuid, String);

/// The `NetClassConflict` findings of `sheet` checked on its own, and of the
/// job run over it as the project's only root page, as (primary, peer,
/// message), sorted.
fn class_conflicts_alone_and_in_the_job(sheet: SchematicSheet) -> (Vec<Conflict>, Vec<Conflict>) {
    let key = |v: &&Violation| {
        let id = |s: Option<signex_types::schematic::SelectedItem>| s.map(|s| s.uuid);
        (
            id(v.primary).unwrap_or_default(),
            id(v.peer).unwrap_or_default(),
            v.message.clone(),
        )
    };
    let alone = signex_erc::run(&sheet);
    let mut alone: Vec<_> = class_conflicts(&alone).iter().map(key).collect();
    alone.sort();
    let (mut inputs, ..) = colliding_job();
    let root_path = Path::new("/proj").join("root.snxsch");
    let open: crate::app::project_sheets::OpenSheets =
        [(root_path.clone(), sheet)].into_iter().collect();
    inputs.tab_paths = open.keys().cloned().collect();
    inputs.open = open;
    inputs.root = Some(root_path.clone());
    let outcome = run_erc_job(inputs);
    let mut in_job: Vec<_> = class_conflicts(&outcome.by_path[&root_path])
        .iter()
        .map(key)
        .collect();
    in_job.sort();
    (alone, in_job)
}

#[test]
fn two_nets_under_the_same_two_blankets_give_two_findings_in_both_runs() {
    let (alone, in_job) = class_conflicts_alone_and_in_the_job(two_blankets_page());
    assert_eq!(alone.len(), 2, "{alone:?}");
    assert_eq!(in_job, alone, "the project run agrees with the sheet's own");
    for (primary, peer, _) in &alone {
        assert_eq!(*primary, Uuid::from_u128(0x296112));
        assert_eq!(*peer, Uuid::from_u128(0x296111));
    }
}
