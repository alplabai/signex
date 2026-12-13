//! #3740: the F5 palette derives the active sheet's nets once per sheet
//! revision, however many parts of a view read them, and finds the wire
//! under every label in one pass over the wires.

use std::path::PathBuf;

use super::net_color_driver::{add_sheet_with, color};
use super::net_color_palette::palette_rows;
use crate::app::handlers::canvas::net_color_click::WIRES_THROUGH_TESTS;
use crate::app::state::document_memos::PALETTE_DERIVATIONS;
use crate::app::{Message, NetColorMsg, Signex};
use signex_types::schematic::{Label, LabelType, Point, SchematicSheet, Wire};

/// How many palette derivations this thread ran.
fn derivations() -> usize {
    PALETTE_DERIVATIONS.with(std::cell::Cell::get)
}

/// How many point-on-wire tests the palette's wire lookup ran on this thread.
fn wire_tests() -> usize {
    WIRES_THROUGH_TESTS.with(std::cell::Cell::get)
}

fn empty_sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    }
}

fn wire(start: Point, end: Point) -> Wire {
    Wire {
        uuid: uuid::Uuid::now_v7(),
        start,
        end,
        ..Default::default()
    }
}

/// `count` nets 50 mm apart: a 10 mm wire each, its label `Nnnn` at the
/// wire's left end.
fn sheet_of(count: usize) -> SchematicSheet {
    let mut sheet = empty_sheet();
    for i in 0..count {
        let y = 50.0 * i as f64;
        sheet
            .wires
            .push(wire(Point::new(0.0, y), Point::new(10.0, y)));
        sheet.labels.push(Label::new(
            format!("N{i:03}"),
            Point::new(0.0, y),
            LabelType::Net,
        ));
    }
    sheet
}

/// What one view of the palette reads (the list, the title bar's count and
/// subtitle, the custom picker's colour) derives the nets once; an edit is
/// a new revision, read afresh, and then shared again.
#[test]
fn one_view_of_the_palette_derives_the_nets_once_per_revision() {
    let (mut app, _task) = Signex::new();
    let path = PathBuf::from("memo.snxsch");
    add_sheet_with(&mut app, &path, sheet_of(3));
    let before = derivations();
    let list = app.palette_list();
    let subtitle = app.net_color_palette_subtitle();
    let count = app.palette_net_count();
    let colour = app.palette_net_color("N000");
    assert_eq!(
        derivations() - before,
        1,
        "one derivation for the whole view"
    );
    assert_eq!((list.total, count, colour), (3, 3, None));
    assert!(!subtitle.is_empty());

    let _ = app.update(Message::NetColor(NetColorMsg::Set {
        net: "N001".into(),
        color: Some(color(90)),
    }));
    let edited = derivations();
    assert_eq!(app.palette_net_color("N001"), Some(color(90)));
    assert_eq!(app.palette_list().rows[0].net, "N001", "coloured first");
    assert!(derivations() - edited <= 1);
    let settled = derivations();
    let _ = app.palette_list();
    let _ = app.palette_net_count();
    assert_eq!(derivations(), settled, "the edited revision is shared too");
}

/// Each wire is tested against the labels near it, not every label: 200
/// nets take a test or two per wire, not one per wire and label.
#[test]
fn the_wires_under_the_labels_are_found_in_one_pass() {
    let mut sheet = sheet_of(200);
    let first = sheet.wires[0].uuid;
    sheet.net_colors.insert(first, color(40));
    let before = wire_tests();
    let rows = palette_rows(&sheet, "");
    let tests = wire_tests() - before;
    assert_eq!(rows.len(), 200);
    assert_eq!(rows[0].net, "N000");
    assert_eq!(rows[0].color, Some(color(40)));
    assert!(rows[1..].iter().all(|row| row.color.is_none()));
    assert!(tests <= 2 * 200, "{tests} point-on-wire tests");
}

/// A label where two wires cross reads the first wire in sheet order, as
/// the net-colour pen does.
#[test]
fn a_label_on_crossing_wires_reads_the_first_wire() {
    let mut sheet = empty_sheet();
    let across = wire(Point::new(-5.0, 0.0), Point::new(5.0, 0.0));
    let down = wire(Point::new(0.0, -5.0), Point::new(0.0, 5.0));
    sheet.net_colors.insert(down.uuid, color(10));
    sheet.wires = vec![across, down];
    sheet
        .labels
        .push(Label::new("X", Point::new(0.0, 0.0), LabelType::Net));
    assert_eq!(palette_rows(&sheet, "")[0].color, None);
    sheet.wires.reverse();
    assert_eq!(palette_rows(&sheet, "")[0].color, Some(color(10)));
}

/// A label midway along a wire longer than the lookup's grid cells still
/// finds it.
#[test]
fn a_label_midway_along_a_long_wire_reads_its_colour() {
    let mut sheet = empty_sheet();
    let long = wire(Point::new(0.0, 0.0), Point::new(1000.0, 0.0));
    sheet.net_colors.insert(long.uuid, color(20));
    sheet.wires.push(long);
    sheet
        .labels
        .push(Label::new("LONG", Point::new(500.0, 0.0), LabelType::Net));
    sheet
        .labels
        .push(Label::new("OFF", Point::new(500.0, 0.2), LabelType::Net));
    let rows = palette_rows(&sheet, "");
    assert_eq!(rows[0].net, "LONG");
    assert_eq!(rows[0].color, Some(color(20)));
    assert_eq!(rows[1].color, None, "0.2 mm off the wire is not on it");
}
