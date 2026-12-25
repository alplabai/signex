//! #2652 — Delete moves the file to the OS bin and says so in Messages; a bin
//! that refuses leaves the file and the project entry where they were, with
//! no permanent fallback. The bin is a [`FakeBin`]: no test touches the real
//! one.

use std::path::{Path, PathBuf};

use signex_i18n::{I18n, RenderTranslatable, ids};
use signex_types::project::{parse_project, write_project};

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, RemoveChoice, RemoveDialogState, RemoveMsg, Signex};
use crate::io_ports::{BinRefusal, FakeBin, RecycleBin};
use crate::persist::ContentHash;

/// A project listing `Power.snxsch`, present on disk, deleting through `bin`.
fn app_with_sheet(bin: FakeBin) -> (Signex, tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let sheet = tmp.path().join("Power.snxsch");
    std::fs::write(&sheet, b"power").expect("sheet");
    let mut app = app_workspace(&tmp.path().to_string_lossy(), &["Power.snxsch"]);
    app.ui_state.io.bin = RecycleBin::Fake(bin);
    (app, tmp, sheet)
}

fn delete(app: &mut Signex, target: &Path) {
    let project_id = Some(app.document_state.projects[0].id);
    app.ui_state.remove_dialog = Some(RemoveDialogState {
        target_path: target.to_path_buf(),
        tree_path: vec![0],
        project_id,
        display_name: "Power.snxsch".to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    });
    // A delete runs on a worker (#859); settle drives its completion.
    crate::app::path_ops::settle(
        app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::DeleteFile)),
    );
}

fn bin_name() -> String {
    let en = I18n::en_us_ref();
    en.message_plain(crate::io_ports::bin_name(), &[])
}

fn logged(fragment: &str) -> bool {
    crate::diagnostics::recent_entries()
        .iter()
        .any(|e| e.message.contains(fragment))
}

#[test]
fn a_deleted_sheet_lands_in_the_bin_and_messages_say_where() {
    let _ = crate::diagnostics::init_logging();
    let store = tempfile::tempdir().expect("bin");
    let fake = FakeBin::storing(store.path());
    let (mut app, _tmp, sheet) = app_with_sheet(fake.clone());

    delete(&mut app, &sheet);

    assert!(!sheet.exists());
    assert_eq!(fake.moved(), std::slice::from_ref(&sheet));
    let landed = fake.stored_at(0, &sheet).expect("stored");
    assert_eq!(std::fs::read(landed).expect("read"), b"power");
    assert!(app.document_state.projects[0].data.sheets.is_empty());
    let line = format!("Moved {} to the {}.", sheet.display(), bin_name());
    assert!(logged(&line), "Messages: {line}");
}

/// Deleting a listed file writes the saved project: the next project save
/// compares with the file as the delete left it.
#[test]
fn a_delete_takes_the_projects_recorded_version_along() {
    let (mut app, _tmp, sheet) = app_with_sheet(FakeBin::default());
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("saved");
    let project_file = project.path.clone();
    let on_disk = |path: &Path| ContentHash::of(&std::fs::read(path).expect("the project"));
    let before = on_disk(&project_file);
    app.record_disk_baseline(&project_file, before);

    delete(&mut app, &sheet);

    let after = on_disk(&project_file);
    assert_ne!(after, before, "the entry was dropped");
    let recorded = app.document_state.document_saves.baseline(&project_file);
    assert_eq!(recorded, Some(after));
}

/// The saved project's entry is dropped before the move and put back when
/// the bin refuses, so disk ends as it began.
#[test]
fn a_bin_that_fails_keeps_the_file_and_its_entry() {
    let refusal = BinRefusal::Failed("the bin is full".to_string());
    let (mut app, _tmp, sheet) = app_with_sheet(FakeBin::refusing(refusal));
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("saved");
    let project_file = project.path.clone();

    delete(&mut app, &sheet);

    assert_eq!(std::fs::read(&sheet).expect("kept"), b"power");
    assert_eq!(app.document_state.projects[0].data.sheets.len(), 1);
    let saved = parse_project(&project_file).expect("parsed");
    assert_eq!(saved.sheets.len(), 1, "the saved entry is back");
    let notice = app.document_view.error_notice.as_ref().expect("notice");
    assert_eq!(notice.detail.id(), Some(ids::NOTICE_DELETE_NOT_BINNED));
    let said = notice.detail.render_en_us();
    assert!(said.contains("the bin is full"), "{said}");
    assert!(said.contains(&bin_name()), "{said}");
    assert!(said.contains("does not delete files permanently"), "{said}");
}

#[test]
fn a_folder_with_no_bin_refuses_the_delete() {
    let (mut app, _tmp, sheet) = app_with_sheet(FakeBin::refusing(BinRefusal::NoBin));

    delete(&mut app, &sheet);

    assert!(sheet.exists());
    assert_eq!(app.document_state.projects[0].data.sheets.len(), 1);
    let notice = app.document_view.error_notice.as_ref().expect("notice");
    assert_eq!(notice.detail.id(), Some(ids::NOTICE_DELETE_NO_BIN));
}
