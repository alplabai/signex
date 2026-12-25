//! #2652 — Delete moves the file to the OS bin and says so in Messages; a bin
//! that refuses leaves the file and the project entry where they were, with
//! no permanent fallback. The bin is a [`FakeBin`]: no test touches the real
//! one.

use std::path::{Path, PathBuf};

use signex_i18n::{I18n, RenderTranslatable, ids};
use signex_types::project::{parse_project, write_project};

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{
    FootprintDocument, Message, RemoveChoice, RemoveDialogState, RemoveMsg, Signex, TabInfo,
    TabKind, WindowMsg,
};
use crate::io_ports::{BinRefusal, FakeBin};
use crate::persist::ContentHash;

/// A project listing `Power.snxsch`, present on disk, deleting through `bin`.
fn app_with_sheet(bin: FakeBin) -> (Signex, tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let sheet = tmp.path().join("Power.snxsch");
    std::fs::write(&sheet, b"power").expect("sheet");
    let mut app = app_workspace(&tmp.path().to_string_lossy(), &["Power.snxsch"]);
    crate::test_adapter::deletes_into(&mut app, bin);
    (app, tmp, sheet)
}

/// Save the app's project; the file it is saved in.
fn save_project(app: &Signex) -> PathBuf {
    let project = &app.document_state.projects[0];
    write_project(&project.path, &project.data).expect("saved");
    project.path.clone()
}

fn delete(app: &mut Signex, target: &Path) {
    // A delete runs on a worker (#859); settle drives its completion.
    let confirm = confirm_delete(app, target);
    crate::app::path_ops::settle(app, confirm);
}

/// Open the Remove dialog on `target`; the message its Delete sends.
fn confirm_delete(app: &mut Signex, target: &Path) -> Message {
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
    Message::Remove(RemoveMsg::Confirm(RemoveChoice::DeleteFile))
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
    let resolved = sheet.canonicalize().expect("the sheet");

    delete(&mut app, &sheet);

    assert!(!sheet.exists());
    assert_eq!(fake.moved(), [resolved]);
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

/// The bin refuses after the entry was dropped, and the project folder then
/// takes no write that would put it back: nothing is deleted, the card says
/// the saved project is stale, and the project is left to save.
#[test]
fn a_project_that_cannot_be_put_back_is_reported_and_left_to_save() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let sheet = tmp.path().join("Power.snxsch");
    std::fs::write(&sheet, b"power").expect("sheet");
    let mut app = app_workspace(&tmp.path().to_string_lossy(), &["Power.snxsch"]);
    let bin = FakeBin::refusing_and_denying_new_files(BinRefusal::NoBin, tmp.path());
    crate::test_adapter::deletes_into(&mut app, bin);
    let project_file = save_project(&app);

    delete(&mut app, &sheet);

    assert_eq!(std::fs::read(&sheet).expect("kept"), b"power");
    let saved = parse_project(&project_file).expect("parsed");
    assert!(saved.sheets.is_empty(), "the entry stays dropped");
    assert!(app.document_state.is_document_dirty(&project_file));
    let notice = app.document_view.error_notice.as_ref().expect("notice");
    let said = notice.detail.render_en_us();
    assert!(said.contains("its folder has no recycle bin"), "{said}");
    assert!(said.contains("could not be restored ("), "{said}");
    // The bin holds the folder's deny; its end lets the folder be removed.
    drop(app);
}

/// #3960: a refused delete puts a linked project file's bytes back through
/// the link, which stays a link.
#[cfg(unix)]
#[test]
fn a_refused_delete_restores_a_linked_project_file_through_the_link() {
    let (mut app, tmp, sheet) = app_with_sheet(FakeBin::refusing(BinRefusal::NoBin));
    let link = save_project(&app);
    let real = tmp.path().join("shared.snxprj");
    std::fs::rename(&link, &real).expect("moved");
    std::os::unix::fs::symlink(&real, &link).expect("linked");
    let original = std::fs::read(&real).expect("the project");

    delete(&mut app, &sheet);

    assert!(sheet.exists(), "nothing was deleted");
    let kind = std::fs::symlink_metadata(&link).expect("the link");
    assert!(kind.file_type().is_symlink(), "the project file is a link");
    assert_eq!(std::fs::read(&real).expect("the project"), original);
}

/// A save of the file that began before the delete ends first, so nothing
/// writes it again after it is gone.
#[test]
fn a_delete_waits_for_the_older_save_of_its_file() {
    let (mut app, _tmp, sheet) = app_with_sheet(FakeBin::default());
    let project_file = save_project(&app);
    let _saving = (app.document_state.document_saves).begin_work(sheet.clone());

    delete(&mut app, &sheet);
    assert!(sheet.exists(), "its save still runs");
    assert_eq!(
        parse_project(&project_file).expect("parsed").sheets.len(),
        1
    );

    app.document_state.document_saves.finish(&sheet);
    crate::app::path_ops::settle(&mut app, Message::noop());
    assert!(!sheet.exists());
    assert!(
        parse_project(&project_file)
            .expect("parsed")
            .sheets
            .is_empty()
    );
}

/// A project file another program changed is not patched: the delete stops
/// and their change stays (write-ledger.md, E3).
#[test]
fn a_delete_stops_at_a_project_file_changed_outside() {
    let (mut app, _tmp, sheet) = app_with_sheet(FakeBin::default());
    let project_file = save_project(&app);
    let read = ContentHash::of(b"what the app read");
    app.record_disk_baseline(&project_file, read);
    let theirs = std::fs::read(&project_file).expect("the project");

    delete(&mut app, &sheet);

    assert!(sheet.exists(), "nothing was deleted");
    assert_eq!(std::fs::read(&project_file).expect("the project"), theirs);
    let notice = app.document_view.error_notice.as_ref().expect("notice");
    let said = notice.detail.render_en_us();
    assert!(said.contains("another program changed it"), "{said}");
}

/// Open `path` in a tab with an unsaved edit, as the kind its name says.
fn open_dirty(app: &mut Signex, path: &Path) {
    let kind = match path.extension().and_then(|e| e.to_str()) {
        Some("snxpcb") => {
            let board = crate::app::handlers::document_files::save_async_tests::empty_board();
            app.open_pcb_tab(path.to_path_buf(), "tab".into(), board);
            app.document_state.mark_document_dirty(path);
            return;
        }
        Some("snxfpt") => {
            let empty = signex_library::Footprint::empty("fp");
            let file = signex_library::FootprintFile::from_footprint(empty);
            let editor = FootprintDocument::new(path.to_path_buf(), file);
            (app.document_state.footprint_editors).insert(path.to_path_buf(), editor);
            TabKind::FootprintEditor(path.to_path_buf())
        }
        _ => {
            let engine = signex_engine::Engine::new(Default::default()).expect("engine");
            (app.document_state.engines).insert(path.to_path_buf(), engine);
            TabKind::Schematic
        }
    };
    app.document_state.tabs.push(TabInfo {
        title: "tab".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind,
    });
    app.document_state.mark_document_dirty(path);
}

/// `path` is open with the edit it had, still unsaved, and quit asks about it.
fn assert_edit_kept(app: &mut Signex, path: &Path) {
    let docs = &app.document_state;
    let name = path.display();
    assert!(docs.tabs.iter().any(|tab| tab.path == path), "{name}: tab");
    let held = docs.engines.contains_key(path)
        || docs.holds_pcb(path)
        || docs.footprint_editors.contains_key(path);
    assert!(held, "{name}: the edited document");
    assert!(docs.is_document_dirty(path), "{name}: unsaved");
    let _ = app.update(Message::Window(WindowMsg::CloseMainWindow));
    let asked = (app.ui_state.app_quit_confirm.as_ref()).expect("quit asks");
    assert!(asked.dirty_paths.iter().any(|p| p == path), "{name}: quit");
}

/// Make the project's sheet one that can be read: while it cannot, the delete
/// of another file is refused, as the sheet may place it.
fn make_readable(sheet: &Path) {
    let text = signex_types::format::SnxSchematic::new(Default::default())
        .write_string()
        .expect("serialise");
    std::fs::write(sheet, text).expect("the sheet");
}

/// A delete that stops takes no unsaved edit with it.
#[test]
fn a_stopped_delete_keeps_the_tab_and_its_unsaved_edits() {
    for name in ["Main.snxpcb", "Pad.snxfpt", "Power.snxsch"] {
        let refusing = FakeBin::refusing(BinRefusal::NoBin);
        let (mut app, tmp, sheet) = app_with_sheet(refusing);
        make_readable(&sheet);
        let target = tmp.path().join(name);
        std::fs::write(&target, b"on disk").expect("the file");
        open_dirty(&mut app, &target);

        delete(&mut app, &target);

        assert!(target.exists(), "{name}: nothing was deleted");
        let notice = app.document_view.error_notice.as_ref().expect("notice");
        let why = notice.detail.id();
        assert_eq!(why, Some(ids::NOTICE_DELETE_NO_BIN), "{name}: the bin");
        assert_edit_kept(&mut app, &target);
    }
}

/// The disk poll is quiet about a file only while its delete runs: once that
/// has stopped, a removal from outside raises the card again.
#[test]
fn a_file_removed_outside_after_a_stopped_delete_is_reported() {
    let (mut app, _tmp, sheet) = app_with_sheet(FakeBin::refusing(BinRefusal::NoBin));
    make_readable(&sheet);
    open_dirty(&mut app, &sheet);
    let held = ContentHash::of(&std::fs::read(&sheet).expect("the sheet"));
    app.record_disk_baseline(&sheet, held);
    delete(&mut app, &sheet);
    assert!(sheet.exists(), "the bin refused it");
    app.document_view.error_notice = None;

    std::fs::remove_file(&sheet).expect("removed outside");
    let tick = Message::Library(crate::library::messages::LibraryMessage::ExternalEditsPollTicked);
    crate::app::path_ops::settle(&mut app, tick);

    let notice = app.document_view.error_notice.as_ref().expect("a card");
    assert_eq!(notice.title.render_en_us(), "File Missing on Disk");
}

/// The same for a delete stopped by an outside change of the project file.
#[test]
fn a_delete_stopped_by_an_outside_change_keeps_the_unsaved_edits() {
    let (mut app, _tmp, sheet) = app_with_sheet(FakeBin::default());
    let project_file = save_project(&app);
    app.record_disk_baseline(&project_file, ContentHash::of(b"what the app read"));
    open_dirty(&mut app, &sheet);

    delete(&mut app, &sheet);

    assert!(sheet.exists(), "nothing was deleted");
    assert_edit_kept(&mut app, &sheet);
}

/// A delete that goes through says that it took unsaved edits along.
#[test]
fn a_deleted_boards_unsaved_edits_are_named_in_messages() {
    let _ = crate::diagnostics::init_logging();
    let (mut app, tmp, sheet) = app_with_sheet(FakeBin::default());
    make_readable(&sheet);
    let board = tmp.path().join("Main.snxpcb");
    std::fs::write(&board, b"on disk").expect("the file");
    open_dirty(&mut app, &board);

    delete(&mut app, &board);

    assert!(!board.exists());
    assert!(!app.document_state.holds_pcb(&board));
    let line = format!(
        "Deleted {}: discarded 1 unsaved document(s)",
        board.display()
    );
    assert!(logged(&line), "Messages: {line}");
}

/// The store compares the file with the version the delete was planned for,
/// so one that cannot be read stays, and the reason is shown.
#[cfg(unix)]
#[test]
fn a_file_that_cannot_be_read_is_not_deleted() {
    use std::os::unix::fs::PermissionsExt as _;
    let (mut app, _tmp, sheet) = app_with_sheet(FakeBin::default());
    let locked = std::fs::Permissions::from_mode(0o000);
    std::fs::set_permissions(&sheet, locked).expect("the mode is set");
    if std::fs::read(&sheet).is_ok() {
        return; // permissions are not enforced (running as root)
    }

    delete(&mut app, &sheet);

    assert!(sheet.exists(), "nothing was deleted");
    assert_eq!(app.document_state.projects[0].data.sheets.len(), 1);
    let notice = app.document_view.error_notice.as_ref().expect("notice");
    let said = notice.detail.render_en_us();
    assert!(said.contains("could not be read"), "{said}");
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
