//! #4367 review: an Update from library to a body that holds a picture
//! notes the picture's copy into the project, read on the worker as a
//! placement reads it, so the next save writes it.

use std::path::Path;
use std::sync::Arc;

use serde_json::json;
use signex_types::image_asset::content_hash;
use signex_types::schematic::{
    Graphic, LibGraphic, LibPin, LibSymbol, Pin, PinDirection, PinShapeStyle, Point, SchImage,
    SchematicSheet, Symbol,
};

use crate::app::handlers::menu::export::tests::{app_workspace, open_with};
use crate::app::{Message, Signex};
use crate::library::drift::{ClosedRead, SymbolRead, SymbolsRead};
use crate::library::messages::{LibraryMessage, LibraryPicture};

const DIR: &str = "/p4367";
const LIB_ID: &str = "Lib4367:Logo";

/// A one-unit body whose pin is on the unit its part is placed as, so an
/// Update to it is not refused as removing that unit.
fn body(description: &str, picture: Option<&SchImage>) -> LibSymbol {
    let mut body: LibSymbol =
        serde_json::from_value(json!({ "id": LIB_ID, "description": description }))
            .expect("lib symbol");
    body.pins.push(LibPin {
        unit: 1,
        body_style: 1,
        pin: Pin {
            direction: PinDirection::Passive,
            shape_style: PinShapeStyle::Plain,
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            length: 2.54,
            name: "A".into(),
            number: "1".into(),
            visible: true,
            name_visible: true,
            number_visible: true,
            inside_mark: None,
        },
    });
    if let Some(image) = picture {
        body.graphics.push(LibGraphic {
            unit: 0,
            body_style: 1,
            graphic: Graphic::Image(image.clone()),
            authored_fill: None,
        });
    }
    body
}

/// A sheet placing one part of the old body, which holds no picture.
fn sheet() -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    let key = sheet.embed_body(body("old", None)).expect("embed");
    sheet.symbols.push(Symbol {
        uuid: uuid::Uuid::now_v7(),
        lib_id: LIB_ID.into(),
        body_ref: key,
        reference: "LOGO1".into(),
        ..Default::default()
    });
    sheet
}

/// The worker's answer for `sheet`: the fresh body with its picture, read
/// from the library.
fn update_read(app: &Signex, sheet: &Path, fresh: LibSymbol, picture: LibraryPicture) -> Message {
    let read = SymbolsRead {
        sheet: sheet.to_path_buf(),
        engine_instance: app.document_state.engines[sheet].instance_id(),
        any_unchecked: false,
        scan_failed: false,
        tracks_pending: false,
        problem: None,
        reads: vec![SymbolRead {
            lib_id: LIB_ID.into(),
            symbol: Ok(fresh),
            stamps: Vec::new(),
            skipped: Vec::new(),
            part_syncs: Vec::new(),
            held_back: false,
            pictures: vec![picture],
        }],
        only: None,
        closed: ClosedRead::default(),
    };
    Message::Library(LibraryMessage::LibraryUpdateSymbolsRead(Box::new(read)))
}

#[test]
fn an_update_to_a_body_with_a_picture_notes_its_copy() {
    let mut app = app_workspace(DIR, &["a.snxsch"]);
    let sheet = Path::new(DIR).join("a.snxsch");
    open_with(&mut app.document_state, &sheet, self::sheet());
    let bytes: Arc<[u8]> = b"\x89PNG-4367-update".as_slice().into();
    let hash = content_hash(&bytes);
    let image = SchImage::new(
        uuid::Uuid::from_u128(0x4367),
        Point::new(-2.0, -1.0),
        (4.0, 2.0),
        format!("assets/images/{hash}.png"),
        hash.clone(),
    );
    let picture = LibraryPicture {
        file: image.file.clone(),
        hash: hash.clone(),
        read: Ok(bytes),
    };

    let fresh = body("new", Some(&image));
    let _ = app.update(update_read(&app, &sheet, fresh, picture));

    let doc = app.document_state.engines[&sheet].document();
    assert!(
        doc.body_images().any(|placed| *placed == image),
        "the sheet holds the fresh body with its picture"
    );
    let [copy] = app.document_state.image_copies.as_slice() else {
        panic!("one copy: {:?}", app.document_state.image_copies);
    };
    assert_eq!(copy.root, Path::new(DIR), "into the project's folder");
    assert_eq!(
        (copy.file.as_str(), copy.hash.as_str()),
        (image.file.as_str(), hash.as_str())
    );
    assert!(app.sheet_owes_image_copy(&sheet), "the save owes it");
}
