//! The bytes `signex-cli commands --json` prints (#2326): scripts read them,
//! so where the CLI takes the catalog types from must not show in them.

use crate::support;

use serde_json::{Value, json};
use support::run_cli;

/// The app's golden of every catalog command, in catalog order. The columns
/// read here: id, category, label, then flags (8), operands (9) and
/// capability (10).
const CATALOG: &str = include_str!("../../signex-app/src/keymap/testdata/catalog.golden.tsv");

/// The commands whose `ids` also takes designators. Written out here, not
/// read from the table the listing reads.
const TAKE_DESIGNATORS: [&str; 6] = [
    "arrange_in_box",
    "change_footprint",
    "measure_board",
    "set_footprint_position",
    "set_footprint_rotation",
    "set_footprint_side",
];

/// The operand the golden writes as `name:kind[/unit]`, `?` when optional.
fn operand(command: &str, text: &str) -> Value {
    let (name, rest) = text.split_once(':').expect("name:kind");
    let kind = rest.strip_suffix('?').unwrap_or(rest);
    let (kind, unit) = match kind.split_once('/') {
        Some((kind, unit)) => (kind, Some(unit)),
        None => (kind, None),
    };
    let required = !rest.ends_with('?');
    let mut listed = json!({ "name": name, "kind": kind, "required": required, "unit": unit });
    if name == "ids" && TAKE_DESIGNATORS.contains(&command) {
        listed["designators"] = json!(true);
    }
    listed
}

/// The entry the golden's `row` is listed as.
fn entry(row: &str) -> Value {
    let cells: Vec<&str> = row.split('\t').collect();
    let id = cells[0];
    let has = |flag: &str| cells[8].split(',').any(|name| name == flag);
    let operands: Vec<Value> = match cells[9] {
        "-" => Vec::new(),
        listed => listed.split(',').map(|text| operand(id, text)).collect(),
    };
    let window_only = has("gui_only");
    let mut entry = json!({
        "id": id,
        "category": cells[1],
        "label": cells[2],
        "capability": cells[10],
        "headless": if window_only { "gui_only" } else { "runnable" },
        "writes_user_config": has("writes_user_config"),
        "operands": operands,
    });
    if window_only {
        entry["reason"] = json!(format!("`{id}` only works in a window"));
    }
    entry
}

/// The whole output, made from the golden and not from the listing's code.
#[test]
fn the_whole_listing_is_the_golden_catalog_byte_for_byte() {
    let out = run_cli(&["commands", "--json"], "");
    let entries: Vec<Value> = CATALOG.lines().skip(1).map(entry).collect();
    let expected = format!("{}\n", json!({ "commands": entries }));
    let differs_at = (out.stdout.bytes().zip(expected.bytes())).position(|(got, want)| got != want);
    assert!(
        out.stdout == expected,
        "{} bytes printed, {} expected, the first difference at {differs_at:?}",
        out.stdout.len(),
        expected.len()
    );
}

#[test]
fn the_listing_prints_a_runnable_and_a_window_only_command_byte_for_byte() {
    let out = run_cli(&["commands", "--json"], "");
    assert_eq!(out.code, Some(0), "{}", out.stderr);
    assert_eq!(out.stderr, "");
    assert!(out.stdout.starts_with(r#"{"commands":[{"#));
    assert!(out.stdout.ends_with("]}\n"));
    for entry in [
        r#"{"capability":"edit","category":"place","headless":"runnable","id":"place_net_label","label":"Place net label","operands":[{"kind":"point","name":"at","required":true,"unit":"mm"},{"kind":"text","name":"text","required":true,"unit":null},"#,
        r#"{"capability":"read","category":"panels","headless":"gui_only","id":"toggle_properties_panel","label":"Toggle Properties panel","operands":[],"reason":"`toggle_properties_panel` only works in a window","writes_user_config":false}"#,
    ] {
        assert!(out.stdout.contains(entry), "not printed: {entry}");
    }
}

#[test]
fn every_command_is_listed_in_catalog_order_with_its_english_label_and_use() {
    let out = run_cli(&["commands", "--json"], "");
    let listed = out.lines[0]["commands"].as_array().expect("commands");
    let rows: Vec<Vec<&str>> = CATALOG
        .lines()
        .skip(1)
        .map(|row| row.split('\t').collect())
        .collect();
    assert_eq!(listed.len(), rows.len());
    for (command, row) in listed.iter().zip(&rows) {
        let id = row[0];
        assert_eq!(command["id"], id);
        assert_eq!(command["category"], row[1], "{id}");
        assert_eq!(command["label"], row[2], "{id}");
        assert_eq!(command["capability"], row[10], "{id}");
        let has = |flag: &str| row[8].split(',').any(|name| name == flag);
        assert_eq!(command["writes_user_config"], has("writes_user_config"));
        let window_only = has("gui_only");
        let headless = if window_only { "gui_only" } else { "runnable" };
        assert_eq!(command["headless"], headless, "{id}");
        assert_eq!(
            command.get("reason").and_then(Value::as_str),
            window_only
                .then(|| format!("`{id}` only works in a window"))
                .as_deref(),
            "{id}"
        );
    }
}
