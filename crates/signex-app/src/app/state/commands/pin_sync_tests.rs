//! The Messages lines of a Sync Sheet Pins, in en-US as the action always
//! wrote them.

use std::path::Path;

use signex_i18n::I18n;
use signex_types::object_id::SequentialIds;
use signex_types::schematic::{ChildSheet, Label, LabelType, Point, SchematicSheet, SheetPin};

use super::PendingFileSync;
use crate::app::core::event::NoticeBody;
use crate::app::state::placement_checks::sheet_after;

const FILE: &str = "child.snxsch";

/// A sheet with one symbol of [`FILE`], `height` mm high, that has the
/// generated pins `names`.
fn parent(height: f64, names: &[&str]) -> SchematicSheet {
    let symbol = signex_engine::child_sheet_from_corners(
        Point::new(100.0, 100.0),
        Point::new(130.0, 100.0 + height),
        "Child",
        &mut SequentialIds::default(),
    )
    .expect("big enough");
    let pins = (names.iter().enumerate())
        .map(|(row, name)| SheetPin {
            uuid: uuid::Uuid::now_v7(),
            name: (*name).to_string(),
            direction: "input".to_string(),
            position: Point::new(100.0, 102.54 + 2.54 * row as f64),
            rotation: 0.0,
            auto_generated: true,
            user_moved: false,
            font: Default::default(),
        })
        .collect();
    SchematicSheet {
        child_sheets: vec![ChildSheet {
            filename: FILE.to_string(),
            pins,
            ..symbol
        }],
        ..Default::default()
    }
}

/// The lines of syncing `parent` with a child file that has `labels`.
fn lines(parent: &SchematicSheet, labels: &[&str]) -> Vec<String> {
    let child = SchematicSheet {
        labels: (labels.iter())
            .map(|text| Label::new(*text, Point::new(10.0, 10.0), LabelType::Hierarchical))
            .collect(),
        ..Default::default()
    };
    let load = |_: &Path| Ok(Some(child.clone()));
    let sync = PendingFileSync::prepare(parent, FILE, Some(Path::new(FILE)), &load)
        .expect("the child is usable");
    let after = sheet_after(parent, &[sync.command()]).expect("reconciles");
    (sync.notices(&after).into_iter())
        .map(|notice| match notice.body {
            NoticeBody::Text(text) => text.render(I18n::en_us_ref()),
            NoticeBody::Engine(engine) => panic!("an engine notice: {engine:?}"),
        })
        .collect()
}

#[test]
fn each_result_of_a_sync_has_its_line() {
    let table: [(&[&str], &[&str], &str); 6] = [
        (
            &["A"],
            &["B", "C"],
            "updated pins for 'child.snxsch': added B, C; removed A",
        ),
        (
            &["A"],
            &["A", "B"],
            "updated pins for 'child.snxsch': added B",
        ),
        (
            &["A", "B"],
            &["A"],
            "updated pins for 'child.snxsch': removed B",
        ),
        (
            &["A"],
            &["A"],
            "pins for 'child.snxsch' already match its labels",
        ),
        (
            &["A"],
            &[],
            "'child.snxsch' has no hierarchical or global labels, so it exposes no ports; \
             its auto-generated sheet pins were removed",
        ),
        (
            &[],
            &[],
            "'child.snxsch' has no hierarchical or global labels, so it exposes no ports",
        ),
    ];
    for (pins, labels, line) in table {
        assert_eq!(
            lines(&parent(30.0, pins), labels),
            [format!("Sync Sheet Pins: {line}")]
        );
    }
}

#[test]
fn blank_labels_are_counted_before_the_result() {
    assert_eq!(
        lines(&parent(30.0, &["A"]), &["A", " ", ""]),
        [
            "Sync Sheet Pins: 'child.snxsch' has 2 Hierarchical or Global label(s) with blank \
             text; they name no port and were ignored",
            "Sync Sheet Pins: pins for 'child.snxsch' already match its labels",
        ]
    );
}

#[test]
fn a_port_without_a_free_slot_is_named_first() {
    let ports: Vec<String> = (0..40).map(|n| format!("P{n}")).collect();
    let ports: Vec<&str> = ports.iter().map(String::as_str).collect();
    let said = lines(&parent(10.0, &[]), &ports);
    let first = said.first().expect("a line");
    assert!(
        first.starts_with(
            "Sync Sheet Pins: no free slot on sheet symbol 'Child' ('child.snxsch') for P"
        ),
        "{first}"
    );
    assert!(
        first
            .ends_with("; enlarge the sheet symbol or move the wires on its edge, then sync again"),
        "{first}"
    );
}
