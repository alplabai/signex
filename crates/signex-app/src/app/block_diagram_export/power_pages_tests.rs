//! The PDF's power pages (#3183, #3184, mockup row 171): one chain with the
//! converter once between its rails, capacitors apart from the loads, and a
//! rail whose loads are not all known printed "at least" / "at most" with
//! its problems under it.

use std::collections::{BTreeMap, HashMap};

use signex_net::SheetKey;
use signex_net::power_tree::{PowerPart, PowerTopology, power_tree};
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use super::{PowerPageWords, ProblemWords, budget_table, power_tree_table};
use crate::app::core::block_diagram_panes::PowerTreeRead;

fn part(designator: &str, pins_on: &[&str], fields: &[(&str, &str)]) -> PowerPart {
    PowerPart {
        designator: designator.into(),
        value: String::new(),
        sheet: SheetKey::new("a.snxsch"),
        sheet_id: Uuid::from_u128(1),
        occurrence: InstancePath::default(),
        units: vec![Uuid::now_v7()],
        pins_on: pins_on.iter().map(|net| net.to_string()).collect(),
        parameters: fields
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    }
}

/// Mockup row 171's buck: J1 supplies VIN_12V, U1 turns it into +3V3 at
/// 88 %, U2 draws 0.64 A and C5 decouples +3V3; `extra` joins +3V3.
fn read(extra: Vec<PowerPart>) -> PowerTreeRead {
    let mut parts = vec![
        part("C5", &["+3V3"], &[]),
        part("J1", &["VIN_12V"], &[("Rail Supply VIN_12V", "1.5A")]),
        part(
            "U1",
            &["VIN_12V", "+3V3"],
            &[("Rail Supply +3V3", "3A"), ("Efficiency", "88 %")],
        ),
        part("U2", &["+3V3"], &[("Rail Load +3V3", "640mA")]),
    ];
    parts.extend(extra);
    read_of(&["+3V3", "VIN_12V"], parts)
}

/// The read of `parts` on `rails`.
fn read_of(rails: &[&str], parts: Vec<PowerPart>) -> PowerTreeRead {
    let topology = PowerTopology {
        rails: rails.iter().map(|n| n.to_string()).collect(),
        grounds: Default::default(),
        parts,
    };
    let tree = power_tree(&topology, &BTreeMap::new());
    PowerTreeRead {
        variant: None,
        topology,
        tree,
        warnings: Vec::new(),
        sheet_paths: HashMap::new(),
    }
}

fn words() -> PowerPageWords {
    PowerPageWords {
        rail: "Rail".into(),
        source: "Source".into(),
        converter: "Converter".into(),
        load: "Load".into(),
        passive: "Capacitor".into(),
        unknown: "—".into(),
        at_least: "at least {amount}".into(),
        at_most: "at most {amount}".into(),
        conversion: "{input} V → {output} V".into(),
        watts: "In {input} W · out {output} W · loss {loss} W".into(),
        also_fed: "Also fed from {rails}".into(),
        problems: ProblemWords {
            no_voltage: "No voltage".into(),
            no_source: "No source".into(),
            several_sources: "{count} sources".into(),
            unknown_load: "{designator} states no current".into(),
            unread: "{designator}: {parameter} reads {text}".into(),
            unknown_input: "{designator}: input not known".into(),
        },
        ..PowerPageWords::default()
    }
}

/// `(indent, item, role)` of every row.
fn outline(read: &PowerTreeRead) -> Vec<(u8, String, String)> {
    power_tree_table(read, &words())
        .rows
        .into_iter()
        .map(|row| {
            let cell = |at: usize| row.cells.get(at).cloned().unwrap_or_default();
            (row.indent, cell(0), cell(1))
        })
        .collect()
}

#[test]
fn the_power_tree_page_is_one_chain_with_the_converter_once() {
    let buck = read(Vec::new());
    let rows = outline(&buck);
    let s = |text: &str| text.to_string();
    assert_eq!(
        rows,
        [
            (0, s("VIN_12V"), s("Rail")),
            (1, s("J1"), s("Source")),
            (1, s("U1"), s("Converter")),
            (2, s("In 2.40 W · out 2.11 W · loss 0.29 W"), s("")),
            (2, s("+3V3"), s("Rail")),
            (3, s("U2"), s("Load")),
            (3, s("C5"), s("Capacitor")),
        ]
    );
    let table = power_tree_table(&buck, &words());
    let converter = &table.rows[2].cells;
    assert_eq!(converter[2], "12.00 V → 3.30 V");
    assert_eq!(converter[3], "0.20 A", "what it draws from VIN_12V");
    assert_eq!(converter[4], "3.00 A", "its output limit");
    assert_eq!(table.rows[4].cells[3], "0.64 A", "a complete rail is plain");
}

#[test]
fn an_incomplete_rail_prints_at_least_and_at_most_never_a_plain_number() {
    let partial = read(vec![part("U3", &["+3V3"], &[])]);
    let power = power_tree_table(&partial, &words());
    let rail = power
        .rows
        .iter()
        .find(|row| row.cells[0] == "+3V3")
        .expect("+3V3");
    assert_eq!(rail.cells[3], "at least 0.64 A");
    let u2 = power
        .rows
        .iter()
        .find(|row| row.cells[0] == "U2")
        .expect("U2");
    assert_eq!(u2.cells[5], "—", "no share of a draw not all known");

    let budget = budget_table(&partial, &words());
    let out = budget
        .rows
        .iter()
        .find(|row| row.cells[0] == "+3V3")
        .expect("+3V3");
    assert_eq!(out.cells[4], "at least 0.64 A");
    assert_eq!(out.cells[5], "at most 79 %");

    let complete = budget_table(&read(Vec::new()), &words());
    let out = complete
        .rows
        .iter()
        .find(|row| row.cells[0] == "+3V3")
        .expect("+3V3");
    assert_eq!(
        (out.cells[4].as_str(), out.cells[5].as_str()),
        ("0.64 A", "79 %")
    );
}

#[test]
fn a_rails_problems_are_printed_under_it_across_the_row() {
    let partial = read(vec![part("U3", &["+3V3"], &[])]);
    let power = power_tree_table(&partial, &words());
    let at = power
        .rows
        .iter()
        .position(|row| row.cells[0] == "+3V3")
        .expect("+3V3");
    let problem = &power.rows[at + 1];
    assert_eq!(problem.cells, ["U3 states no current"]);
    assert_eq!(problem.indent, power.rows[at].indent + 1);
    assert!(problem.spans, "a line of words, out of the column widths");

    let complete = power_tree_table(&read(Vec::new()), &words());
    assert!(
        complete
            .rows
            .iter()
            .all(|row| !row.cells[0].contains("states")),
        "a rail with no problems prints none"
    );
}

#[test]
fn a_rail_under_its_converter_still_prints_its_other_source() {
    let both = read(vec![part("J2", &["+3V3"], &[("Rail Supply +3V3", "0.5A")])]);
    let rows = outline(&both);
    let s = |text: &str| text.to_string();
    let at = rows.iter().position(|row| row.1 == "+3V3").expect("+3V3");
    assert!(
        rows[at + 1..].contains(&(3, s("J2"), s("Source"))),
        "J2 under +3V3: {rows:?}"
    );
    let converters = rows.iter().filter(|row| row.2 == "Converter").count();
    assert_eq!(converters, 1, "U1 once, under VIN_12V: {rows:?}");
}

#[test]
fn a_loop_of_converters_prints_each_converter_once() {
    let looped = read_of(
        &["+3V3", "+5V"],
        vec![
            part("U1", &["+5V", "+3V3"], &[("Rail Supply +3V3", "1")]),
            part("U2", &["+3V3", "+5V"], &[("Rail Supply +5V", "1")]),
        ],
    );
    let rows = outline(&looped);
    for designator in ["U1", "U2"] {
        let seen = rows.iter().filter(|row| row.1 == designator).count();
        assert_eq!(seen, 1, "{designator} once: {rows:?}");
    }
    let rails = rows.iter().filter(|row| row.2 == "Rail").count();
    assert_eq!(rails, 2, "each rail once: {rows:?}");
}
