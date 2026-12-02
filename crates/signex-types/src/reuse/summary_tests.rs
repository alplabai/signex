use serde_json::json;
use uuid::Uuid;

use super::summary::{THUMBNAIL_MAX_ITEMS, summarize};
use crate::schematic::{Label, LabelType, Point, SchematicSheet, Symbol, Wire};

fn wire(n: u128, from: (f64, f64), to: (f64, f64)) -> Wire {
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(n),
        "start": { "x": from.0, "y": from.1 },
        "end": { "x": to.0, "y": to.1 },
    }))
    .unwrap()
}

fn label(n: u128, kind: LabelType) -> Label {
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(n),
        "text": "SDA",
        "position": { "x": 0.0, "y": 0.0 },
        "label_type": kind,
    }))
    .unwrap()
}

fn part(at: (f64, f64), is_power: bool) -> Symbol {
    Symbol {
        position: Point::new(at.0, at.1),
        is_power,
        ..Symbol::default()
    }
}

#[test]
fn a_snippet_counts_its_parts_wires_and_net_labels_but_not_power_ports() {
    let sheet = SchematicSheet {
        symbols: vec![
            part((10.0, 10.0), false),
            part((20.0, 10.0), false),
            part((15.0, 30.0), true),
        ],
        wires: vec![
            wire(1, (0.0, 10.0), (10.0, 10.0)),
            wire(2, (10.0, 10.0), (20.0, 10.0)),
            wire(3, (20.0, 10.0), (30.0, 10.0)),
        ],
        labels: vec![
            label(4, LabelType::Net),
            label(5, LabelType::Global),
            label(6, LabelType::Power),
        ],
        ..Default::default()
    };
    let summary = summarize(&sheet);
    assert_eq!(summary.parts, 2);
    assert_eq!(summary.wires, 3);
    assert_eq!(summary.net_labels, 2);
    assert_eq!(summary.thumbnail.wires.len(), 3);
    assert_eq!(summary.thumbnail.parts.len(), 2);
}

#[test]
fn a_thumbnail_fits_the_unit_square_with_its_shorter_side_centred() {
    let sheet = SchematicSheet {
        wires: vec![wire(1, (100.0, 50.0), (140.0, 50.0))],
        ..Default::default()
    };
    let thumb = summarize(&sheet).thumbnail;
    assert_eq!(thumb.wires, vec![[(0.0, 0.5), (1.0, 0.5)]]);
    let tall = SchematicSheet {
        wires: vec![wire(1, (5.0, 0.0), (5.0, 8.0))],
        ..Default::default()
    };
    assert_eq!(
        summarize(&tall).thumbnail.wires,
        vec![[(0.5, 0.0), (0.5, 1.0)]]
    );
}

#[test]
fn an_empty_or_huge_snippet_still_has_a_bounded_thumbnail() {
    assert!(summarize(&SchematicSheet::default()).thumbnail.is_empty());
    let many = SchematicSheet {
        wires: (0..(THUMBNAIL_MAX_ITEMS as u128 + 50))
            .map(|n| wire(n, (0.0, n as f64), (5.0, n as f64)))
            .collect(),
        ..Default::default()
    };
    let summary = summarize(&many);
    assert_eq!(
        summary.wires,
        THUMBNAIL_MAX_ITEMS + 50,
        "the count is exact"
    );
    assert_eq!(summary.thumbnail.wires.len(), THUMBNAIL_MAX_ITEMS);
    for [a, b] in &summary.thumbnail.wires {
        for (x, y) in [a, b] {
            assert!((0.0..=1.0).contains(x) && (0.0..=1.0).contains(y));
        }
    }
}
