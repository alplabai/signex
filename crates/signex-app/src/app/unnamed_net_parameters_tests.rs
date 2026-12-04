//! #3529, Caner (2026-12-04): a sheet whose file keeps a net parameter under
//! an auto net name (`N$k`) no label or power port gives opens with the row
//! unchanged, and Messages names the sheet, the net and the row once.

use std::path::PathBuf;

use signex_types::format::SnxSchematic;
use signex_types::schematic::{Label, LabelType, NetParameter, Point, SchematicSheet, Wire};

use crate::app::Signex;

fn voltage() -> Vec<NetParameter> {
    vec![NetParameter {
        name: "Voltage".to_string(),
        value: "3.3".to_string(),
    }]
}

/// An unlabelled wire, and `Voltage` kept under `N$2`; written and read back
/// as a file would be.
fn saved_sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    sheet.wires.push(Wire {
        uuid: uuid::Uuid::from_u128(1),
        start: Point::new(0.0, 0.0),
        end: Point::new(20.0, 0.0),
        ..Default::default()
    });
    sheet.net_parameters.insert("N$2".to_string(), voltage());
    let text = SnxSchematic::new(sheet).write_string().expect("written");
    SnxSchematic::parse(&text).expect("read back").sheet
}

#[test]
fn an_opened_sheet_keeps_a_row_under_an_auto_name_and_says_so_once() {
    let _ = crate::diagnostics::init_logging();
    let file = format!("unnamed-{}.snxsch", uuid::Uuid::now_v7());
    let needle = format!("{file}: parameter Voltage is kept under net N$2");
    let before = crate::diagnostics::logged_count(&needle);
    let (mut app, _task) = Signex::new();
    app.open_schematic_tab(PathBuf::from(&file), "unnamed".into(), saved_sheet());

    assert_eq!(crate::diagnostics::logged_count(&needle), before + 1);
    let engine = app
        .document_state
        .active_engine()
        .expect("the sheet opened");
    assert_eq!(
        engine.document().net_parameters["N$2"],
        voltage(),
        "kept as it was"
    );
    assert_eq!(engine.document().net_parameters.len(), 1, "moved nowhere");
    assert!(!app.document_state.is_document_dirty(&PathBuf::from(&file)));
}

#[test]
fn a_label_that_reads_like_an_auto_name_says_nothing() {
    let mut sheet = saved_sheet();
    sheet
        .labels
        .push(Label::new("N$2", Point::new(0.0, 0.0), LabelType::Net));
    let lines = super::sheet_lines(
        std::path::Path::new("named.snxsch"),
        &sheet,
        &signex_i18n::I18n::en_us(),
    );
    assert!(lines.is_empty(), "{lines:?}");
}
