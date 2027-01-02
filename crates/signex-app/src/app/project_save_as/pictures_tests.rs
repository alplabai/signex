//! #3660: a copy takes the picture files its sheets place, each at the path
//! the sheet names, read only from inside the project; a picture that cannot
//! be written takes back the whole copy. #4367: the pictures of library
//! bodies, on a sheet or in the project's table, too.

use std::fs;
use std::path::{Path, PathBuf};

use signex_types::image_asset::content_hash;
use signex_types::project::ProjectData;
use signex_types::schematic::{Point, SchDrawing, SchImage, SchematicSheet};

use super::SaveProjectAsMsg;
use super::plan::plan_copy;
use super::tests::put;
use super::unsaved::UnsavedCopy;
use super::write::{CopyOutcome, write_copy};
use super::write_tests::current_project;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::images::tests_symbol::{given, picture_of, png_bytes, sheet_with_part};
use crate::app::new_project::TargetStatus;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};
use crate::persist::run_task::outputs;

/// A PNG header of `w` × `h` pixels: enough for the image checks.
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
    bytes.extend_from_slice(&w.to_be_bytes());
    bytes.extend_from_slice(&h.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0]);
    bytes
}

/// A sheet placing each `(file, hash)`.
fn sheet_with(pictures: &[(&str, String)]) -> SchematicSheet {
    let mut sheet = SchematicSheet::default();
    for (n, (file, hash)) in pictures.iter().enumerate() {
        sheet.drawings.push(SchDrawing::Image(SchImage::new(
            uuid::Uuid::from_u128(n as u128 + 1),
            Point::new(10.16, 10.16),
            (25.4, 12.7),
            (*file).to_string(),
            hash.clone(),
        )));
    }
    sheet
}

/// The `.snxsch` bytes of a sheet placing each `(file, hash)`.
fn sheet_placing(pictures: &[(&str, String)]) -> Vec<u8> {
    let engine = signex_engine::Engine::new(sheet_with(pictures)).expect("engine");
    engine
        .serialize_with_extents(|_| None)
        .expect("encode")
        .into_bytes()
}

/// List `rel` as a sheet of `data`.
fn list_sheet(data: &mut ProjectData, rel: &str) {
    let mut entry = data.sheets[0].clone();
    entry.filename = rel.to_string();
    data.sheets.push(entry);
}

/// The project's images folder under `dir`.
fn images(dir: &Path) -> PathBuf {
    dir.join("assets").join("images")
}

/// Plan the copy of `dir` as `Copy` in `out` and write it.
fn write_the_copy(
    dir: &Path,
    data: &ProjectData,
    out: &Path,
    unsaved: Vec<UnsavedCopy>,
) -> PathBuf {
    let plan = plan_copy(data, &dir.join("P.snxprj"), "Copy", out, unsaved).expect("plan");
    let CopyOutcome::Written(_) = write_copy(&plan).expect("the copy") else {
        panic!("a current project is not checked");
    };
    out.join("Copy")
}

#[test]
fn the_copy_carries_each_picture_its_sheets_place_at_the_same_path() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (dir, mut data) = current_project(tmp.path());
    let picture = png(30, 20);
    put(&images(&dir).join("logo.png"), &picture);
    put(&images(&dir).join("unused.png"), &png(2, 2));
    let placed = [
        ("assets/images/logo.png", content_hash(&picture)),
        // Missing in the original too: the copy goes on without it.
        ("assets/images/gone.png", content_hash(&png(4, 4))),
    ];
    put(&dir.join("pics.snxsch"), &sheet_placing(&placed));
    list_sheet(&mut data, "pics.snxsch");
    let out = tmp.path().join("out");
    fs::create_dir(&out).expect("out");

    let copy = write_the_copy(&dir, &data, &out, Vec::new());

    assert_eq!(
        fs::read(images(&copy).join("logo.png")).ok(),
        Some(picture),
        "the placed picture is in the copy, byte for byte"
    );
    assert!(
        !images(&copy).join("unused.png").exists(),
        "a picture no copied sheet places stays behind"
    );
    assert!(!images(&copy).join("gone.png").exists());
}

/// A placed path that is a link out of the project is never read into the
/// copy; the picture inside the project still is.
#[cfg(unix)]
#[test]
fn a_picture_reached_through_a_link_out_of_the_project_is_not_copied() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let outside = tempfile::tempdir().expect("outside");
    let (dir, mut data) = current_project(tmp.path());
    let (picture, secret) = (png(30, 20), png(3, 3));
    put(&images(&dir).join("logo.png"), &picture);
    let target = outside.path().join("secret.png");
    put(&target, &secret);
    std::os::unix::fs::symlink(&target, images(&dir).join("out.png")).expect("link");
    let placed = [
        ("assets/images/logo.png", content_hash(&picture)),
        ("assets/images/out.png", content_hash(&secret)),
    ];
    put(&dir.join("pics.snxsch"), &sheet_placing(&placed));
    list_sheet(&mut data, "pics.snxsch");
    let out = tmp.path().join("out");
    fs::create_dir(&out).expect("out");

    let copy = write_the_copy(&dir, &data, &out, Vec::new());

    assert_eq!(
        fs::read(images(&copy).join("logo.png")).ok(),
        Some(picture),
        "the picture inside the project is copied"
    );
    assert!(
        !images(&copy).join("out.png").exists(),
        "the file the link leads to is not"
    );
}

/// The picture's path in the copy is already a folder (an edited sheet below
/// it made it), so its write fails: everything the copy wrote is taken back.
#[test]
fn a_picture_that_cannot_be_written_takes_back_the_copy() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (dir, mut data) = current_project(tmp.path());
    let picture = png(30, 20);
    put(&images(&dir).join("logo.png"), &picture);
    let sheet = images(&dir).join("logo.png").join("x.snxsch");
    let rel = sheet.strip_prefix(&dir).expect("below").to_path_buf();
    // Stored with `/`, as the project file stores it.
    list_sheet(&mut data, "assets/images/logo.png/x.snxsch");
    let placed = [("assets/images/logo.png", content_hash(&picture))];
    let unsaved = vec![(rel, sheet_placing(&placed))];
    let out = tmp.path().join("out");
    fs::create_dir(&out).expect("out");

    let plan = plan_copy(&data, &dir.join("P.snxprj"), "Copy", &out, unsaved).expect("plan");
    let result = write_copy(&plan);

    assert!(result.is_err(), "the picture cannot be written: {result:?}");
    assert_eq!(
        fs::read_dir(&out).expect("out").count(),
        0,
        "the copy's folder and everything in it are gone"
    );
}

/// A listed sheet whose bytes do not read as a sheet (a newer minor, a bad
/// escape) places pictures the copy cannot see: Messages names it.
#[test]
fn a_listed_sheet_that_does_not_read_is_named_in_messages() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (dir, mut data) = current_project(tmp.path());
    put(&dir.join("broken-3660.snxsch"), b"not a sheet");
    list_sheet(&mut data, "broken-3660.snxsch");
    let out = tmp.path().join("out");
    fs::create_dir(&out).expect("out");
    let before = crate::diagnostics::logged_count("broken-3660.snxsch");

    write_the_copy(&dir, &data, &out, Vec::new());

    assert!(
        crate::diagnostics::logged_count("broken-3660.snxsch") > before,
        "Messages names the sheet whose pictures could not be found"
    );
}

/// A listed sheet without a sheet's name is copied as it is and not read, so
/// Messages names it; the board is no sheet and is not named.
#[test]
fn a_listed_sheet_without_a_sheets_name_is_copied_and_named_in_messages() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (dir, mut data) = current_project(tmp.path());
    let picture = png(30, 20);
    put(&images(&dir).join("misnamed.png"), &picture);
    let placed = [("assets/images/misnamed.png", content_hash(&picture))];
    let sheet = sheet_placing(&placed);
    put(&dir.join("misnamed-sheet.txt"), &sheet);
    list_sheet(&mut data, "misnamed-sheet.txt");
    put(&dir.join("misnamed-board.dat"), b"a board");
    data.pcb_file = Some("misnamed-board.dat".into());
    let out = tmp.path().join("out");
    fs::create_dir(&out).expect("out");
    let said = crate::diagnostics::logged_count;
    let before = (said("misnamed-sheet.txt"), said("misnamed-board.dat"));

    let copy = write_the_copy(&dir, &data, &out, Vec::new());

    assert_eq!(fs::read(copy.join("misnamed-sheet.txt")).ok(), Some(sheet));
    assert!(!images(&copy).join("misnamed.png").exists());
    assert!(said("misnamed-sheet.txt") > before.0);
    assert_eq!(said("misnamed-board.dat"), before.1);
}

/// An open sheet gives its pictures from its engine, so a file on disk that
/// does not read (opened read-only from a newer minor) still takes them.
#[test]
fn an_open_sheet_gives_its_pictures_even_when_its_file_does_not_read() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (dir, mut data) = current_project(tmp.path());
    let picture = png(30, 20);
    put(&images(&dir).join("logo.png"), &picture);
    put(&dir.join("open-3660.snxsch"), b"written by a newer build");
    list_sheet(&mut data, "open-3660.snxsch");
    let out = tmp.path().join("out");
    fs::create_dir(&out).expect("out");
    let mut plan = plan_copy(&data, &dir.join("P.snxprj"), "Copy", &out, Vec::new()).expect("plan");
    let placed = vec![("assets/images/logo.png".to_string(), content_hash(&picture))];
    plan.open_sheet_pictures = vec![(PathBuf::from("open-3660.snxsch"), placed)];

    let CopyOutcome::Written(_) = write_copy(&plan).expect("the copy") else {
        panic!("a current project is not checked");
    };

    assert_eq!(
        fs::read(images(&out.join("Copy")).join("logo.png")).ok(),
        Some(picture),
        "the open sheet's picture is in the copy"
    );
}

/// Save a copy of `project` into `out` through the dialog, landing every
/// message the save yields.
fn save_copy_through_the_dialog(app: &mut Signex, project: ProjectId, out: &Path) {
    let _ = app.update(Message::from(SaveProjectAsMsg::Requested {
        project: Some(project),
    }));
    let _ = app.update(Message::from(SaveProjectAsMsg::LocationEdited(
        out.display().to_string(),
    )));
    let generation = app
        .ui_state
        .save_project_as
        .as_deref()
        .expect("dialog")
        .generation;
    let _ = app.update(Message::from(SaveProjectAsMsg::TargetChecked {
        generation,
        status: TargetStatus::Clear,
    }));
    let task = app.update(Message::from(SaveProjectAsMsg::SubmitRequested));
    for message in outputs(task) {
        let _ = app.update(message);
    }
}

/// #3660 review: a clean open sheet is copied as its file is on disk, so its
/// pictures are those its file places, not its engine's: the file may have
/// changed since it was loaded.
#[test]
fn a_clean_open_sheet_gives_the_pictures_its_file_places() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("ProjectA");
    let (on_disk, in_engine) = (png(30, 20), png(40, 20));
    put(&images(&dir).join("disk.png"), &on_disk);
    put(&images(&dir).join("engine.png"), &in_engine);
    let sheet = dir.join("a.snxsch");
    let disk_placed = [("assets/images/disk.png", content_hash(&on_disk))];
    put(&sheet, &sheet_placing(&disk_placed));
    let out = tmp.path().join("out");
    fs::create_dir(&out).expect("out");
    let mut app = app_workspace(&dir.to_string_lossy(), &["a.snxsch"]);
    let engine_placed = [("assets/images/engine.png", content_hash(&in_engine))];
    let engine = signex_engine::Engine::new(sheet_with(&engine_placed)).expect("engine");
    // Open and clean: the copy writes the file's bytes.
    app.document_state.engines.insert(sheet, engine);
    let project = app.document_state.projects[0].id;

    save_copy_through_the_dialog(&mut app, project, &out);

    let copy = out.join("ProjectA copy");
    assert_eq!(
        fs::read(images(&copy).join("disk.png")).ok(),
        Some(on_disk),
        "the picture the written sheet places is in the copy"
    );
    assert!(
        !images(&copy).join("engine.png").exists(),
        "the engine's picture is not: the written sheet does not place it"
    );
}

/// #4367 review (data loss): a part placed from a library whose picture
/// already landed in the project takes that picture into the copy.
#[test]
fn a_placed_part_whose_picture_landed_takes_it_into_the_copy() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("ProjectA");
    fs::create_dir_all(&dir).expect("project folder");
    let bytes = png_bytes();
    let image = picture_of(&bytes);
    let sheet = dir.join("a.snxsch");
    let mut app = app_workspace(&dir.to_string_lossy(), &["a.snxsch"]);
    let engine = signex_engine::Engine::new(sheet_with_part(&image, false)).expect("engine");
    app.document_state.engines.insert(sheet.clone(), engine);
    // Placed: the sheet is edited and its picture waits as a copy.
    app.document_state.mark_document_dirty(&sheet);
    let pictures = given(&image, Ok(bytes.clone().into()));
    app.note_library_pictures(&sheet, "LOGO-4367", &pictures);
    // The copy lands in the project; nothing waits in memory any more.
    app.write_image_copies_blocking(&sheet);
    assert!(app.document_state.image_copies.is_empty(), "landed");
    assert_eq!(fs::read(dir.join(&image.file)).ok(), Some(bytes.clone()));
    let out = tmp.path().join("out");
    fs::create_dir(&out).expect("out");
    let project = app.document_state.projects[0].id;

    save_copy_through_the_dialog(&mut app, project, &out);

    let copy = out.join("ProjectA copy");
    assert_eq!(
        fs::read(copy.join(&image.file)).ok(),
        Some(bytes),
        "the part's picture is in the copy, byte for byte"
    );
}

/// A closed sheet that embeds a body with a picture gives that picture to
/// the copy as its bytes are written.
#[test]
fn a_closed_sheet_s_body_picture_is_in_the_copy() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (dir, mut data) = current_project(tmp.path());
    let bytes = png_bytes();
    let image = picture_of(&bytes);
    put(&dir.join(&image.file), &bytes);
    let engine = signex_engine::Engine::new(sheet_with_part(&image, false)).expect("engine");
    let encoded = engine.serialize_with_extents(|_| None).expect("encode");
    put(&dir.join("part.snxsch"), encoded.as_bytes());
    list_sheet(&mut data, "part.snxsch");
    let out = tmp.path().join("out");
    fs::create_dir(&out).expect("out");

    let copy = write_the_copy(&dir, &data, &out, Vec::new());

    assert_eq!(fs::read(copy.join(&image.file)).ok(), Some(bytes));
}

/// A picture of a body the project's table holds is in the copy, whose
/// `.snxprj` keeps that body.
#[test]
fn a_table_body_picture_is_in_the_copy() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let (dir, mut data) = current_project(tmp.path());
    let bytes = png_bytes();
    let image = picture_of(&bytes);
    put(&dir.join(&image.file), &bytes);
    let body = sheet_with_part(&image, false).lib_symbols["lib:logo"].clone();
    data.lib_symbols.adopt(body).expect("held");
    let out = tmp.path().join("out");
    fs::create_dir(&out).expect("out");

    let copy = write_the_copy(&dir, &data, &out, Vec::new());

    assert_eq!(fs::read(copy.join(&image.file)).ok(), Some(bytes));
}
