//! #4367: the pictures of a part placed from a library. Its picture waits as
//! a copy into the project and is written when the sheet is saved; a picture
//! the library could not give is said and drawn as the placeholder; a part
//! placed mirrored draws the flipped picture.

use std::io::Cursor;
use std::sync::Arc;

use signex_types::image_asset::{ImageReadError, content_hash};
use signex_types::schematic::{
    Graphic, LibGraphic, LibSymbol, Point, SchImage, SchematicSheet, Symbol,
};

use super::tests::{app_in, empty_sheet, land_image_messages, write};
use super::{ImageEntry, ImageKey};
use crate::library::messages::LibraryPicture;

/// A real 4 x 2 PNG, so the picture decodes and can be flipped.
pub(crate) fn png_bytes() -> Vec<u8> {
    let picture = image::RgbaImage::from_pixel(4, 2, image::Rgba([10, 20, 30, 255]));
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(picture)
        .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("encode");
    png
}

pub(crate) fn picture_of(bytes: &[u8]) -> SchImage {
    let hash = content_hash(bytes);
    SchImage::new(
        uuid::Uuid::from_u128(0x4367),
        Point::new(-2.0, -1.0),
        (4.0, 2.0),
        format!("assets/images/{hash}.png"),
        hash,
    )
}

/// A sheet holding the body `lib:logo` with `image`, and one part of it.
pub(crate) fn sheet_with_part(image: &SchImage, mirror_y: bool) -> SchematicSheet {
    let mut body: LibSymbol = serde_json::from_str(r#"{"id":"lib:logo"}"#).expect("body");
    body.graphics.push(LibGraphic {
        unit: 0,
        body_style: 1,
        graphic: Graphic::Image(image.clone()),
        authored_fill: None,
    });
    let mut sheet = empty_sheet();
    sheet.lib_symbols.insert("lib:logo".into(), body);
    sheet.symbols.push(Symbol {
        lib_id: "lib:logo".into(),
        reference: "LOGO1".into(),
        position: Point::new(50.8, 50.8),
        mirror_y,
        unit: 1,
        ..Default::default()
    });
    sheet
}

pub(crate) fn given(
    image: &SchImage,
    read: Result<Arc<[u8]>, ImageReadError>,
) -> Vec<LibraryPicture> {
    vec![LibraryPicture {
        file: image.file.clone(),
        hash: image.hash.clone(),
        read,
    }]
}

#[test]
fn a_placed_library_picture_is_copied_into_the_project_on_save() {
    let project = tempfile::tempdir().unwrap();
    let bytes = png_bytes();
    let image = picture_of(&bytes);
    let (mut app, sheet) = app_in(project.path(), sheet_with_part(&image, false));

    let pictures = given(&image, Ok(bytes.clone().into()));
    app.note_library_pictures(&sheet, "LOGO-4367", &pictures);
    // Placing a second copy of the part notes nothing more.
    app.note_library_pictures(&sheet, "LOGO-4367", &pictures);

    let [copy] = app.document_state.image_copies.as_slice() else {
        panic!("one copy: {:?}", app.document_state.image_copies);
    };
    assert_eq!(copy.root, project.path());
    assert_eq!(
        (copy.file.as_str(), copy.hash.as_str()),
        (image.file.as_str(), image.hash.as_str())
    );
    let target = project.path().join(&image.file);
    assert!(!target.exists(), "nothing is written before the save");

    // The save writes it: the part's body names the picture.
    let copies = app.image_copies_for_save(&sheet, &sheet);
    assert_eq!(copies.len(), 1);
    let results = super::copy::write_image_copies(copies);
    assert!(
        results.iter().all(|(_, result)| result.is_ok()),
        "{results:?}"
    );
    assert_eq!(std::fs::read(&target).unwrap(), bytes);
}

/// A copy waits only for a sheet whose parts name the picture.
#[test]
fn a_sheet_without_the_part_writes_no_copy() {
    let project = tempfile::tempdir().unwrap();
    let bytes = png_bytes();
    let image = picture_of(&bytes);
    let (mut app, sheet) = app_in(project.path(), empty_sheet());

    app.note_library_pictures(&sheet, "LOGO-4367", &given(&image, Ok(bytes.into())));

    assert_eq!(app.document_state.image_copies.len(), 1);
    assert!(app.image_copies_for_save(&sheet, &sheet).is_empty());
}

#[test]
fn a_picture_the_library_cannot_give_is_said_and_drawn_as_missing() {
    let project = tempfile::tempdir().unwrap();
    let image = picture_of(b"gone-4367");
    let (mut app, sheet) = app_in(project.path(), sheet_with_part(&image, false));
    // The catalog isolates the part name in the logged line.
    let needle = "of \u{2068}LOGO-MISSING-4367\u{2069} could not be read from its library";
    let before = crate::diagnostics::logged_count(needle);

    let read = Err(ImageReadError::Unreadable("no such file".into()));
    app.note_library_pictures(&sheet, "LOGO-MISSING-4367", &given(&image, read));

    assert_eq!(crate::diagnostics::logged_count(needle), before + 1, "said");
    assert!(app.document_state.image_copies.is_empty());
    // The part stays, and the canvas draws the placeholder for its picture.
    let task = app.request_image_loads();
    land_image_messages(&mut app, task);
    assert!(matches!(
        app.ui_state.image_cache.entry(&ImageKey::of(&image)),
        Some(ImageEntry::Missing)
    ));
    let sheet = app.document_state.active_engine().unwrap().document();
    assert_eq!(sheet.symbols.len(), 1);
}

/// A part placed mirrored reads its picture flipped; the unflipped picture
/// is not read for it.
#[test]
fn a_mirrored_part_reads_the_flipped_picture() {
    let project = tempfile::tempdir().unwrap();
    let bytes = png_bytes();
    let image = picture_of(&bytes);
    write(&project.path().join(&image.file), &bytes);
    let (mut app, _sheet) = app_in(project.path(), sheet_with_part(&image, true));

    let task = app.request_image_loads();
    let flipped = ImageKey::shown(&image, true);
    assert!(matches!(
        app.ui_state.image_cache.entry(&flipped),
        Some(ImageEntry::Loading)
    ));
    land_image_messages(&mut app, task);

    assert!(matches!(
        app.ui_state.image_cache.entry(&flipped),
        Some(ImageEntry::Raster(_))
    ));
    let cache = &app.ui_state.image_cache;
    assert!(cache.entry(&ImageKey::of(&image)).is_none());
}

/// The waiting copy stands in for the file until the save: a mirrored part
/// flips it with no read.
#[test]
fn a_mirrored_part_flips_the_waiting_copy() {
    let project = tempfile::tempdir().unwrap();
    let bytes = png_bytes();
    let image = picture_of(&bytes);
    let (mut app, sheet) = app_in(project.path(), sheet_with_part(&image, true));
    app.note_library_pictures(&sheet, "LOGO-4367", &given(&image, Ok(bytes.into())));
    assert!(!project.path().join(&image.file).exists());

    let task = app.request_image_loads();
    land_image_messages(&mut app, task);

    let flipped = ImageKey::shown(&image, true);
    assert!(matches!(
        app.ui_state.image_cache.entry(&flipped),
        Some(ImageEntry::Raster(_))
    ));
}

/// #4367 review: flipping the picture for a mirrored part never touches the
/// waiting copy: the save writes the library's bytes, unflipped.
#[test]
fn a_mirrored_part_leaves_the_waiting_copy_bytes_unchanged() {
    let project = tempfile::tempdir().unwrap();
    let bytes = png_bytes();
    let image = picture_of(&bytes);
    let (mut app, sheet) = app_in(project.path(), sheet_with_part(&image, true));
    let pictures = given(&image, Ok(bytes.clone().into()));
    app.note_library_pictures(&sheet, "LOGO-4367", &pictures);

    let task = app.request_image_loads();
    land_image_messages(&mut app, task);
    let flipped = ImageKey::shown(&image, true);
    assert!(matches!(
        app.ui_state.image_cache.entry(&flipped),
        Some(ImageEntry::Raster(_))
    ));

    let [copy] = app.document_state.image_copies.as_slice() else {
        panic!("one copy: {:?}", app.document_state.image_copies);
    };
    assert_eq!(&*copy.bytes, bytes.as_slice(), "the bytes are as given");
    let copies = app.image_copies_for_save(&sheet, &sheet);
    let results = super::copy::write_image_copies_keeping(copies, &app.body_pictures());
    assert!(results.iter().all(|(_, r)| r.is_ok()), "{results:?}");
    let written = std::fs::read(project.path().join(&image.file)).unwrap();
    assert_eq!(written, bytes, "the project holds the unflipped picture");
}
