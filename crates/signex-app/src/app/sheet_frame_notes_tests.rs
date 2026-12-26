//! #4304, Caner (2026-12-24, delegated): a sheet whose frame settings hold a
//! value this build cannot use as written opens with the value in use, the
//! stored value kept, and one Messages line per such setting naming the
//! file, the setting, the value and the value in use. A readable frame says
//! nothing.

use std::path::PathBuf;

use signex_types::format::SnxSchematic;
use signex_types::schematic::{SchematicSheet, SheetFrameSettings};

use crate::app::Signex;

/// A sheet written with a custom frame, its frame table replaced by `table`
/// and read back as a file would be.
fn opened_sheet(table: &str) -> (String, SchematicSheet) {
    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        frame: SheetFrameSettings {
            show_border: false,
            ..SheetFrameSettings::default()
        },
        ..Default::default()
    };
    let text = SnxSchematic::new(sheet).write_string().expect("written");
    let start = text.find("[extras.sheet.frame]").expect("a frame table");
    let text = format!("{}[extras.sheet.frame]\n{table}\n", &text[..start]);
    let sheet = SnxSchematic::parse(&text).expect("read back").sheet;
    (text, sheet)
}

#[test]
fn an_opened_sheet_names_each_unread_frame_value_once() {
    let _ = crate::diagnostics::init_logging();
    let file = format!("frame-{}.snxsch", uuid::Uuid::now_v7());
    let border = format!(
        "{file}: this version cannot use the sheet frame setting show_border = \"no\", so true is in use"
    );
    let zones = format!(
        "{file}: this version cannot use the sheet frame setting horizontal_zones = 300, so 52 is in use"
    );
    let all = format!("{file}: this version cannot use");
    let before = crate::diagnostics::logged_count(&all);
    let (text, sheet) = opened_sheet("show_border = \"no\"\nhorizontal_zones = 300");
    let (mut app, _task) = Signex::new();
    app.open_schematic_tab(PathBuf::from(&file), "frame".into(), sheet);

    assert_eq!(crate::diagnostics::logged_count(&border), 1);
    assert_eq!(crate::diagnostics::logged_count(&zones), 1);
    assert_eq!(crate::diagnostics::logged_count(&all), before + 2);
    let engine = app
        .document_state
        .active_engine()
        .expect("the sheet opened");
    assert!(engine.document().frame.show_border);
    assert_eq!(engine.document().frame.horizontal_zones, 52);
    let saved = SnxSchematic::new(engine.document().clone())
        .write_string()
        .expect("written");
    assert_eq!(saved, text, "a save writes the values back unchanged");
    assert!(!app.document_state.is_document_dirty(&PathBuf::from(&file)));
}

#[test]
fn an_opened_sheet_with_a_readable_frame_says_nothing() {
    let _ = crate::diagnostics::init_logging();
    let file = format!("frame-{}.snxsch", uuid::Uuid::now_v7());
    let all = format!("{file}: this version cannot use");
    let (_, sheet) = opened_sheet("show_border = false\nhorizontal_zones = 52\nzone_font = 2");
    let (mut app, _task) = Signex::new();
    let lines = super::sheet_lines(&PathBuf::from(&file), &sheet, &app.ui_state.i18n);
    assert!(lines.is_empty(), "{lines:?}");
    app.open_schematic_tab(PathBuf::from(&file), "frame".into(), sheet);
    assert_eq!(crate::diagnostics::logged_count(&all), 0);
}
