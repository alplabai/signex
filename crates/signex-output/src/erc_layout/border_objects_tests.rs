//! #3845: the objects the border test checks are the boxes ERC checks.

use signex_erc::LayoutText;
use signex_types::schematic::{
    Aabb, FillType, Graphic, Label, LabelType, LibGraphic, LibSymbol, Point, SchematicSheet,
    SelectedItem, SelectedKind, Symbol, Wire,
};
use uuid::Uuid;

use super::{BorderObject, border_objects};
use crate::erc_layout::sheet_layout;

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
