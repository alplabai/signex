//! #4068: which nets a rename joins or splits, on the #4046 sheet (a GND
//! port on R1.2, local GND labels on R2.2 and R3.2, all one net GND).

use signex_types::schematic::SchematicSheet;
use uuid::Uuid;

use super::*;
use crate::join_cases::label_port_join::{LABEL_R3_2, PWR1, labels_only, one_sheet};

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|n| (*n).to_string()).collect()
}

fn with_label(mut sheet: SchematicSheet, uuid: Uuid, text: &str) -> SchematicSheet {
    let label = sheet.labels.iter_mut().find(|l| l.uuid == uuid);
    label.expect("the fixture label").text = text.to_string();
    sheet
}

fn with_port(mut sheet: SchematicSheet, uuid: Uuid, value: &str) -> SchematicSheet {
    let port = sheet.symbols.iter_mut().find(|s| s.uuid == uuid);
    port.expect("the fixture port").value = value.to_string();
    sheet
}

#[test]
fn renaming_one_member_of_a_rail_splits_it() {
    let before = one_sheet();
    let after = with_label(one_sheet(), LABEL_R3_2, "AGND");
    let regroup = rename_regroup(&before, &after);
    assert!(regroup.joined.is_empty(), "{regroup:?}");
    assert_eq!(
        regroup.split,
        vec![(names(&["GND"]), vec![names(&["AGND"]), names(&["GND"])])]
    );
}

#[test]
fn renaming_one_of_two_ports_splits_the_rail() {
    let before = one_sheet();
    let after = with_port(one_sheet(), PWR1, "AGND");
    let regroup = rename_regroup(&before, &after);
    assert!(regroup.joined.is_empty(), "{regroup:?}");
    assert_eq!(
        regroup.split,
        vec![(names(&["GND"]), vec![names(&["AGND"]), names(&["GND"])])]
    );
}

#[test]
fn renaming_a_label_to_another_nets_name_joins_the_two() {
    let before = with_label(labels_only(), LABEL_R3_2, "X");
    let after = labels_only();
    let regroup = rename_regroup(&before, &after);
    assert!(regroup.split.is_empty(), "{regroup:?}");
    assert_eq!(regroup.joined, vec![vec![names(&["GND"]), names(&["X"])]]);
}

#[test]
fn renaming_a_net_to_a_name_no_other_net_has_regroups_nothing() {
    let before = with_label(labels_only(), LABEL_R3_2, "X");
    let after = with_label(labels_only(), LABEL_R3_2, "Y");
    let regroup = rename_regroup(&before, &after);
    assert!(regroup.is_empty(), "{regroup:?}");
}
