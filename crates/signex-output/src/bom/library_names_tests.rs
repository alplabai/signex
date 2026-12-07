use std::collections::HashMap;

use super::apply_library_names;

#[test]
fn bom_libref_gets_names_only_for_mounted_libraries() {
    let mut sheet = signex_types::schematic::SchematicSheet::default();
    for lib_id in ["L:S", "X:Y"] {
        sheet.symbols.push(signex_types::schematic::Symbol {
            lib_id: lib_id.into(),
            ..Default::default()
        });
    }
    let mut explicit = signex_types::schematic::Symbol {
        lib_id: "L:S".into(),
        ..Default::default()
    };
    explicit.fields.insert("LibRef".into(), "Mine".into());
    sheet.symbols.push(explicit);
    let mut ctx = crate::ExportContext {
        sheets: Vec::new(),
        metadata: Default::default(),
        netlist: None,
        netlist_placements: Vec::new(),
        netlist_sheets: vec![sheet],
        current_sheet: None,
    };
    let names = HashMap::from([("L:S".to_string(), "Passives/R".to_string())]);
    apply_library_names(&mut ctx, &names);
    let syms = &ctx.netlist_sheets[0].symbols;
    assert_eq!(syms[0].fields["LibRef"], "Passives/R");
    assert!(!syms[1].fields.contains_key("LibRef"));
    assert_eq!(syms[2].fields["LibRef"], "Mine");
}

/// A part with a `Part Number` keeps it: no name is stamped over it.
#[test]
fn a_part_number_is_not_overwritten_by_a_library_name() {
    let mut symbol = signex_types::schematic::Symbol {
        lib_id: "L:S".into(),
        ..Default::default()
    };
    symbol.fields.insert("Part Number".into(), "PN-1".into());
    let mut sheet = signex_types::schematic::SchematicSheet::default();
    sheet.symbols.push(symbol);
    let mut ctx = crate::ExportContext {
        sheets: Vec::new(),
        metadata: Default::default(),
        netlist: None,
        netlist_placements: Vec::new(),
        netlist_sheets: vec![sheet],
        current_sheet: None,
    };
    let names = HashMap::from([("L:S".to_string(), "Passives/R".to_string())]);
    apply_library_names(&mut ctx, &names);
    assert!(
        !ctx.netlist_sheets[0].symbols[0]
            .fields
            .contains_key("LibRef")
    );
}
