use std::collections::BTreeMap;

use super::*;
use crate::{
    BomContext, BomEngineOptions, BomGrouping, BomMetadata, BomPrice, build_table_with_members,
};

fn part(reference: &str, value: &str) -> BomComponent {
    BomComponent {
        reference: reference.to_string(),
        name: value.to_string(),
        value: value.to_string(),
        footprint: "R_0603".to_string(),
        lib_ref: "Device:R".to_string(),
        description: String::new(),
        dnp: false,
        in_bom: true,
        on_board: true,
        variant_fitted: None,
        base_fitted: None,
        custom: BTreeMap::new(),
        unit_conflicts: Vec::new(),
        library_row: None,
    }
}

fn vars(sheet: &[(&str, &str)], project: &[(&str, &str)]) -> MemberVariables {
    let table = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    };
    MemberVariables {
        sheet: table(sheet),
        project: table(project),
    }
}

fn power() -> ComputedColumn {
    ComputedColumn::new("Power", "= VCC^2 / Value").unwrap()
}

/// The table of `components` under `grouping`, with `columns` evaluated.
fn evaluated(
    components: Vec<BomComponent>,
    variables: &[MemberVariables],
    grouping: BomGrouping,
    columns: &[ComputedColumn],
) -> BomTable {
    let ctx = BomContext {
        components,
        metadata: BomMetadata::default(),
    };
    let opts = BomEngineOptions {
        grouping,
        ..BomEngineOptions::default()
    };
    let (mut table, members) = build_table_with_members(&ctx, &opts);
    apply_computed_columns(&mut table, &members, &ctx.components, variables, columns);
    table
}

#[test]
fn a_row_column_reads_the_value_and_a_project_variable_with_its_unit() {
    let table = evaluated(
        vec![part("R1", "10kΩ")],
        &[vars(&[], &[("VCC", "5V")])],
        BomGrouping::Ungrouped,
        &[power()],
    );
    assert_eq!(
        table.rows[0].computed.get("Power"),
        Some(&ComputedCell::Value {
            text: "2.5mW".into()
        })
    );
    assert!(computed_issues(&table, &[power()]).is_empty());
}

#[test]
fn a_sheet_variable_shadows_the_project_variable() {
    let table = evaluated(
        vec![part("R1", "10kΩ")],
        &[vars(&[("VCC", "10V")], &[("VCC", "5V")])],
        BomGrouping::Ungrouped,
        &[power()],
    );
    assert_eq!(
        table.rows[0].computed.get("Power"),
        Some(&ComputedCell::Value {
            text: "10mW".into()
        })
    );
}

#[test]
fn a_grouped_row_whose_members_agree_shows_the_shared_result() {
    let five = vars(&[("VCC", "5V")], &[]);
    let table = evaluated(
        vec![part("R1", "10kΩ"), part("R2", "10kΩ")],
        &[five.clone(), five],
        BomGrouping::Grouped,
        &[power()],
    );
    assert_eq!(table.rows.len(), 1);
    assert_eq!(table.rows[0].references, ["R1", "R2"]);
    assert_eq!(
        table.rows[0].computed.get("Power"),
        Some(&ComputedCell::Value {
            text: "2.5mW".into()
        })
    );
}

#[test]
fn a_grouped_row_whose_members_differ_says_so() {
    // Two equal parts on sheets with different rails: one line, two results.
    let table = evaluated(
        vec![part("R1", "10kΩ"), part("R2", "10kΩ")],
        &[vars(&[("VCC", "5V")], &[]), vars(&[("VCC", "3.3V")], &[])],
        BomGrouping::Grouped,
        &[power()],
    );
    assert_eq!(table.rows.len(), 1);
    assert_eq!(
        table.rows[0].computed.get("Power"),
        Some(&ComputedCell::Differs)
    );
    assert!(computed_issues(&table, &[power()]).is_empty());
}

#[test]
fn an_error_row_holds_the_error_and_is_reported_once_naming_the_row() {
    let table = evaluated(
        vec![part("R1", "10kΩ"), part("C1", "100nF")],
        &[vars(&[], &[("VCC", "5V")]), vars(&[], &[])],
        BomGrouping::Ungrouped,
        &[power()],
    );
    assert_eq!(
        table.rows[0].computed.get("Power"),
        Some(&ComputedCell::Error {
            member: None,
            error: "unknown parameter 'VCC'".into()
        })
    );
    let issues = computed_issues(&table, &[power()]);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].line, 1);
    assert_eq!(issues[0].references, ["C1"]);
    assert_eq!(
        issues[0].to_string(),
        "BOM line 1 (C1): column Power: unknown parameter 'VCC'"
    );
}

#[test]
fn a_grouped_error_names_the_part_it_failed_for() {
    let table = evaluated(
        vec![part("R1", "10kΩ"), part("R2", "10kΩ")],
        &[vars(&[("VCC", "5V")], &[]), vars(&[], &[])],
        BomGrouping::Grouped,
        &[power()],
    );
    let issues = computed_issues(&table, &[power()]);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].member.as_deref(), Some("R2"));
    assert_eq!(
        issues[0].to_string(),
        "BOM line 1 (R1, R2): column Power for R2: unknown parameter 'VCC'"
    );
}

#[test]
fn quantity_and_the_cached_unit_price_are_line_names() {
    let cost = ComputedColumn::new("Cost", "= Quantity * UnitPrice").unwrap();
    let ctx = BomContext {
        components: vec![part("R1", "10k"), part("R2", "10k")],
        metadata: BomMetadata::default(),
    };
    let (mut table, members) = build_table_with_members(&ctx, &BomEngineOptions::default());
    table.rows[0].price = Some(BomPrice {
        distributor: "Stock".into(),
        currency: "EUR".into(),
        unit_price: 0.25,
        extended_price: 0.5,
        buy_qty: 2,
        stock: Some(100),
        age: "today".into(),
    });
    apply_computed_columns(
        &mut table,
        &members,
        &ctx.components,
        &[],
        std::slice::from_ref(&cost),
    );
    assert_eq!(
        table.rows[0].computed.get("Cost"),
        Some(&ComputedCell::Value { text: "0.5".into() })
    );
}

/// #3463: a field in braces reads what the bare name reads, a braced field
/// may hold a space, and an expression saved with bare names before braces
/// gives the same cell.
#[test]
fn braced_fields_read_the_same_names_as_bare_ones() {
    let mut r1 = part("R1", "10kΩ");
    r1.custom.insert("Rated Power".into(), "250mW".into());
    r1.custom.insert("Rated".into(), "250mW".into());
    let columns = [
        ComputedColumn::new("Braced", "= {VCC}^2 / {Value}").unwrap(),
        ComputedColumn::new("Bare", "= VCC^2 / Value").unwrap(),
        ComputedColumn::new("Spaced", "= {Rated Power} / {Qty}").unwrap(),
        ComputedColumn::new("Saved", "= Rated / Qty").unwrap(),
    ];
    let table = evaluated(
        vec![r1],
        &[vars(&[], &[("VCC", "5V")])],
        BomGrouping::Ungrouped,
        &columns,
    );
    let cell = |name: &str| table.rows[0].computed.get(name).cloned();
    let power = Some(ComputedCell::Value {
        text: "2.5mW".into(),
    });
    assert_eq!(cell("Braced"), power);
    assert_eq!(cell("Bare"), power);
    let rated = Some(ComputedCell::Value {
        text: "250mW".into(),
    });
    assert_eq!(cell("Spaced"), rated);
    assert_eq!(cell("Saved"), rated);
}

/// #3463: an unknown braced field is named in braces, as it was typed.
#[test]
fn an_unknown_braced_field_is_named_as_typed() {
    let column = ComputedColumn::new("Cost", "= {Unit Cost} * {Qty}").unwrap();
    let table = evaluated(
        vec![part("R1", "10k")],
        &[],
        BomGrouping::Ungrouped,
        std::slice::from_ref(&column),
    );
    let issues = computed_issues(&table, &[column]);
    assert_eq!(issues.len(), 1);
    assert!(issues[0].error.contains("{Unit Cost}"), "{:?}", issues[0]);
    assert!(!issues[0].error.contains("__bom_field"), "{:?}", issues[0]);
}

#[test]
fn an_unpriced_line_cannot_read_the_unit_price() {
    let cost = ComputedColumn::new("Cost", "= Quantity * UnitPrice").unwrap();
    let table = evaluated(
        vec![part("R1", "10k")],
        &[],
        BomGrouping::Ungrouped,
        &[cost],
    );
    assert!(matches!(
        table.rows[0].computed.get("Cost"),
        Some(ComputedCell::Error { .. })
    ));
}

#[test]
fn a_user_field_is_read_by_name() {
    let mut r1 = part("R1", "10k");
    r1.custom.insert("Rated".into(), "250mW".into());
    let derate = ComputedColumn::new("Half", "= rated / 2").unwrap();
    let table = evaluated(vec![r1], &[], BomGrouping::Ungrouped, &[derate]);
    assert_eq!(
        table.rows[0].computed.get("Half"),
        Some(&ComputedCell::Value {
            text: "125mW".into()
        })
    );
}

#[test]
fn a_column_needs_a_name_and_an_expression_that_parses() {
    assert!(ComputedColumn::new("", "= 1").is_err());
    assert!(ComputedColumn::new("Power", "VCC^2").is_err());
    assert!(ComputedColumn::new("Power", "= VCC^").is_err());
    let column = ComputedColumn::new("Power", "= VCC^2 / Value").unwrap();
    assert_eq!(column.name(), "Power");
    assert_eq!(column.expression(), "= VCC^2 / Value");
}

#[test]
fn members_name_the_components_of_each_row() {
    let ctx = BomContext {
        components: vec![part("R2", "10k"), part("C1", "1u"), part("R1", "10k")],
        metadata: BomMetadata::default(),
    };
    let (table, members) = build_table_with_members(&ctx, &BomEngineOptions::default());
    assert_eq!(table.rows[0].references, ["C1"]);
    assert_eq!(members, vec![vec![1], vec![2, 0]]);
    assert_eq!(
        crate::build_table(&ctx, &BomEngineOptions::default())
            .rows
            .len(),
        table.rows.len()
    );
}

#[test]
fn line_fields_lists_what_an_expression_reads_with_the_lines_values() {
    let mut r1 = part("R1", "10k");
    r1.custom.insert("Power".into(), "63mW".into());
    r1.custom.insert("value".into(), "shadowed".into());
    let mut r2 = part("R2", "10k");
    r2.custom = r1.custom.clone();
    let table = evaluated(vec![r1, r2], &[], BomGrouping::Grouped, &[]);
    let fields = line_fields(&table.rows[0]);
    let names: Vec<&str> = fields.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Qty",
            "Quantity",
            "FittedQty",
            "Value",
            "Footprint",
            "Name",
            "Description",
            "LibRef",
            "Designator",
            "Power",
        ]
    );
    let value = |name: &str| {
        fields
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.as_str())
    };
    assert_eq!(value("Qty"), Some("2"));
    assert_eq!(value("Designator"), Some("R1"));
    assert_eq!(value("Power"), Some("63mW"));
}

#[test]
fn line_fields_lists_the_price_names_of_a_priced_line() {
    let mut table = evaluated(vec![part("R1", "10k")], &[], BomGrouping::Grouped, &[]);
    assert!(
        !line_fields(&table.rows[0])
            .iter()
            .any(|(n, _)| n == "UnitPrice")
    );
    table.rows[0].price = Some(BomPrice {
        distributor: "Stock".into(),
        currency: "EUR".into(),
        unit_price: 0.25,
        extended_price: 0.5,
        buy_qty: 2,
        stock: Some(100),
        age: "today".into(),
    });
    let fields = line_fields(&table.rows[0]);
    assert!(fields.contains(&("UnitPrice".to_string(), "0.25".to_string())));
    assert!(fields.contains(&("Stock".to_string(), "100".to_string())));
}
