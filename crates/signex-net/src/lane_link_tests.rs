//! The lane ↔ net rule (#3522): binding, exact name, a unique match
//! ignoring case, sheet before project; and a diagram is never a netlist
//! input.

use signex_types::format::UnknownFields;
use signex_types::schematic::{
    LabelType, LaneBinding, Point, SchDrawing, SchTimingDiagram, SchematicSheet,
};
use uuid::Uuid;

use crate::fixtures::{empty_sheet, label, pt, wire};
use crate::{LaneHow, NetNames, build_netlist, lanes_on_net, link_lanes, sheet_lane_nets};

fn names(list: &[&str]) -> Vec<String> {
    list.iter().map(|n| n.to_string()).collect()
}

fn binding(lane: u32, lane_name: &str, net: &str) -> LaneBinding {
    LaneBinding {
        lane,
        lane_name: lane_name.into(),
        net: net.into(),
        unknown: UnknownFields::default(),
    }
}

#[test]
fn an_exact_name_links_and_a_spacer_has_no_link() {
    let nets = NetNames::new(names(&["SCK", "MOSI"]), Vec::new());
    let links = link_lanes(&[(0, "SCK"), (1, ""), (2, "MOSI")], &[], &nets);
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].net.as_deref(), Some("SCK"));
    assert_eq!(links[0].how, LaneHow::Exact);
    assert_eq!(links[1].lane, 2);
}

#[test]
fn case_fold_only_when_unique() {
    let unique = NetNames::new(names(&["SCK"]), Vec::new());
    let link = &link_lanes(&[(0, "sck")], &[], &unique)[0];
    assert_eq!(link.net.as_deref(), Some("SCK"));
    assert_eq!(link.how, LaneHow::CaseFolded);

    let two = NetNames::new(Vec::new(), names(&["HOLD_N", "Hold_N"]));
    let link = &link_lanes(&[(0, "hold_n")], &[], &two)[0];
    assert_eq!(link.net, None, "two matches ignoring case bind nothing");
    assert_eq!(link.how, LaneHow::Ambiguous);
    assert_eq!(link.candidates, names(&["HOLD_N", "Hold_N"]));
}

#[test]
fn an_ambiguous_lane_is_not_auto_bound_and_no_net_is_none() {
    let nets = NetNames::new(names(&["CS", "cs"]), Vec::new());
    let links = link_lanes(&[(0, "Cs"), (1, "WP_N")], &[], &nets);
    assert_eq!(links[0].how, LaneHow::Ambiguous);
    assert!(lanes_on_net(&links, "CS").is_empty());
    assert!(lanes_on_net(&links, "cs").is_empty());
    assert_eq!(links[1].how, LaneHow::None);
    assert_eq!(links[1].net, None);
}

#[test]
fn the_sheet_scope_answers_before_the_project() {
    // One match on the sheet, another on a second sheet: the sheet's wins.
    let nets = NetNames::new(names(&["Clk"]), names(&["CLK"]));
    let link = &link_lanes(&[(0, "clk")], &[], &nets)[0];
    assert_eq!(link.net.as_deref(), Some("Clk"));
    assert_eq!(link.how, LaneHow::CaseFolded);
    // None on the sheet: the project's one match links.
    let nets = NetNames::new(Vec::new(), names(&["CLK"]));
    assert_eq!(
        link_lanes(&[(0, "clk")], &[], &nets)[0].net.as_deref(),
        Some("CLK")
    );
}

#[test]
fn a_bound_lane_follows_its_bus_member() {
    let mut sheet = empty_sheet();
    sheet
        .labels
        .push(label("D[0..7]", pt(0.0, 0.0), LabelType::Net));
    let nets = NetNames::of_sheet(&sheet);
    assert!(nets.contains("D3"), "bus members are lane nets: {nets:?}");
    let bound = [binding(4, "DATA3", "D3")];
    let links = link_lanes(&[(0, "SCK"), (4, "DATA3")], &bound, &nets);
    assert_eq!(links[1].net.as_deref(), Some("D3"));
    assert_eq!(links[1].how, LaneHow::Bound);
    assert_eq!(links[1].stale_as, None);
    assert_eq!(lanes_on_net(&links, "D3"), [4]);
}

#[test]
fn a_stale_binding_is_kept_and_shown_stale() {
    let nets = NetNames::new(names(&["D2", "DQ2"]), Vec::new());
    let bound = [binding(6, "DATA2", "D2")];
    let link = &link_lanes(&[(6, "DQ2")], &bound, &nets)[0];
    // Kept on its net, never moved to the net of the lane's new name.
    assert_eq!(link.net.as_deref(), Some("D2"));
    assert_eq!(link.how, LaneHow::Bound);
    assert_eq!(link.stale_as.as_deref(), Some("DATA2"));
}

#[test]
fn a_binding_to_a_net_not_in_scope_is_unmatched() {
    // NOPE was never a net; SCK was renamed CLK after the bind.
    let nets = NetNames::new(names(&["CLK", "MOSI"]), names(&["MISO"]));
    let bound = [binding(0, "DATA", "NOPE"), binding(1, "SCK", "SCK")];
    let links = link_lanes(&[(0, "DATA"), (1, "SCK")], &bound, &nets);
    for (link, net) in links.iter().zip(["NOPE", "SCK"]) {
        assert_eq!(link.how, LaneHow::None, "{link:?}");
        assert_eq!(link.net, None);
        assert_eq!(link.missing_net.as_deref(), Some(net));
        assert_eq!(link.stale_as, None);
    }
    // The lane's own name is not tried: SCK is bound, its net is gone.
    assert!(lanes_on_net(&links, "SCK").is_empty());
    // A binding to a project net is in scope.
    let bound = [binding(0, "DATA", "MISO")];
    let link = &link_lanes(&[(0, "DATA")], &bound, &nets)[0];
    assert_eq!(link.how, LaneHow::Bound);
    assert_eq!(link.missing_net, None);
    assert!(!link.unchecked);
}

/// #3682: a lane bound to " VCC " follows the net now shown as VCC (one
/// join key); it is bound, not missing. Inner spaces still tell apart.
#[test]
fn a_binding_to_a_padded_spelling_follows_the_net_by_its_key() {
    let nets = NetNames::new(names(&["VCC", "TX_CH1"]), Vec::new());
    let bound = [binding(0, "PWR", " VCC "), binding(1, "TX", "TX _CH1")];
    let links = link_lanes(&[(0, "PWR"), (1, "TX")], &bound, &nets);
    assert_eq!(links[0].how, LaneHow::Bound, "{:?}", links[0]);
    assert_eq!(links[0].missing_net, None);
    assert_eq!(links[0].net.as_deref(), Some("VCC"));
    assert_eq!(lanes_on_net(&links, "VCC"), [0]);
    assert_eq!(links[1].missing_net.as_deref(), Some("TX _CH1"));
}

/// #3575 S4: with a sheet of the project left out, a net the names lack
/// may be on it, so the binding stands, not checked; a net in scope is
/// checked as before.
#[test]
fn a_binding_out_of_scope_stays_bound_while_a_sheet_is_left_out() {
    let nets = NetNames::new(names(&["CLK"]), Vec::new()).with_closed_sheets(2);
    assert!(!nets.is_complete());
    let bound = [binding(0, "CS", "SPI_CS"), binding(1, "CLK", "CLK")];
    let links = link_lanes(&[(0, "CS"), (1, "CLK")], &bound, &nets);
    assert_eq!(links[0].how, LaneHow::Bound);
    assert_eq!(links[0].net.as_deref(), Some("SPI_CS"));
    assert_eq!(links[0].missing_net, None);
    assert!(links[0].unchecked);
    assert_eq!(links[1].how, LaneHow::Bound);
    assert!(!links[1].unchecked, "a net in scope is checked");
    assert!(NetNames::new(names(&["CLK"]), Vec::new()).is_complete());
}

#[test]
fn sheet_lane_nets_are_labels_power_and_bus_members_once() {
    let mut sheet = empty_sheet();
    for text in ["SCK", "SCK", "A[0..1]"] {
        sheet.labels.push(label(text, pt(0.0, 0.0), LabelType::Net));
    }
    assert_eq!(sheet_lane_nets(&sheet), names(&["A0", "A1", "SCK"]));
}

fn spi_sheet() -> SchematicSheet {
    let mut sheet = empty_sheet();
    sheet
        .wires
        .push(wire(Point::new(0.0, 0.0), Point::new(10.0, 0.0)));
    sheet
        .labels
        .push(label("SCK", pt(0.0, 0.0), LabelType::Net));
    sheet
}

#[test]
fn a_timing_diagram_adds_no_net() {
    let without = spi_sheet();
    let mut with = without.clone();
    let mut diagram = SchTimingDiagram::new(
        Uuid::from_u128(7),
        Point::new(0.0, 0.0),
        r#"{ signal: [{ name: "SCK", wave: "p..." }, { name: "MISO", wave: "x=x." }] }"#
            .to_string(),
        [40.0, 10.0],
    );
    diagram.bindings.push(binding(1, "MISO", "NEW_NET"));
    with.drawings.push(SchDrawing::TimingDiagram(diagram));
    assert_eq!(build_netlist(&with), build_netlist(&without));
    assert_eq!(sheet_lane_nets(&with), sheet_lane_nets(&without));
}
