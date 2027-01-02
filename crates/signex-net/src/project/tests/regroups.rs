//! #4071: an edit's joined and split nets are read off the pins, whatever the
//! names say. Each case renames what a rail rename renames, by hand.

use signex_types::project::ChannelNaming;
use signex_types::schematic::{LabelType, SchematicSheet};

use crate::join_cases::label_port_join::{GND, Project, one_sheet};
use crate::join_cases::rail_names::{OTHER, RAIL, bus_member, pin_bound_to_port, two_names};
use crate::{NetJoin, NetRegroups, project_net_regroups};

/// `project` with the ports and the labels that join them by name renamed.
fn renamed(mut project: Project, old: &str, new: &str) -> Project {
    for sheet in project.sheets.values_mut() {
        rename_on(sheet, old, new);
    }
    project
}

/// Every local label of the fixtures on a renamed sheet joins its port.
fn rename_on(sheet: &mut SchematicSheet, old: &str, new: &str) {
    let has_port = sheet.symbols.iter().any(|s| s.is_power && s.value == old);
    for port in sheet.symbols.iter_mut().filter(|s| s.is_power) {
        if port.value == old {
            port.value = new.to_string();
        }
    }
    for label in sheet.labels.iter_mut().filter(|l| l.text == old) {
        let joins = match label.label_type {
            LabelType::Net => has_port,
            kind => crate::label_joins_by_name(kind),
        };
        if joins {
            label.text = new.to_string();
        }
    }
}

fn regroups(project: &Project, old: &str, new: &str) -> NetRegroups {
    let after = renamed(project.clone(), old, new);
    project_net_regroups(&project.graph(), &after.graph(), &ChannelNaming::default())
}

fn page(sheet: SchematicSheet) -> Project {
    Project::of_pages(vec![("a.snxsch", sheet)])
}

#[test]
fn a_net_that_only_got_another_name_is_no_change() {
    let project = page(one_sheet());
    assert_eq!(regroups(&project, GND, "AGND"), NetRegroups::default());
}

#[test]
fn a_name_in_use_joins_the_two_nets() {
    let found = regroups(&page(two_names()), RAIL, OTHER);
    let [NetJoin { from, into, .. }] = found.joins.as_slice() else {
        panic!("one join: {found:?}");
    };
    let mut from = from.clone();
    from.sort();
    assert_eq!(from, [RAIL, OTHER]);
    assert_eq!(into, OTHER);
    assert!(found.splits.is_empty(), "{found:?}");
}

/// The Port goes with the rail; the sheet pin above it, and the sheet entry
/// when there is one, keep the old name.
#[test]
fn a_sheet_pin_bound_to_a_renamed_port_splits_the_net() {
    for with_entry in [true, false] {
        let found = regroups(&pin_bound_to_port(with_entry), GND, "AGND");
        assert!(found.joins.is_empty(), "{found:?}");
        let [split] = found.splits.as_slice() else {
            panic!("{with_entry}: one split: {found:?}");
        };
        assert_eq!(split.from, GND);
        assert_eq!(split.into.len(), 2, "{split:?}");
    }
}

#[test]
fn a_bus_member_of_the_old_name_splits_the_net() {
    let found = regroups(&bus_member(), GND, "AGND");
    assert!(found.joins.is_empty(), "{found:?}");
    assert_eq!(found.splits.len(), 1, "{found:?}");
    assert_eq!(found.splits[0].from, GND);
}

/// #4068: sheet A's only port renamed from VCC to sheet B's GND joins the two
/// sheets' nets, and the join names both sheets.
#[test]
fn a_join_through_another_sheet_names_both_sheets() {
    use crate::SheetKey;
    use crate::join_cases::label_port_join::{PWR1, SHEET_A, SHEET_B, one_sheet, port_sheet};
    let mut a = one_sheet();
    a.labels.clear();
    let port = a.symbols.iter_mut().find(|s| s.uuid == PWR1);
    port.expect("the fixture port").value = "VCC".into();
    let before = Project::of_pages(vec![(SHEET_A, a.clone()), (SHEET_B, port_sheet())]);
    let mut after = before.clone();
    let sheet = after
        .sheets
        .get_mut(&SheetKey::new(SHEET_A))
        .expect("sheet A");
    let port = sheet.symbols.iter_mut().find(|s| s.uuid == PWR1);
    port.expect("the fixture port").value = GND.into();
    let found = project_net_regroups(&before.graph(), &after.graph(), &ChannelNaming::default());
    let [join] = found.joins.as_slice() else {
        panic!("one join: {found:?}");
    };
    let mut from = join.from.clone();
    from.sort();
    assert_eq!(from, [GND, "VCC"]);
    assert_eq!(
        join.sheets,
        [SheetKey::new(SHEET_A), SheetKey::new(SHEET_B)]
    );
    assert!(found.splits.is_empty(), "{found:?}");
}
