//! #4304, Caner after the review of #4313: a frame change drops the value
//! kept unread for the setting it changes, for good, as #4210 does for a
//! project setting; an undo brings the sheet back whole.

use crate::*;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{SchematicSheet, SheetFrameSettings};

/// A sheet read from a file whose frame holds a flag that is not a bool and
/// a zone count out of range (in use: on, and 52).
fn sheet_with_kept_values() -> SchematicSheet {
    let text = SnxSchematic::new(SchematicSheet {
        frame: SheetFrameSettings {
            show_border: false,
            ..SheetFrameSettings::default()
        },
        ..SchematicSheet::default()
    })
    .write_string()
    .expect("written");
    let start = text.find("[extras.sheet.frame]").expect("a frame table");
    let table = "[extras.sheet.frame]\nshow_border = \"no\"\nhorizontal_zones = 300\n";
    let text = format!("{}{table}", &text[..start]);
    SnxSchematic::parse(&text).expect("reads").sheet
}

fn kept(engine: &Engine) -> Vec<&'static str> {
    let unread = engine.document().unread_frame_values();
    unread.iter().map(|value| value.key).collect()
}

fn set_zones(engine: &mut Engine, zones: u8) {
    let settings = SheetFrameSettings {
        horizontal_zones: zones,
        ..engine.document().frame
    };
    engine
        .execute(Command::SetSheetFrame { settings })
        .expect("the frame is set");
}

#[test]
fn a_frame_change_drops_the_kept_value_of_the_setting_it_changes() {
    let mut engine = Engine::new(sheet_with_kept_values()).expect("engine");
    assert_eq!(kept(&engine), ["show_border", "horizontal_zones"]);

    set_zones(&mut engine, 12);
    assert_eq!(
        kept(&engine),
        ["show_border"],
        "the other setting keeps its own"
    );
    set_zones(&mut engine, 52);
    assert_eq!(engine.document().frame.horizontal_zones, 52);
    assert_eq!(
        kept(&engine),
        ["show_border"],
        "changed back, it stays gone"
    );

    engine.undo().expect("undo").expect("a step was undone");
    engine.undo().expect("undo").expect("a step was undone");
    assert_eq!(kept(&engine), ["show_border", "horizontal_zones"]);
}
