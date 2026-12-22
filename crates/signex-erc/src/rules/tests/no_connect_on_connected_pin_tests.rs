//! #4162: a no-connect marker on a pin that is also wired to a net.

use signex_types::schematic::{
    Label, LabelType, LibPin, LibSymbol, NoConnect, Pin, PinDirection, PinShapeStyle, Point,
    SchematicSheet, SelectedKind, Symbol, Wire,
};
use uuid::Uuid;

use crate::context::ErcContext;
use crate::{RuleKind, Severity, Violation, engine};

/// The marked pin's part: TP1 at the origin.
const TP1: Uuid = Uuid::from_u128(201);
/// Where TP1's pin and the no-connect marker sit.
const MARKED: Point = Point { x: 0.0, y: 0.0 };
/// TP1's pin anchor: its number at its tip in the symbol's own coordinates.
const MARKED_PIN: &str = "1@0,0";

fn found(sheet: &SchematicSheet) -> Vec<crate::Diagnostic> {
    engine::run_all(&ErcContext::from_snapshot(sheet))
        .into_iter()
        .filter(|d| d.rule_kind == RuleKind::NoConnectOnConnectedPin)
        .collect()
}

/// The one-pin test point's library body; the pin tip is the part's origin.
fn test_point_body() -> LibSymbol {
    LibSymbol {
        id: "TP".into(),
        reference: String::new(),
        value: String::new(),
        footprint: String::new(),
        datasheet: String::new(),
        description: String::new(),
        keywords: String::new(),
        fp_filters: String::new(),
        in_bom: true,
        on_board: true,
        in_pos_files: true,
        duplicate_pin_numbers_are_jumpers: false,
        graphics: Vec::new(),
        pins: vec![LibPin {
            unit: 0,
            body_style: 1,
            pin: Pin {
                direction: PinDirection::Passive,
                shape_style: PinShapeStyle::Plain,
                inside_mark: None,
                position: Point::new(0.0, 0.0),
                rotation: 0.0,
                length: 0.0,
                name: String::new(),
                number: "1".into(),
                visible: true,
                name_visible: true,
                number_visible: true,
            },
        }],
        show_pin_numbers: true,
        show_pin_names: true,
        pin_name_offset: 0.0,
    }
}

/// TP1 at the origin with a no-connect marker on its pin, TP2 at
/// (12.7, 0); nothing joins them.
fn marked_sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet {
        paper_size: "A4".into(),
        ..Default::default()
    };
    sheet
        .lib_symbols
        .entry("TP".into())
        .or_insert_with(test_point_body);
    for (n, at) in [(1u128, MARKED), (2, Point::new(12.7, 0.0))] {
        sheet.symbols.push(Symbol {
            uuid: Uuid::from_u128(200 + n),
            lib_id: "TP".into(),
            reference: format!("TP{n}"),
            position: at,
            ..Default::default()
        });
    }
    sheet.no_connects.push(NoConnect {
        uuid: Uuid::from_u128(300),
        position: MARKED,
    });
    sheet
}

/// [`marked_sheet`] with a wire from TP1's pin to TP2's.
fn wired_sheet() -> SchematicSheet {
    let mut sheet = marked_sheet();
    sheet.wires.push(Wire {
        uuid: Uuid::from_u128(1),
        start: MARKED,
        end: Point::new(12.7, 0.0),
        ..Default::default()
    });
    sheet
}

fn net_label(text: &str, at: Point) -> Label {
    Label {
        uuid: Uuid::from_u128(100),
        ..Label::new(text, at, LabelType::Net)
    }
}

#[test]
fn a_no_connect_marker_on_an_open_pin_gives_no_finding() {
    assert!(found(&marked_sheet()).is_empty());
}

#[test]
fn a_no_connect_marker_on_a_wired_pin_is_one_warning_naming_the_part_pin_and_net() {
    let mut sheet = wired_sheet();
    sheet.labels.push(net_label("SIG", Point::new(6.35, 0.0)));
    let hits = found(&sheet);
    assert_eq!(hits.len(), 1, "{hits:?}");
    let d = &hits[0];
    assert_eq!(d.severity, Severity::Warning);
    assert_eq!(d.rule_id.as_str(), "builtin::no_connect_on_connected_pin");
    assert_eq!(
        d.message,
        "Pin TP1.1 has a no-connect marker but is wired to net 'SIG' — remove the marker or \
         the connection"
    );
    assert_eq!(d.location, MARKED);
    let primary = d.primary.expect("primary");
    assert_eq!((primary.uuid, primary.kind), (TP1, SelectedKind::Symbol));
    assert_eq!(d.anchor_pin.as_deref(), Some(MARKED_PIN));
    let net = d.net.as_ref().expect("the finding carries its net");
    assert_eq!(net.name, "SIG");
    let members: Vec<String> = net
        .pins
        .iter()
        .map(|p| format!("{}.{}", p.reference, p.number))
        .collect();
    assert_eq!(members, ["TP2.1"]);

    // The check shape's evidence carries the pin and the net as fields.
    let f = crate::check::finding(&Violation::from(d.clone()), "/p/top.snxsch");
    assert_eq!(f.evidence["pin"], MARKED_PIN);
    assert_eq!(
        f.evidence["net"],
        serde_json::json!({"name": "SIG", "pins": ["TP2.1"]})
    );
}

#[test]
fn removing_the_wire_clears_the_finding() {
    let mut sheet = wired_sheet();
    let hits = found(&sheet);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert!(
        hits[0].message.contains("wired to an unnamed net"),
        "{}",
        hits[0].message
    );
    sheet.wires.clear();
    assert!(found(&sheet).is_empty());
}

#[test]
fn a_label_on_the_marked_pin_puts_it_on_a_net_too() {
    let mut sheet = marked_sheet();
    sheet.labels.push(net_label("SIG", MARKED));
    let hits = found(&sheet);
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].net.as_ref().map(|n| n.name.as_str()), Some("SIG"));
}

/// The whole check, every rule: before #4162 no rule reported anything at
/// the marked pin of a wired part, since the marker makes the pin count as
/// connected and keeps it out of the net's members.
#[test]
fn the_full_check_reports_the_wired_marker_once_at_its_pin() {
    let at_pin: Vec<Violation> = crate::run(&wired_sheet())
        .into_iter()
        .filter(|v| {
            v.primary.is_some_and(|p| p.uuid == TP1) && v.anchor_pin.as_deref() == Some(MARKED_PIN)
        })
        .collect();
    assert_eq!(at_pin.len(), 1, "{at_pin:?}");
    assert_eq!(at_pin[0].rule, RuleKind::NoConnectOnConnectedPin);
}
