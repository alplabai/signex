//! The list's `nets` is held per sheet: a name two sheets each use for a net
//! of their own is two entries, never one net with both sheets' pins.

use std::path::Path;

use serde_json::json;

use super::ListNets;

fn pins(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// `N$1` on two sheets is two nets, each keyed by its sheet's file name; a
/// name one sheet uses keeps its bare key, and its pins add up once each.
#[test]
fn a_name_on_two_sheets_is_two_nets_keyed_by_sheet() {
    let top = Path::new("/project/top.snxsch");
    let child = Path::new("/project/child.snxsch");
    let mut list = ListNets::default();
    list.add(top, "N$1", pins(&["R1.1"]));
    list.add(child, "N$1", pins(&["C1.2"]));
    list.add(top, "SIG", pins(&["R1.2"]));
    list.add(top, "SIG", pins(&["R1.2", "R2.1"]));

    let mut answer = json!({"changed": true});
    list.add_to(&mut answer);
    assert_eq!(
        answer["nets"],
        json!({
            "top.snxsch:N$1": {"pins": ["R1.1"]},
            "child.snxsch:N$1": {"pins": ["C1.2"]},
            "SIG": {"pins": ["R1.2", "R2.1"]},
        }),
        "{answer}"
    );
    assert_eq!(answer["changed"], true, "{answer}");
}

/// A list that touched no net adds no field.
#[test]
fn a_list_that_touched_no_net_answers_as_before() {
    let mut answer = json!({"changed": true});
    ListNets::default().add_to(&mut answer);
    assert_eq!(answer, json!({"changed": true}));
}
