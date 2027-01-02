//! #3249: the copy into the project follows the picture, not the sheet it
//! was picked on. A cut and paste to another sheet, a rename and a Save As
//! into another folder still write it; a file of other content at its path
//! sends it to a free name the images then show; a failed copy keeps its
//! bytes and the sheet dirty. Also the bounded reads and the print preview's
//! pictures.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use signex_types::image_asset::{PendingImageCopy, content_hash};
use signex_types::schematic::{Point, SchDrawing, SchImage, SchematicSheet};
use uuid::Uuid;

use super::CopiesFor;
use super::ImagesMsg;
use super::read::{CopyFailure, CopyLanded};
use super::tests::{answered, app_in, empty_sheet, images, place, png, undo, write};
use crate::app::handlers::editing_commands::net_color_driver::{add_sheet_with, is_dirty};
use crate::app::{EditMsg, FileMsg, Message, Signex};
use crate::task_driver::TaskDriver;

/// Save the sheet at `target` (from `save_as_from` for a Save As) and land
/// every message the save yields, the copies included.
fn save(app: &mut Signex, target: &Path, save_as_from: Option<PathBuf>) {
    crate::test_adapter::saves_to_disk(app);
    let task = match save_as_from {
        // The pick in the dialog, which grants the picked folder.
        Some(from_path) => app.update(Message::File(FileMsg::SaveAs {
            from_path,
            to_path: target.to_path_buf(),
        })),
        None => app
            .begin_schematic_save(target.to_path_buf(), None)
            .expect("the save starts"),
    };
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
    crate::test_adapter::saves_to_disk(&mut app);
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

/// #3249 review: the copies land before the Save As re-keys the tab, so the
/// sheet being saved counts as one of the new folder's; a copy sent to a
/// free name relinks it, and it stays unsaved until it names that name.
#[test]
fn save_as_into_a_folder_whose_path_is_taken_relinks_the_new_sheet() {
    let project = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let Picked {
        mut app,
        sheet,
        bytes,
        file,
        ..
    } = picked_into(project.path());
    let taken = write(&elsewhere.path().join(&file), &png(1, 1));
    let target = elsewhere.path().join("main.snxsch");

    save(&mut app, &target, Some(sheet));

    assert!(app.document_state.engines.contains_key(&target), "re-keyed");
    let [image]: [SchImage; 1] = images(&app).try_into().expect("one image");
    assert!(
        image.file.starts_with("assets/images/logo-"),
        "{}",
        image.file
    );
    assert_eq!(
        std::fs::read(elsewhere.path().join(&image.file)).unwrap(),
        bytes
    );
    assert_eq!(std::fs::read(&taken).unwrap(), png(1, 1), "not replaced");
    assert!(
        is_dirty(&app, &target),
        "the images followed the copy after the save's snapshot, so the tab stays unsaved"
    );

    save(&mut app, &target, None);

    let on_disk = std::fs::read_to_string(&target).unwrap();
    assert!(
        on_disk.contains(&image.file),
        "the new sheet names the copy"
    );
    assert!(!is_dirty(&app, &target));
}

/// #3275: the sheet bytes a save writes name the free name its copy took,
/// not the taken path; a crash before the next save leaves no reference to
/// another file's picture.
#[test]
fn the_sheet_a_save_writes_names_the_free_name_its_copy_took() {
    let project = tempfile::tempdir().unwrap();
    let Picked {
        mut app,
        sheet,
        file,
        ..
    } = picked_into(project.path());
    write(&project.path().join(&file), &png(1, 1));

    save(&mut app, &sheet, None);

    let [image]: [SchImage; 1] = images(&app).try_into().expect("one image");
    assert_ne!(image.file, file);
    let on_disk = std::fs::read_to_string(&sheet).unwrap();
    assert!(
        on_disk.contains(&image.file),
        "the written sheet names where the picture landed"
    );
    assert!(!on_disk.contains(&file), "not the taken path");
}

/// #3275: the same for a Save As into a folder whose path is taken: the new
/// file names the free name from its first write.
#[test]
fn a_save_as_whose_copy_took_a_free_name_writes_the_new_sheet_naming_it() {
    let project = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let Picked {
        mut app,
        sheet,
        file,
        ..
    } = picked_into(project.path());
    write(&elsewhere.path().join(&file), &png(1, 1));
    let target = elsewhere.path().join("main.snxsch");

    save(&mut app, &target, Some(sheet));

    let [image]: [SchImage; 1] = images(&app).try_into().expect("one image");
    assert_ne!(image.file, file);
    let on_disk = std::fs::read_to_string(&target).unwrap();
    assert!(
        on_disk.contains(&image.file),
        "the new sheet names where the picture landed"
    );
    assert!(!on_disk.contains(&file), "not the taken path");
}

/// A project in `dir` listing `sheets/main.snxsch`, open, with a picture
/// picked from outside placed on it: its copy belongs to the project folder.
/// The sheet's folder is on disk, as a listed sheet's is: a sheet write never
/// makes a missing folder (#1828), so a Save As beside it needs it.
fn picked_on_a_listed_sheet_in_a_subfolder(dir: &Path) -> Picked {
    std::fs::create_dir_all(dir.join("sheets")).unwrap();
    let outside = tempfile::tempdir().unwrap();
    let bytes = png(30, 20);
    let path = write(&outside.path().join("logo.png"), &bytes);
    let mut app = crate::app::handlers::menu::export::tests::app_workspace(
        &dir.to_string_lossy(),
        &["sheets/main.snxsch"],
    );
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 2.54;
    let sheet = dir.join("sheets/main.snxsch");
    add_sheet_with(&mut app, &sheet, empty_sheet());
    crate::test_adapter::saves_to_disk(&mut app);
    let answer = answered(place(&mut app, &path, &[]));
    let file = answer["file"].as_str().expect("a file").to_string();
    Picked {
        app,
        sheet,
        bytes,
        file,
        _outside: outside,
    }
}

/// #3275 point 2: a Save As of a listed sheet beside itself in a subfolder
/// is listed by the project only after its write, yet its pictures belong to
/// the project folder, where the sheet reads them once listed.
#[test]
fn save_as_of_a_listed_sheet_in_a_subfolder_copies_into_the_project_folder() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let Picked {
        mut app,
        sheet,
        bytes,
        file,
        ..
    } = picked_on_a_listed_sheet_in_a_subfolder(dir);
    let target = dir.join("sheets/main2.snxsch");

    save(&mut app, &target, Some(sheet));

    assert_eq!(
        std::fs::read(dir.join(&file)).ok(),
        Some(bytes),
        "the picture is in the project's assets"
    );
    assert!(
        !dir.join("sheets").join(&file).exists(),
        "nothing beside the sheet"
    );
    assert!(app.document_state.engines.contains_key(&target), "re-keyed");
}

/// #3275 point 2: when that copy fails, the new sheet stays unsaved, so the
/// quit and close prompts still ask.
#[test]
fn a_failed_copy_of_a_save_as_beside_a_listed_sheet_keeps_the_new_sheet_unsaved() {
    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let Picked { mut app, sheet, .. } = picked_on_a_listed_sheet_in_a_subfolder(dir);
    // A file where the project's images folder belongs.
    write(&dir.join("assets/images"), b"not a folder");
    let target = dir.join("sheets/main2.snxsch");

    save(&mut app, &target, Some(sheet));

    assert!(
        is_dirty(&app, &target),
        "the picture still owes its copy into the project"
    );
    assert_eq!(app.document_state.image_copies.len(), 1, "the bytes stay");
}

/// #3275 review: the project file is held by the time the Save As lands, so
/// the project does not list the new sheet and its pictures belong to its
/// own folder, not the project folder the copies went to. The picture is
/// owed there again and the sheet stays unsaved.
#[test]
fn a_save_as_whose_project_is_held_when_it_lands_owes_the_picture_to_the_sheets_folder() {
    use crate::app::document_lease::tests::{hold, holder_host};

    let project = tempfile::tempdir().unwrap();
    let dir = project.path();
    let Picked { app, sheet, .. } = picked_on_a_listed_sheet_in_a_subfolder(dir);
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    let target = dir.join("sheets").join("main2.snxsch");
    let task = app
        .begin_schematic_save(target.clone(), Some(sheet))
        .unwrap();
    let mut driver = TaskDriver::new();
    let messages = driver.outputs(task).expect("the save runs");
    // Held after the copies went to the project folder, before the write's
    // completion re-points the project.
    let project_file = app.document_state.projects[0].path.clone();
    hold(&book, &project_file);

    for message in messages {
        driver.send(&mut app, message).expect("lands");
    }

    assert!(
        is_dirty(&app, &target),
        "the picture is missing beside the new sheet, so it stays unsaved"
    );
    let sheets = dir.join("sheets");
    assert!(
        (app.document_state.image_copies.iter()).any(|copy| copy.root == sheets),
        "the picture is owed to the new sheet's own folder"
    );
}

/// A Save As whose sheet write fails after its copy took a free name: the
/// sheet stays in its own folder naming that name, and the copy waits for
/// it there, so its next save writes the picture beside it.
#[test]
fn a_failed_save_as_after_a_renamed_copy_keeps_the_picture_for_the_old_folder() {
    let project = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    let Picked {
        mut app,
        sheet,
        bytes,
        file,
        ..
    } = picked_into(project.path());
    write(&elsewhere.path().join(&file), &png(1, 1));
    // A folder where the new sheet goes: its write fails.
    let target = elsewhere.path().join("main.snxsch");
    std::fs::create_dir(&target).unwrap();

    save(&mut app, &target, Some(sheet.clone()));

    assert!(app.document_state.engines.contains_key(&sheet), "not moved");
    let [image]: [SchImage; 1] = images(&app).try_into().expect("one image");
    assert!(
        image.file.starts_with("assets/images/logo-"),
        "{}",
        image.file
    );
    assert!(is_dirty(&app, &sheet));

    save(&mut app, &sheet, None);

    assert_eq!(
        std::fs::read(project.path().join(&image.file)).unwrap(),
        bytes,
        "the picture the sheet names is in its own folder"
    );
    assert!(!is_dirty(&app, &sheet));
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
    // The read runs on its own thread so a FIFO that blocks it can time out.
    // ast-grep-ignore: no-raw-spawn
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

/// The preview says which file it could not read, as the PDF export does.
#[test]
fn the_print_preview_says_which_image_file_it_left_out() {
    let project = tempfile::tempdir().unwrap();
    let (mut app, _sheet) = app_in(
        project.path(),
        sheet_naming("assets/images/preview-gone-3249.png", "ab"),
    );
    let needle = "preview-gone-3249.png was not embedded";
    let before = crate::diagnostics::logged_count(needle);

    let task = app.handle_print_preview_requested();
    crate::app::handlers::menu::export::settle(&mut app, task);

    assert!(crate::diagnostics::logged_count(needle) > before, "said");
}

fn is_copies_written(message: &Message) -> bool {
    matches!(
        message,
        Message::Edit(EditMsg::Images(ImagesMsg::CopiesWritten { .. }))
    )
}

fn is_document_saved(message: &Message) -> bool {
    matches!(message, Message::File(FileMsg::PortSave(_)))
}

/// The copy lands before the sheet that names it, inside the same save, so
/// the write's completion knows whether a copy is still owed.
#[test]
fn the_picture_is_copied_before_the_sheet_write_lands() {
    let project = tempfile::tempdir().unwrap();
    let Picked {
        mut app,
        sheet,
        bytes,
        file,
        ..
    } = picked_into(project.path());
    let task = app.begin_schematic_save(sheet.clone(), None).unwrap();
    let mut driver = TaskDriver::new();

    let messages = driver.outputs(task).expect("the save runs");

    let copied = messages.iter().position(is_copies_written).expect("a copy");
    let saved = messages
        .iter()
        .position(is_document_saved)
        .expect("a write");
    assert!(copied < saved, "the copy reports first");
    for message in messages {
        driver.send(&mut app, message).expect("lands");
    }
    assert_eq!(std::fs::read(project.path().join(&file)).unwrap(), bytes);
    assert!(!is_dirty(&app, &sheet));
}

/// The write's token is taken when the save begins, before its copies run.
#[test]
fn the_save_holds_its_file_before_a_picture_is_copied() {
    let project = tempfile::tempdir().unwrap();
    let Picked {
        mut app,
        sheet,
        file,
        ..
    } = picked_into(project.path());
    let _not_run = app.begin_schematic_save(sheet.clone(), None).unwrap();
    assert!(app.document_state.document_saves.is_store_writing(&sheet));
    assert!(!project.path().join(&file).exists(), "no copy ran yet");
}

/// Fails a barrier that never opens; never decides a pass.
const WAIT_ENDS: std::time::Duration = std::time::Duration::from_secs(10);

/// Quit waits on the document saves; the copy runs inside the save, so the
/// picture is on disk before that wait ends.
#[test]
fn the_quit_waits_for_a_copy_still_being_written() {
    let project = tempfile::tempdir().unwrap();
    let Picked {
        mut app,
        sheet,
        file,
        ..
    } = picked_into(project.path());
    let task = app.begin_schematic_save(sheet, None).unwrap();
    let barrier = app.document_state.document_saves.quit_drain();
    let observer = barrier.clone();
    let target = project.path().join(&file);
    let (sent, waited) = std::sync::mpsc::channel();
    // A second thread waits on the save barrier while this one saves.
    // ast-grep-ignore: no-raw-spawn
    std::thread::spawn(move || {
        barrier.wait();
        let _ = sent.send(target.exists());
    });
    // The waiter is blocked before the save runs, so the wait is exercised.
    observer.until_waiting(1);

    let _ = TaskDriver::new().outputs(task).expect("the save runs");

    let on_disk = waited.recv_timeout(WAIT_ENDS).expect("the wait ended");
    assert!(on_disk, "the picture was written before the wait ended");
}

/// A copy that fails while the sheet's tab closes keeps the sheet's engine
/// and keeps it unsaved, so the quit prompt still lists it.
#[test]
fn a_failed_copy_keeps_a_closed_tab_unsaved_for_the_quit_prompt() {
    let project = tempfile::tempdir().unwrap();
    let Picked { mut app, sheet, .. } = picked_into(project.path());
    write(&project.path().join("assets/images"), b"not a folder");
    let task = app.begin_schematic_save(sheet.clone(), None).unwrap();
    let mut driver = TaskDriver::new();
    let messages = driver.outputs(task).expect("the save runs");
    let tab = app
        .document_state
        .tabs
        .iter()
        .position(|tab| tab.path == sheet)
        .expect("a tab");
    let _ = app.close_tab_parking_dirty(tab);

    for message in messages {
        driver.send(&mut app, message).expect("lands");
    }

    assert!(app.document_state.engines.contains_key(&sheet));
    assert!(app.unsaved_set().paths().contains(&sheet));
    assert_eq!(app.document_state.image_copies.len(), 1, "the bytes stay");
}

/// Exclude from Project's Save writes the sheet with a blocking save; the
/// pictures it shows are copied there too.
#[test]
fn exclude_from_projects_save_copies_the_picture() {
    let project = tempfile::tempdir().unwrap();
    let Picked {
        mut app,
        sheet,
        bytes,
        file,
        ..
    } = picked_into(project.path());

    app.try_save_dirty_path(&sheet).expect("saved");

    assert_eq!(std::fs::read(project.path().join(&file)).unwrap(), bytes);
    assert!(!is_dirty(&app, &sheet));
    assert!(app.document_state.image_copies.is_empty());
}

/// Two saves copying the same picture at once: the second finds the first's
/// file at its free name, and that counts as landed.
#[test]
fn a_free_name_that_already_holds_the_picture_counts_as_landed() {
    let project = tempfile::tempdir().unwrap();
    let bytes = png(30, 20);
    let file = "assets/images/logo-1.png";
    let target = write(&project.path().join(file), &bytes);
    let copy = PendingImageCopy {
        root: project.path().to_path_buf(),
        file: "assets/images/logo.png".into(),
        hash: content_hash(&bytes),
        bytes: Arc::from(bytes.as_slice()),
    };

    let landed = super::read::land_copy(&copy, &target, file, CopyLanded::Renamed(file.into()));

    assert_eq!(landed, Ok(CopyLanded::Renamed(file.into())));
    let other = write(&project.path().join("assets/images/other.png"), &png(1, 1));
    assert_eq!(
        super::read::land_copy(
            &copy,
            &other,
            "assets/images/other.png",
            CopyLanded::Written
        ),
        Err(CopyFailure::Exists("assets/images/other.png".into())),
        "other content is never replaced"
    );
    assert_eq!(std::fs::read(&other).unwrap(), png(1, 1));
}

/// The line for a lost race names the path the other file took.
#[test]
fn the_exists_line_names_the_path_another_file_took() {
    let project = tempfile::tempdir().unwrap();
    let Picked { mut app, sheet, .. } = picked_into(project.path());
    let copy = app.document_state.image_copies[0].clone();
    let taken = "assets/images/taken-3249-race.png";
    // The copy result is landed by a direct call, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    let save = CopiesFor {
        source: sheet.clone(),
        target: sheet,
    };

    app.image_copies_written(&save, vec![(copy, Err(CopyFailure::Exists(taken.into())))]);

    assert_eq!(caught.count(taken), 1);
    assert_eq!(app.document_state.image_copies.len(), 1, "the bytes stay");
}
