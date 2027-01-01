//! #3845: the objects the border test checks are the boxes ERC checks.

use signex_erc::LayoutText;
use signex_types::schematic::{
    Aabb, FillType, Graphic, Label, LabelType, LibGraphic, LibSymbol, Point, SchematicSheet,
    SelectedItem, SelectedKind, Symbol, TextProp, Wire,
};
use uuid::Uuid;

use super::{BorderObject, border_objects};
use crate::context::{BuiltinTemplates, FrameTemplates};
use crate::erc_layout::{sheet_inner_border, sheet_layout};

/// An A4 sheet with a part whose body is x 95..105, y 76..82, a wire from
/// (10, 10) to (30, 10) and a net label at (100, 50).
fn sheet() -> SchematicSheet {
    let mut lib: LibSymbol =
        serde_json::from_value(serde_json::json!({ "id": "T:Box" })).expect("lib symbol");
    lib.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Rectangle {
            start: Point::new(-5.0, -2.0),
            end: Point::new(5.0, 4.0),
            width: 0.25,
            fill: FillType::None,
        },
        authored_fill: None,
    });
    let part = Symbol {
        uuid: Uuid::from_u128(0x3845_0001),
        lib_id: "T:Box".into(),
        reference: "R1".into(),
        position: Point::new(100.0, 80.0),
        ..Symbol::default()
    };
    let wire = Wire {
        uuid: Uuid::from_u128(0x3845_0002),
        start: Point::new(10.0, 10.0),
        end: Point::new(30.0, 10.0),
        stroke_width: 0.0,
        color: None,
        unknown_columns: Default::default(),
        locked: false,
    };
    let label = Label::with_id(
        Uuid::from_u128(0x3845_0003),
        "SDA",
        Point::new(100.0, 50.0),
        LabelType::Net,
    );
    let mut sheet = SchematicSheet {
        paper_size: "A4".into(),
        ..SchematicSheet::default()
    };
    sheet.lib_symbols.insert(lib.id.clone(), lib);
    sheet.symbols = vec![part];
    sheet.wires = vec![wire];
    sheet.labels = vec![label];
    sheet
}

#[test]
fn the_border_objects_are_the_part_bodies_wire_ends_and_label_boxes_erc_checks() {
    let sheet = sheet();
    let layout = sheet_layout(&sheet, None);
    let part = sheet.symbols[0].uuid;
    let label = sheet.labels[0].uuid;

    let objects = border_objects(&sheet);

    assert_eq!(
        objects,
        vec![
            BorderObject {
                item: SelectedItem::new(part, SelectedKind::Symbol),
                bounds: layout.symbol_bodies[&part],
            },
            BorderObject {
                item: SelectedItem::new(sheet.wires[0].uuid, SelectedKind::Wire),
                bounds: Aabb::new(10.0, 10.0, 30.0, 10.0),
            },
            BorderObject {
                item: SelectedItem::new(label, SelectedKind::Label),
                bounds: layout.text_boxes[&(label, LayoutText::Label)],
            },
        ]
    );
}

/// A visible field at `at`.
fn field(at: Point) -> TextProp {
    TextProp {
        position: at,
        rotation: 0.0,
        font_size: 1.27,
        justify_h: Default::default(),
        justify_v: Default::default(),
        hidden: false,
        font_family: None,
        style: Default::default(),
    }
}

/// [`sheet`] with its part's reference and value shown, a second part
/// with its own fields, a second wire and a global label.
fn sheet_with_part_fields() -> SchematicSheet {
    let mut sheet = sheet();
    sheet.symbols[0].value = "10k".into();
    sheet.symbols[0].ref_text = Some(field(Point::new(100.0, 74.0)));
    sheet.symbols[0].val_text = Some(field(Point::new(100.0, 86.0)));
    let mut second = sheet.symbols[0].clone();
    second.uuid = Uuid::from_u128(0x3859_0001);
    second.reference = "R2".into();
    second.position = Point::new(300.0, 20.0);
    second.ref_text = Some(field(Point::new(300.0, 14.0)));
    second.val_text = Some(field(Point::new(300.0, 26.0)));
    sheet.symbols.push(second);
    let mut wire = sheet.wires[0].clone();
    wire.uuid = Uuid::from_u128(0x3859_0002);
    wire.start = Point::new(-5.0, 40.0);
    wire.end = Point::new(20.0, 40.0);
    sheet.wires.push(wire);
    sheet.labels.push(Label::with_id(
        Uuid::from_u128(0x3859_0003),
        "RESET_N",
        Point::new(290.0, 120.0),
        LabelType::Global,
    ));
    sheet
}

/// A guard (#3859): the cue's lighter layout finds the same objects, with
/// the same boxes, as the full sheet layout ERC is handed.
#[test]
fn the_cue_finds_the_objects_the_full_sheet_layout_gives() {
    let sheet = sheet_with_part_fields();
    let wires = sheet.wires.iter().map(|w| (w.uuid, w.start, w.end));
    let full = sheet_layout(&sheet, None).border_objects(wires);

    let objects = border_objects(&sheet);

    assert_eq!(objects.len(), 6, "two parts, two wires, two labels");
    assert_eq!(objects, full);
}

/// #3859: the cue's layout leaves out the part fields the border test does
/// not read, which the full layout measures.
#[test]
fn the_cue_layout_measures_no_part_fields() {
    let sheet = sheet_with_part_fields();
    let is_field = |which: &LayoutText| *which != LayoutText::Label;
    let fields = |layout: &signex_erc::SheetLayout| {
        (layout.text_boxes.keys())
            .filter(|(_, which)| is_field(which))
            .count()
    };
    assert_eq!(
        fields(&sheet_layout(&sheet, None)),
        4,
        "precondition: the full layout measures both parts' fields"
    );

    let cue = crate::erc_layout::border_layout(&sheet);

    assert_eq!(fields(&cue), 0);
    assert_eq!(cue.symbol_bodies.len(), 2);
}

#[test]
fn an_object_partly_outside_the_border_is_outside_and_one_on_the_line_is_inside() {
    let border = Aabb::new(10.0, 10.0, 200.0, 150.0);
    let object = |bounds| BorderObject {
        item: SelectedItem::new(Uuid::from_u128(1), SelectedKind::Symbol),
        bounds,
    };

    assert!(object(Aabb::new(5.0, 20.0, 15.0, 30.0)).is_outside(&border));
    assert!(object(Aabb::new(190.0, 140.0, 210.0, 160.0)).is_outside(&border));
    assert!(!object(Aabb::new(10.0, 10.0, 200.0, 150.0)).is_outside(&border));
    assert!(!object(Aabb::new(50.0, 50.0, 60.0, 60.0)).is_outside(&border));
    // Moved back inside, it is inside again.
    let past = object(Aabb::new(5.0, 20.0, 15.0, 30.0));
    assert!(!past.shifted(10.0, 0.0).is_outside(&border));
}

/// The objects ERC's `object_outside_border` flags on `sheet`, run on the
/// frame it draws with, by their selection.
fn erc_outside(
    sheet: &SchematicSheet,
    layout: signex_erc::SheetLayout,
) -> std::collections::BTreeSet<(Uuid, String)> {
    use signex_erc::{ErcConfig, ProjectErcInput, RuleKind, Severity, run_project};
    use signex_net::assemble::{project_graph, project_roots, sheet_key_with};
    use signex_types::path_key::CaseFold;
    use std::collections::{BTreeSet, HashMap, HashSet};
    use std::path::{Path, PathBuf};

    let dir = Path::new("/proj").to_path_buf();
    let root = dir.join("root.snxsch");
    let sheets = HashMap::from([(root.clone(), sheet.clone())]);
    let fold = CaseFold::PRESERVE;
    let graph = project_graph(&sheets, Some(&dir), Some(&root), fold, |_| {});
    let roots = project_roots(
        sheet_key_with(&root, Some(&dir), fold),
        &[],
        &graph,
        Some(&dir),
        fold,
    );
    let project_paths: HashSet<PathBuf> = sheets.keys().cloned().collect();
    let mut overrides: HashMap<RuleKind, Severity> =
        RuleKind::ALL.iter().map(|k| (*k, Severity::Off)).collect();
    overrides.insert(RuleKind::ObjectOutsideBorder, Severity::Warning);
    let naming = signex_types::project::ChannelNaming::default();
    let report = run_project(ProjectErcInput {
        sheets: &sheets,
        project_paths: &project_paths,
        graph: &graph,
        roots: &roots,
        base_dir: Some(&dir),
        fold,
        dsl_rules: &[],
        config: &ErcConfig::default(),
        overrides: &overrides,
        missing_images: &HashMap::<PathBuf, BTreeSet<(String, String)>>::new(),
        layouts: HashMap::from([(root, layout)]),
        channel_naming: Some(&naming),
        net_waivers: &Default::default(),
        violation_waivers: &[],
    });
    (report.by_path.values().flatten())
        .filter(|v| v.rule == RuleKind::ObjectOutsideBorder)
        .filter_map(|v| v.primary)
        .map(|item| (item.uuid, format!("{:?}", item.kind)))
        .collect()
}

#[test]
fn erc_and_the_canvas_cue_find_the_same_objects_outside_the_border() {
    let mut sheet = sheet();
    let template = BuiltinTemplates.for_sheet(&sheet);
    let border = sheet_inner_border(&sheet, &template).expect("the frame draws a border");
    // The part straddles the right edge, the wire starts left of the left
    // edge, the label runs past the right edge; a second wire is inside.
    sheet.symbols[0].position = Point::new(border.max_x, 80.0);
    let y = border.min_y + 20.0;
    sheet.wires[0].start = Point::new(border.min_x - 5.0, y);
    sheet.wires[0].end = Point::new(border.min_x + 20.0, y);
    sheet.labels[0].position = Point::new(border.max_x - 0.5, 50.0);
    let mut inside = sheet.wires[0].clone();
    inside.uuid = Uuid::from_u128(0x3845_0004);
    inside.start = Point::new(border.min_x + 30.0, y);
    inside.end = Point::new(border.min_x + 60.0, y);
    sheet.wires.push(inside);
    let layout = sheet_layout(&sheet, Some(&*template));

    let erc = erc_outside(&sheet, layout);
    let cue: std::collections::BTreeSet<(Uuid, String)> = (border_objects(&sheet).iter())
        .filter(|object| object.is_outside(&border))
        .map(|object| (object.item.uuid, format!("{:?}", object.item.kind)))
        .collect();

    assert_eq!(
        cue.len(),
        3,
        "the part, the first wire and the label: {cue:?}"
    );
    assert_eq!(cue, erc);
}
