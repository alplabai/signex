//! #4367 review: a symbol picture's copy never lands under another name; a
//! mirrored picture that does not decode is said as such; the Symbol Editor
//! reads a picture under its own cache key; and an export reads a symbol
//! picture and names one whose file is missing (#4373).

use std::path::Path;

use signex_library::{Symbol, SymbolFile, SymbolGraphic, SymbolGraphicKind};
use signex_output::PdfOptions;
use signex_types::project::StoredNotFittedStyle;
use signex_types::schematic::{NotFittedStyle, SchImage};

use super::copy::write_image_copies_keeping;
use super::tests::{app_in, land_image_messages, png, write};
use super::tests_symbol::{given, picture_of, png_bytes, sheet_with_part};
use super::{CopiesFor, CopyFailure, CopyLanded, ImageEntry, ImageKey};
use crate::app::{Signex, SymbolDocument, TabInfo, TabKind};

/// The file names in the project's `assets/images/`, sorted.
fn assets(project: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(project.join("assets/images"))
        .map(|dir| {
            dir.filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

/// The picture the body on `sheet` holds.
fn body_picture(app: &Signex, sheet: &Path) -> SchImage {
    let doc = app.document_state.engines[sheet].document();
    doc.body_images()
        .next()
        .expect("the body holds its picture")
        .clone()
}

fn save_of(sheet: &Path) -> CopiesFor {
    CopiesFor {
        source: sheet.to_path_buf(),
        target: sheet.to_path_buf(),
    }
}

#[test]
fn the_same_picture_already_in_the_project_counts_as_written_with_no_rename() {
    let project = tempfile::tempdir().unwrap();
    let bytes = png_bytes();
    let image = picture_of(&bytes);
    write(&project.path().join(&image.file), &bytes);
    let (mut app, sheet) = app_in(project.path(), sheet_with_part(&image, false));
    app.note_library_pictures(&sheet, "LOGO-4367", &given(&image, Ok(bytes.into())));

    let copies = app.image_copies_for_save(&sheet, &sheet);
    let results = write_image_copies_keeping(copies, &app.body_pictures());
    assert!(
        matches!(results.as_slice(), [(_, Ok(CopyLanded::Written))]),
        "{results:?}"
    );
    app.image_copies_written(&save_of(&sheet), results);

    assert!(
        app.document_state.image_copies.is_empty(),
        "the copy landed"
    );
    assert_eq!(assets(project.path()).len(), 1, "no second file is written");
    assert_eq!(body_picture(&app, &sheet), image, "the body is unchanged");
}

#[test]
fn a_symbol_picture_whose_name_is_taken_is_refused_and_stays_owed() {
    let project = tempfile::tempdir().unwrap();
    let bytes = png_bytes();
    let image = picture_of(&bytes);
    let other = png(9, 9);
    let taken = write(&project.path().join(&image.file), &other);
    let (mut app, sheet) = app_in(project.path(), sheet_with_part(&image, false));
    app.note_library_pictures(&sheet, "LOGO-4367", &given(&image, Ok(bytes.into())));
    let needle = "could not be copied into the project: the name is taken";
    // The copy results are landed by direct calls, on this thread.
    let caught = crate::test_scope::OwnLines::begin();

    let copies = app.image_copies_for_save(&sheet, &sheet);
    let results = write_image_copies_keeping(copies, &app.body_pictures());
    assert!(
        matches!(results.as_slice(), [(_, Err(CopyFailure::Exists(_)))]),
        "no free name is taken: {results:?}"
    );
    app.image_copies_written(&save_of(&sheet), results);

    assert_eq!(caught.count(needle), 1, "said");
    assert_eq!(app.document_state.image_copies.len(), 1, "still owed");
    assert!(app.sheet_owes_image_copy(&sheet));
    assert!(app.document_state.is_document_dirty(&sheet), "kept unsaved");
    assert_eq!(assets(project.path()).len(), 1, "nothing else is written");
    assert_eq!(
        std::fs::read(&taken).unwrap(),
        other,
        "the other file stays"
    );
    assert_eq!(body_picture(&app, &sheet), image, "the body is unchanged");

    // A rename that lands anyway (the body came in while the copy ran) is
    // refused the same way: the body keeps its library's path.
    let copy = app.document_state.image_copies[0].clone();
    let renamed = "assets/images/renamed-4367.png".to_string();
    let results = vec![(copy, Ok(CopyLanded::Renamed(renamed)))];
    app.image_copies_written(&save_of(&sheet), results);

    assert_eq!(caught.count(needle), 2);
    assert_eq!(app.document_state.image_copies.len(), 1, "still owed");
    assert_eq!(body_picture(&app, &sheet), image, "the body is unchanged");
}

#[test]
fn a_mirrored_picture_that_does_not_decode_is_said_as_such_not_missing() {
    let project = tempfile::tempdir().unwrap();
    // A PNG header only: it reads as a PNG but holds no pixels to flip.
    let bytes = png(4, 2);
    let image = picture_of(&bytes);
    let (mut app, sheet) = app_in(project.path(), sheet_with_part(&image, true));
    app.note_library_pictures(&sheet, "LOGO-4367", &given(&image, Ok(bytes.into())));
    let needle = "could not be decoded";
    // The load's result is landed in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();

    let task = app.request_image_loads();
    land_image_messages(&mut app, task);

    let cache = &app.ui_state.image_cache;
    assert!(matches!(
        cache.entry(&ImageKey::shown(&image, true)),
        Some(ImageEntry::Missing)
    ));
    assert_eq!(caught.count(needle), 1, "said");
    assert!(!cache.has_warned(&sheet), "never said as a missing file");
}

#[test]
fn the_symbol_editor_reads_its_picture_under_its_own_key() {
    let project = tempfile::tempdir().unwrap();
    let library = tempfile::tempdir().unwrap();
    let bytes = png_bytes();
    let image = picture_of(&bytes);
    write(&library.path().join(&image.file), &bytes);
    // The project lacks the file: its sheet draws the placeholder.
    let (mut app, _sheet) = app_in(project.path(), sheet_with_part(&image, false));
    let task = app.request_image_loads();
    land_image_messages(&mut app, task);
    let sheet_key = ImageKey::of(&image);
    assert!(matches!(
        app.ui_state.image_cache.entry(&sheet_key),
        Some(ImageEntry::Missing)
    ));

    // A Symbol Editor tab on a symbol of the library, which holds the file.
    let path = library.path().join("symbols").join("logo.snxsym");
    let mut symbol = Symbol::empty("LOGO");
    symbol.graphics.push(SymbolGraphic {
        body_style: 1,
        kind: SymbolGraphicKind::Image(image.clone()),
        stroke_width: 0.15,
        part_number: 0,
        fill: None,
        unfilled: true,
    });
    let document = SymbolDocument::new(path.clone(), SymbolFile::from_symbol(symbol));
    let docs = &mut app.document_state;
    docs.symbol_editors.insert(path.clone(), document);
    docs.tabs.push(TabInfo {
        title: "logo".into(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::SymbolEditor(path.clone()),
    });
    docs.active_tab = docs.tabs.len() - 1;
    let task = app.request_image_loads();
    land_image_messages(&mut app, task);

    let cache = &app.ui_state.image_cache;
    let library_key = ImageKey::in_library(&image, library.path());
    assert!(
        matches!(cache.entry(&library_key), Some(ImageEntry::Raster(_))),
        "the library's file is drawn in the editor"
    );
    assert!(
        matches!(cache.entry(&sheet_key), Some(ImageEntry::Missing)),
        "the project's sheet still draws the placeholder"
    );
}

/// The export context of the one sheet `path` of `app`.
fn export_of(app: &Signex, path: std::path::PathBuf) -> signex_output::ExportContext {
    let schematic = (app.document_state.active_engine().unwrap())
        .document()
        .clone();
    signex_output::ExportContext {
        sheets: vec![signex_output::SheetSnapshot {
            path,
            schematic,
            sheet_name: "main".into(),
            sheet_number: 1,
            sheet_count: 1,
            placement: Default::default(),
        }],
        metadata: Default::default(),
        netlist: None,
        netlist_sheets: Vec::new(),
        current_sheet: None,
        netlist_placements: Vec::new(),
    }
}

/// #4373: a symbol picture is read from the project's `assets/images` for
/// an export, as a sheet image is.
#[test]
fn an_export_reads_the_symbol_picture_from_the_project() {
    let project = tempfile::tempdir().unwrap();
    let bytes = png_bytes();
    let image = picture_of(&bytes);
    write(&project.path().join(&image.file), &bytes);
    let (app, path) = app_in(project.path(), sheet_with_part(&image, false));

    let read = app
        .export_image_reads(&export_of(&app, path), &PdfOptions::default())
        .read();

    assert_eq!(read.images.len(), 1, "the picture's bytes");
    assert!(read.images.get(&image).is_some());
    assert!(read.warnings.is_empty(), "{:?}", read.warnings);
}

/// #4373: a symbol picture whose file is not there is named in the line a
/// sheet image gets, never left out silently.
#[test]
fn an_export_names_a_symbol_picture_whose_file_is_missing() {
    let project = tempfile::tempdir().unwrap();
    let image = picture_of(&png_bytes());
    let (app, path) = app_in(project.path(), sheet_with_part(&image, false));

    let read = app
        .export_image_reads(&export_of(&app, path), &PdfOptions::default())
        .read();

    assert!(read.images.is_empty());
    assert_eq!(read.warnings.len(), 1, "{:?}", read.warnings);
    let line = &read.warnings[0];
    assert!(line.contains(&image.file), "{line}");
    assert!(line.contains("(the file is not there)"), "{line}");
    assert!(line.contains("was not embedded"), "{line}");
}

/// One file shared by several parts is read, and named, once.
#[test]
fn a_symbol_picture_used_by_two_parts_is_named_once() {
    let project = tempfile::tempdir().unwrap();
    let image = picture_of(&png_bytes());
    let mut sheet = sheet_with_part(&image, false);
    let mut second = sheet.symbols[0].clone();
    second.uuid = uuid::Uuid::from_u128(0x4373);
    second.reference = "LOGO2".into();
    sheet.symbols.push(second);
    let (app, path) = app_in(project.path(), sheet);

    let read = app
        .export_image_reads(&export_of(&app, path), &PdfOptions::default())
        .read();

    assert_eq!(read.warnings.len(), 1, "{:?}", read.warnings);
}

/// The Messages lines of an export whose one part is not fitted (DNP),
/// drawn in the project's not-fitted `style`, and whose picture file is
/// not there.
fn not_fitted_warnings(style: NotFittedStyle) -> Vec<String> {
    let project = tempfile::tempdir().unwrap();
    let image = picture_of(&png_bytes());
    let mut sheet = sheet_with_part(&image, false);
    sheet.symbols[0].dnp = true;
    let (app, path) = app_in(project.path(), sheet);
    let mut ctx = export_of(&app, path);
    ctx.metadata.variant_settings.not_fitted_style = Some(StoredNotFittedStyle::Known(style));
    let opts = PdfOptions {
        draw_not_fitted: true,
        ..PdfOptions::default()
    };
    app.export_image_reads(&ctx, &opts).read().warnings
}

/// #4373: a part whose not-fitted look leaves its body out draws no
/// picture, so its missing file is neither read nor named.
#[test]
fn a_part_its_variant_style_leaves_out_names_no_missing_picture() {
    for style in [NotFittedStyle::Hidden, NotFittedStyle::Outline] {
        let warnings = not_fitted_warnings(style);
        assert!(warnings.is_empty(), "{style:?}: {warnings:?}");
    }
}

/// #4373: a greyed not-fitted part still draws its picture, so a missing
/// file is still named.
#[test]
fn a_greyed_not_fitted_part_still_names_its_missing_picture() {
    let warnings = not_fitted_warnings(NotFittedStyle::Greyed);
    assert_eq!(warnings.len(), 1, "{warnings:?}");
}
