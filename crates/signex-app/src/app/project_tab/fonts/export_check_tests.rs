//! #4410: the font read checks each face for a schematic export off the UI
//! thread, and the check is kept when the read lands, so an export only
//! sums the stored results. Driven through `Signex::update`, from the file
//! the picker answered to the landed read.

use signex_types::schematic::{HAlign, Point, SchematicSheet, TextNote, VAlign};

use super::spare_font;
use super::tests::{app, pick, project_dir, source};

/// The family `spare_font('8')` gives; no other test takes the tag.
const FAMILY: &str = "Robot8";

/// A sheet with one note in `family`: what the export prints.
fn sheet_in(family: &str) -> SchematicSheet {
    let note = TextNote {
        uuid: uuid::Uuid::from_u128(0x4410),
        text: "HEH".to_string(),
        position: Point::new(20.0, 20.0),
        rotation: 0.0,
        font_size: 1.27,
        justify_h: HAlign::Left,
        justify_v: VAlign::Bottom,
        font_family: Some(family.to_string()),
        style: Default::default(),
        locked: false,
        format: Default::default(),
        rich: Default::default(),
        fill: None,
        border_color: None,
        text_color: None,
        author: None,
    };
    SchematicSheet {
        text_notes: vec![note],
        ..Default::default()
    }
}

#[test]
fn a_landed_font_read_keeps_each_faces_export_check() {
    let (mut app, id, _dir) = app();
    let dir = project_dir(&app);
    let sheet = dir.join("a.snxsch");
    let printed = sheet_in(FAMILY);
    let faces =
        |app: &crate::app::Signex| (app.document_state).export_project_faces(&sheet, [&printed]);
    assert!(faces(&app).is_empty(), "control: no font read yet");

    let outside = tempfile::tempdir().expect("a folder");
    let file = source(outside.path(), "House.ttf", &spare_font('8'));
    pick(&mut app, id, &file);
    let drawn = faces(&app);
    crate::fonts::project_fonts::forget(&dir);

    assert!(
        !drawn.is_empty(),
        "the read checked the face and the export draws it"
    );
    assert_eq!(drawn.undrawn(FAMILY), None);
}
