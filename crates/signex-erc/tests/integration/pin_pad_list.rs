//! A pin that lists several pads (#4424): the netlist has a terminal per pad,
//! and ERC reads the pin once, by its list as written, so its pads never
//! conflict with each other and its net is the netlist's net.

use signex_erc::{ErcContext, RuleKind, Violation};
use signex_net::build_netlist;
use signex_types::schematic::{
    LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, SchematicSheet, Symbol, Wire,
};
use uuid::Uuid;

fn lib(id: &str, number: &str, direction: PinDirection) -> LibSymbol {
    let mut lib: LibSymbol = serde_json::from_value(serde_json::json!({ "id": id })).unwrap();
    lib.pins.push(LibPin {
        unit: 0,
        body_style: 1,
        pin: Pin {
            direction,
            shape_style: PinShapeStyle::Plain,
            inside_mark: None,
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            length: 0.0,
            name: String::new(),
            number: number.to_string(),
            visible: true,
            name_visible: true,
            number_visible: true,
        },
    });
    lib
}

/// U1 (one pin, `left`) at (0,0) and U2 (one pin, `right`) at (10,0) on one
/// wire.
fn wired(left: (&str, PinDirection), right: (&str, PinDirection)) -> SchematicSheet {
    let mut sheet = SchematicSheet {
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    sheet.wires.push(Wire {
        uuid: Uuid::now_v7(),
        start: Point::new(0.0, 0.0),
        end: Point::new(10.0, 0.0),
        ..Default::default()
    });
    for (reference, at, (number, dir)) in [("U1", 0.0, left), ("U2", 10.0, right)] {
        let lib_id = format!("lib_{reference}");
        sheet
            .lib_symbols
            .insert(lib_id.clone(), lib(&lib_id, number, dir));
        sheet.symbols.push(Symbol {
            uuid: Uuid::now_v7(),
            lib_id,
            reference: reference.to_string(),
            position: Point::new(at, 0.0),
            ..Default::default()
        });
    }
    sheet
}

fn conflicts(violations: Vec<Violation>) -> Vec<Violation> {
    violations
        .into_iter()
        .filter(|v| v.rule == RuleKind::PinTypeConflict)
        .collect()
}

#[test]
fn erc_reads_the_pin_once_and_agrees_with_the_netlist_net() {
    let sheet = wired(("1, 10", PinDirection::Output), ("1", PinDirection::Input));
    let netlist = build_netlist(&sheet);
    assert_eq!(netlist.nets.len(), 1, "{netlist:?}");
    let mut terminals: Vec<String> = (netlist.nets[0].terminals.iter())
        .map(|t| format!("{}.{}", t.reference, t.pin))
        .collect();
    terminals.sort();
    assert_eq!(terminals, ["U1.1", "U1.10", "U2.1"]);

    let ctx = ErcContext::from_snapshot(&sheet);
    assert_eq!(ctx.nets.len(), netlist.nets.len(), "{:?}", ctx.nets);
    let mut pins: Vec<String> = (ctx.nets[0].pins.iter())
        .map(|p| format!("{}.{}", p.reference, p.number))
        .collect();
    pins.sort();
    assert_eq!(pins, ["U1.1, 10", "U2.1"], "one ERC pin, named as written");
    let u1 = ctx.symbols.iter().find(|s| s.reference == "U1").unwrap();
    assert_eq!(u1.pins.len(), 1);
    assert!(u1.pins[0].connected);
}

/// An output listing two pads driving an input is no conflict: the two pads
/// are one pin, not two outputs on the net.
#[test]
fn the_pads_of_one_output_pin_do_not_conflict_with_each_other() {
    let sheet = wired(("1,10", PinDirection::Output), ("1", PinDirection::Input));
    assert!(conflicts(signex_erc::run(&sheet)).is_empty());
}

/// Against a second output the pin conflicts once, as any output pin does.
#[test]
fn a_listed_output_against_another_output_is_one_conflict() {
    let sheet = wired(("1,10", PinDirection::Output), ("1", PinDirection::Output));
    assert_eq!(conflicts(signex_erc::run(&sheet)).len(), 1);
}
