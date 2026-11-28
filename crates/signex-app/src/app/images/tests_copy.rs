//! #3249: the copy into the project follows the picture, not the sheet it
//! was picked on. A cut and paste to another sheet, a rename and a Save As
//! into another folder still write it; a file of other content at its path
//! sends it to a free name the images then show; a failed copy keeps its
//! bytes and the sheet dirty. Also the bounded reads and the print preview's
//! pictures.

use std::path::{Path, PathBuf};

use signex_types::image_asset::content_hash;
use signex_types::schematic::{Point, SchDrawing, SchImage, SchematicSheet};
use uuid::Uuid;

use super::tests::{answered, app_in, empty_sheet, images, place, png, undo, write};
use crate::app::Signex;
use crate::app::handlers::editing_commands::net_color_driver::{add_sheet_with, is_dirty};

/// Save the sheet at `target` (from `save_as_from` for a Save As) and land
/// every message the save yields, the copies included.
fn save(app: &mut Signex, target: &Path, save_as_from: Option<PathBuf>) {
    let task = app
        .begin_schematic_save(target.to_path_buf(), save_as_from)
        .expect("the save starts");
    crate::task_driver::TaskDriver::new()
        .settle(app, task)
        .expect("the save settles");
}

fn sheet_naming(file: &str, hash: &str) -> SchematicSheet {
    let mut sheet = empty_sheet();
    sheet.drawings.push(SchDrawing::Image(SchImage::new(
        Uuid::now_v7(),
        Point::new(10.16, 10.16),
        (25.4, 12.7),
        file.into(),
        hash.into(),
    )));
    sheet
}

/// A project with one loose sheet whose image was picked from outside:
/// the app, the sheet, the picture's bytes and the path it is copied to.
struct Picked {
    app: Signex,
    sheet: PathBuf,
    bytes: Vec<u8>,
    file: String,
    _outside: tempfile::TempDir,
}

fn picked_into(project: &Path) -> Picked {
    let outside = tempfile::tempdir().unwrap();
    let bytes = png(30, 20);
    let path = write(&outside.path().join("logo.png"), &bytes);
    let (mut app, sheet) = app_in(project, empty_sheet());
    let answer = answered(place(&mut app, &path, &[]));
    let file = answer["file"].as_str().expect("a file").to_string();
    assert_eq!(app.document_state.image_copies.len(), 1);
    Picked {
        app,
        sheet,
        bytes,
        file,
        _outside: outside,
    }
}

#[test]
fn a_picture_cut_to_another_sheet_is_copied_when_that_sheet_is_saved() {
    let project = tempfile::tempdir().unwrap();
    let Picked {
        mut app,
        bytes,
        file,
        ..
    } = picked_into(project.path());
    // The cut: the sheet it was picked on no longer shows it.
    undo(&mut app);
    assert!(images(&app).is_empty());
    let other = project.path().join("other.snxsch");
    add_sheet_with(&mut app, &other, sheet_naming(&file, &content_hash(&bytes)));

    save(&mut app, &other, None);

    assert_eq!(std::fs::read(project.path().join(&file)).unwrap(), bytes);
    assert!(app.document_state.image_copies.is_empty());
}

#[test]
fn a_renamed_sheet_still_writes_the_waiting_copy() {
    let project = tempfile::tempdir().unwrap();
    let Picked {
        mut app,
        sheet,
        bytes,
        file,
        ..
    } = picked_into(project.path());
    // What a rename leaves: the same document under another path.
    let renamed = project.path().join("renamed.snxsch");
    let engine = app.document_state.engines.remove(&sheet).expect("engine");
    app.document_state.engines.insert(renamed.clone(), engine);

    save(&mut app, &renamed, None);

    assert_eq!(std::fs::read(project.path().join(&file)).unwrap(), bytes);
    assert!(app.document_state.image_copies.is_empty());
}

#[test]
fn save_as_into_another_folder_writes_the_copy_beside_the_new_sheet() {
    let project = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let Picked {
        mut app,
        sheet,
        bytes,
        file,
        ..
    } = picked_into(project.path());
    let target = elsewhere.path().join("main.snxsch");

    save(&mut app, &target, Some(sheet));

    assert_eq!(std::fs::read(elsewhere.path().join(&file)).unwrap(), bytes);
    assert!(
        !project.path().join(&file).exists(),
        "nothing under the old folder"
    );
}

#[test]
fn a_file_that_appeared_at_the_copy_path_sends_the_copy_to_a_new_name_the_images_follow() {
    let project = tempfile::tempdir().unwrap();
    let Picked {
        mut app,
        sheet,
        bytes,
        file,
        ..
    } = picked_into(project.path());
    // A pull brought another file to the same path before the save.
    let pulled = write(&project.path().join(&file), &png(1, 1));

    save(&mut app, &sheet, None);

    let [image]: [SchImage; 1] = images(&app).try_into().expect("one image");
    assert_ne!(image.file, file);
    assert!(
        image.file.starts_with("assets/images/logo-"),
        "{}",
        image.file
    );
    assert_eq!(
        std::fs::read(project.path().join(&image.file)).unwrap(),
        bytes
    );
    assert_eq!(std::fs::read(&pulled).unwrap(), png(1, 1), "not replaced");
    assert!(
        is_dirty(&app, &sheet),
        "the sheet names the new path once it is saved again"
    );
    assert!(app.document_state.image_copies.is_empty());
}

#[test]
fn a_failed_copy_keeps_its_bytes_and_the_sheet_dirty_until_a_save_writes_it() {
    let project = tempfile::tempdir().unwrap();
    let Picked {
        mut app,
        sheet,
        bytes,
        file,
        ..
    } = picked_into(project.path());
    // A file where the images folder belongs: the copy cannot be written.
    let blocker = write(&project.path().join("assets/images"), b"not a folder");

    save(&mut app, &sheet, None);

    assert!(is_dirty(&app, &sheet), "the quit prompt still asks");
    assert_eq!(
        app.document_state.image_copies.len(),
        1,
        "the bytes are kept"
    );

    std::fs::remove_file(&blocker).unwrap();
    save(&mut app, &sheet, None);

    assert_eq!(std::fs::read(project.path().join(&file)).unwrap(), bytes);
    assert!(!is_dirty(&app, &sheet));
    assert!(app.document_state.image_copies.is_empty());
}

/// A FIFO under `assets/images` (an archive can carry one) must not hang
/// the reader: a plain read waits for a writer that never comes.
#[allow(
    clippy::disallowed_methods,
    reason = "the test makes a FIFO with mkfifo"
)]
#[cfg(unix)]
#[test]
fn a_fifo_in_the_images_folder_is_refused_without_hanging() {
    let project = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(project.path().join("assets/images")).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(project.path().join("assets/images/pipe.png"))
        .status()
        .expect("mkfifo runs");
    assert!(made.success());

    let (sent, landed) = std::sync::mpsc::channel();
    let root = project.path().to_path_buf();
    std::thread::spawn(move || {
        let read = super::read::read_placed_image(&root, "assets/images/pipe.png", "x");
        let _ = sent.send(read.map(|_| ()));
    });
    let read = landed
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the read did not hang");

    assert!(
        matches!(
            read,
            Err(signex_types::image_asset::ImageReadError::Refused(
                signex_types::image_asset::ImageRefusal::NotARegularFile
            ))
        ),
        "{read:?}"
    );
}

/// The print preview draws the pictures the PDF embeds: its layout job
/// reads the files, and later pages are drawn with them.
#[test]
fn the_print_preview_reads_the_placed_pictures() {
    let project = tempfile::tempdir().unwrap();
    let bytes = png(40, 20);
    write(&project.path().join("assets/images/plot.png"), &bytes);
    let (mut app, _sheet) = app_in(
        project.path(),
        sheet_naming("assets/images/plot.png", &content_hash(&bytes)),
    );

    let task = app.handle_print_preview_requested();
    crate::app::handlers::menu::export::settle(&mut app, task);

    let preview = app.document_view.preview.as_ref().expect("the preview");
    let source = preview.raster_source.as_ref().expect("a layout");
    assert_eq!(source.options.pdf.images.len(), 1);
}
