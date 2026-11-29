//! #1286: units of one part split across sheets are judged project-wide.

use signex_erc::{RuleKind, project_units_not_placed, run};
use signex_types::schematic::{
    FillType, Graphic, LibGraphic, LibSymbol, Point, SchematicSheet, Symbol,
};
use uuid::Uuid;

const LIB: &str = "Amplifier:LM358";

fn dual_lib() -> LibSymbol {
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
    LibSymbol {
        id: LIB.into(),
        reference: "U".into(),
        value: "LM358".into(),
        footprint: String::new(),
        datasheet: String::new(),
        description: String::new(),
        keywords: String::new(),
        fp_filters: String::new(),
        in_bom: true,
        on_board: true,
        in_pos_files: true,
        duplicate_pin_numbers_are_jumpers: false,
        graphics: vec![graphic(1), graphic(2)],
        pins: Vec::new(),
        show_pin_numbers: true,
        show_pin_names: true,
        pin_name_offset: 0.0,
    }
}

fn sheet_with_units(units: &[u32]) -> SchematicSheet {
    let mut sheet = SchematicSheet {
        paper_size: "A4".into(),
        symbols: units
            .iter()
            .map(|&unit| Symbol {
                uuid: Uuid::now_v7(),
                lib_id: LIB.into(),
                reference: "U1".into(),
                unit,
                position: Point::new(25.4, 25.4),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    sheet.lib_symbols.insert(LIB.into(), dual_lib());
    sheet
}

#[test]
fn a_unit_on_another_sheet_counts_as_placed() {
    let (a, b) = (sheet_with_units(&[1]), sheet_with_units(&[2]));
    assert!(project_units_not_placed(&[("a", &a), ("b", &b)]).is_empty());
    // On its own, each sheet still sees the other unit as missing.
    let own: Vec<_> = run(&a)
        .into_iter()
        .filter(|v| v.rule == RuleKind::UnitsNotPlaced)
        .collect();
    assert_eq!(own.len(), 1);
}

#[test]
fn a_unit_placed_nowhere_is_filed_under_the_first_units_sheet() {
    let (a, empty) = (sheet_with_units(&[2]), sheet_with_units(&[]));
    let found = project_units_not_placed(&[("empty", &empty), ("a", &a)]);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "a");
    assert_eq!(found[0].1.builtin_kind(), Some(RuleKind::UnitsNotPlaced));
    assert!(
        found[0].1.message.ends_with("unit 1"),
        "{}",
        found[0].1.message
    );
}

#[test]
fn the_project_pass_uses_placement_designators_and_no_erc_directives() {
    use signex_types::schematic::{NoErcDirective, SymbolInstance};
    let placement = |n: u128| format!("/{}", Uuid::from_u128(n));
    let mut sheet = sheet_with_units(&[1]);
    sheet.symbols[0].reference = "U?".into();
    sheet.symbols[0].instances = [(1, "U7"), (2, "U107")]
        .into_iter()
        .map(|(n, r)| SymbolInstance {
            project: "p".into(),
            path: placement(n),
            reference: r.into(),
            unit: 1,
        })
        .collect();
    let found = project_units_not_placed(&[("s", &sheet)]);
    let mut parts: Vec<&str> = found
        .iter()
        .map(|(_, v)| v.message.split(' ').nth(1).unwrap_or(""))
        .collect();
    parts.sort_unstable();
    assert_eq!(
        parts,
        ["U107", "U7"],
        "one finding per placement, none for U?"
    );

    let marker = NoErcDirective::new(Uuid::now_v7(), Point::new(25.4, 25.4));
    sheet.no_erc_directives.push(marker);
    assert!(project_units_not_placed(&[("s", &sheet)]).is_empty());
}

/// #1699: the project pass honours a No-ERC directive's rule list.
#[test]
fn the_project_pass_skips_a_no_erc_directive_for_another_rule() {
    use signex_erc::RuleId;
    use signex_types::schematic::NoErcDirective;
    let mut sheet = sheet_with_units(&[1]);
    let mut marker = NoErcDirective::new(Uuid::now_v7(), Point::new(25.4, 25.4));
    marker.rules = vec![RuleId::builtin(RuleKind::UnusedPin).0];
    sheet.no_erc_directives.push(marker);
    assert_eq!(project_units_not_placed(&[("s", &sheet)]).len(), 1);

    sheet.no_erc_directives[0].rules = vec![RuleId::builtin(RuleKind::UnitsNotPlaced).0];
    assert!(project_units_not_placed(&[("s", &sheet)]).is_empty());
}
