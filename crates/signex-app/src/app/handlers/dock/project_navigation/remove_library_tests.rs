//! #1847 — removing a library unmounts it, a delete takes only the library's
//! own files, and the dialog says how many placed parts use it.

use std::fs;
use std::path::PathBuf;

use uuid::Uuid;

use super::remove_library_usage::{LibraryUsage, usage_text};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::path_ops::settle;
use crate::app::{
    ContextMenuMsg, LibraryRowRef, Message, ProjectTreeAction, RemoveChoice, RemoveMsg, Signex,
};
use crate::library::state::{LibraryDisplaySettings, OpenLibrary};
use crate::test_scope::OwnLines;
use signex_types::project::{LibraryEntry, LibraryEntryKind};

struct Fixture {
    app: Signex,
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    manifest: PathBuf,
    row: LibraryRowRef,
}

/// A project in a tempdir listing `libs/Power/Power.snxlib`, mounted, with
/// symbol files, a datasheet and an unrelated user file beside it.
fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().expect("tempdir");
    let project_dir = tmp.path().to_path_buf();
    let dir = project_dir.join("libs").join("Power");
    fs::create_dir_all(dir.join("symbols")).unwrap();
    fs::create_dir_all(dir.join("assets/datasheets")).unwrap();
    let manifest = dir.join("Power.snxlib");
    fs::write(&manifest, b"manifest").unwrap();
    fs::write(dir.join("symbols/a.snxsym"), b"sym").unwrap();
    fs::write(dir.join("assets/datasheets/d.pdf"), b"pdf").unwrap();
    fs::write(dir.join("my-notes.txt"), b"keep me").unwrap();
    fs::write(project_dir.join("ProjectA.snxprj"), b"{}").unwrap();

    let mut app = app_workspace(&project_dir.to_string_lossy(), &[]);
    app.document_state.projects[0]
        .data
        .libraries
        .push(LibraryEntry {
            path: PathBuf::from("libs/Power/Power.snxlib"),
            kind: LibraryEntryKind::ProjectLocal,
            library_id: None,
            unknown: Default::default(),
        });
    app.refresh_panel_ctx();
    app.library.open_libraries.push(OpenLibrary {
        root: manifest.clone(),
        display_name: "Power".into(),
        library_id: Uuid::now_v7(),
        tables: Default::default(),
        cached_components: Vec::new(),
        cached_symbols: Vec::new(),
        cached_footprints: Vec::new(),
        cached_sims: Vec::new(),
        cached_classes: Vec::new(),
        observed_stamp: None,
        dangling: Default::default(),
        pricing: Default::default(),
        alternate_supply: Default::default(),
        own_edit_stamp: None,
        display: LibraryDisplaySettings::default(),
        provenance: Default::default(),
    });
    let row = LibraryRowRef {
        project_id: app.document_state.projects[0].id,
        root: manifest.clone(),
    };
    Fixture {
        app,
        _tmp: tmp,
        dir,
        manifest,
        row,
    }
}

fn remove(f: &mut Fixture, choice: RemoveChoice) {
    let _ = f
        .app
        .update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
            ProjectTreeAction::RemoveLibrary(f.row.clone()),
        )));
    assert!(f.app.ui_state.remove_dialog.is_some(), "dialog opened");
    settle(&mut f.app, Message::Remove(RemoveMsg::Confirm(choice)));
}

#[test]
fn delete_takes_library_files_only_and_unmounts() {
    let mut f = fixture();

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(!f.manifest.exists());
    assert!(!f.dir.join("symbols").exists());
    assert!(!f.dir.join("assets").exists());
    assert_eq!(fs::read(f.dir.join("my-notes.txt")).unwrap(), b"keep me");
    assert!(f.app.library.library_at(&f.manifest).is_none());
    assert!(f.app.document_state.projects[0].data.libraries.is_empty());
}

#[test]
fn exclude_keeps_the_files_and_unmounts() {
    let mut f = fixture();

    remove(&mut f, RemoveChoice::ExcludeFromProject);

    assert!(f.manifest.exists());
    assert!(f.dir.join("symbols/a.snxsym").exists());
    assert!(f.app.library.library_at(&f.manifest).is_none());
}

#[test]
fn the_dialog_counts_parts_and_flags_unchecked_sheets() {
    let mut f = fixture();
    let _ = f
        .app
        .update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
            ProjectTreeAction::RemoveLibrary(f.row.clone()),
        )));
    let dialog = f.app.ui_state.remove_dialog.clone().expect("dialog");

    let line = f.app.library_usage_line(&dialog).expect("library mounted");
    assert!(line.contains("No parts"), "{line}");

    let text = usage_text(&LibraryUsage {
        placed_parts: 3,
        unchecked_sheets: 2,
    });
    assert!(text.contains("3 parts"), "{text}");
    assert!(text.contains("2 sheet(s) that are not open"), "{text}");
}

/// A second project lists the same library, so the first project removing it
/// leaves it mounted.
fn list_in_second_project(f: &mut Fixture) {
    let mut other = app_workspace(&f.dir.to_string_lossy(), &[])
        .document_state
        .projects
        .remove(0);
    other.id = f.app.document_state.mint_project_id();
    other.path = f.dir.join("ProjectB.snxprj");
    other.data.libraries.push(LibraryEntry {
        path: f.manifest.clone(),
        kind: LibraryEntryKind::Shared,
        library_id: None,
        unknown: Default::default(),
    });
    f.app.document_state.projects.push(other);
}

#[test]
fn another_projects_library_stays_mounted_after_exclude() {
    let mut f = fixture();
    list_in_second_project(&mut f);

    remove(&mut f, RemoveChoice::ExcludeFromProject);

    assert!(f.app.library.library_at(&f.manifest).is_some());
}

#[test]
fn exclude_with_a_dirty_editor_asks_instead_of_dropping_it() {
    let mut f = fixture();
    let row = crate::library::component_preview::test_row();
    let address = crate::library::state::EditorAddress::new(
        f.manifest.clone(),
        "components".into(),
        signex_library::RowId::from_uuid(row.row_id),
    );
    let mut preview = crate::library::state::ComponentPreviewState::from_row(row);
    preview.draft.dirty = true;
    f.app.open_row_editor(address, preview);

    remove(&mut f, RemoveChoice::ExcludeFromProject);

    assert!(f.app.library.close_library_confirm.is_some());
    assert!(f.app.library.library_at(&f.manifest).is_some());
}

// #2326 R0. The fixture mounts no adapter, so a row cannot be read through
// `OpenComponentRow`: the editor is parked as a tab close leaves it, and the
// typing goes through `update`.

/// A clean row editor of `f`'s library whose row has a numeric `tcr`.
fn parked_row(f: &mut Fixture) -> crate::library::state::EditorAddress {
    let mut row = crate::library::component_preview::test_row();
    row.parameters
        .insert("tcr".into(), signex_library::ParamValue::Number(1.0));
    let address = crate::library::state::EditorAddress::new(
        f.manifest.clone(),
        "components".into(),
        signex_library::RowId::from_uuid(row.row_id),
    );
    let preview = crate::library::state::ComponentPreviewState::from_row(row);
    f.app.open_row_editor(address.clone(), preview);
    address
}

/// [`parked_row`] with text typed into `tcr` that does not parse: not
/// dirty, but unsaved input.
fn half_typed_preview(f: &mut Fixture) -> crate::library::state::EditorAddress {
    use crate::library::messages::{EditorMsg, LibraryMessage};
    let address = parked_row(f);
    let task = f.app.update(Message::Library(LibraryMessage::EditorEvent {
        library_path: address.library_path.clone(),
        table: address.table.clone(),
        row_id: address.row_id,
        msg: EditorMsg::ParamSetNumberBuf {
            name: "tcr".into(),
            buf: "1.2.3".into(),
        },
    }));
    crate::app::path_ops::settle_task(&mut f.app, task);
    assert!(!f.app.document_state.row_drafts[&address].dirty);
    assert!(typed_text_kept(&f.app, &address));
    address
}

fn typed_text_kept(app: &Signex, address: &crate::library::state::EditorAddress) -> bool {
    app.row_editor(address).is_some_and(|editor| {
        editor.gui.params_edit_buf.get("tcr").map(String::as_str) == Some("1.2.3")
    })
}

/// Exclude with a half-typed row, answered with `choice` in the prompt.
fn exclude_then(f: &mut Fixture, choice: crate::library::messages::CloseLibraryChoice) {
    remove(f, RemoveChoice::ExcludeFromProject);
    assert!(f.app.library.close_library_confirm.is_some(), "asks");
    settle(
        &mut f.app,
        Message::Library(crate::library::messages::LibraryMessage::CloseLibraryConfirm(choice)),
    );
}

#[test]
fn exclude_with_only_typed_text_asks_and_keeps_the_text() {
    let mut f = fixture();
    let address = half_typed_preview(&mut f);

    remove(&mut f, RemoveChoice::ExcludeFromProject);

    let confirm = f.app.library.close_library_confirm.as_ref().expect("asks");
    assert_eq!(confirm.dirty_editors, vec![address.clone()]);
    assert!(f.app.library.library_at(&f.manifest).is_some());
    assert!(typed_text_kept(&f.app, &address));
}

#[test]
fn exclude_then_save_all_refuses_the_typo_and_keeps_library_and_text() {
    use crate::library::messages::CloseLibraryChoice;
    let mut f = fixture();
    let address = half_typed_preview(&mut f);

    exclude_then(&mut f, CloseLibraryChoice::SaveAll);

    // The typo, not the missing adapter, is what refused the save.
    let card = f
        .app
        .document_view
        .error_notice
        .as_ref()
        .map(|notice| signex_i18n::RenderTranslatable::render_en_us(&notice.detail))
        .unwrap_or_default();
    assert!(card.contains("tcr"), "the card names the field: {card:?}");
    assert!(
        f.app.library.library_at(&f.manifest).is_some(),
        "kept mounted"
    );
    assert!(typed_text_kept(&f.app, &address));
}

#[test]
fn exclude_then_discard_all_drops_the_row_and_unmounts() {
    use crate::library::messages::CloseLibraryChoice;
    let mut f = fixture();
    let address = half_typed_preview(&mut f);

    exclude_then(&mut f, CloseLibraryChoice::DiscardAll);

    assert!(!f.app.document_state.row_drafts.contains_key(&address));
    assert!(f.app.library.library_at(&f.manifest).is_none());
}

#[test]
fn delete_with_only_typed_text_is_refused() {
    let mut f = fixture();
    let address = half_typed_preview(&mut f);

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(f.manifest.exists(), "typed text dropped without asking");
    assert!(f.app.document_view.error_notice.is_some());
    assert!(typed_text_kept(&f.app, &address));
}

/// What the Delete card warns of when the library's row opens the dialog.
fn delete_warnings(f: &mut Fixture) -> Vec<String> {
    let open = ProjectTreeAction::RemoveLibrary(f.row.clone());
    let _ = f.app.handle_project_tree_action(open);
    let dialog = f.app.ui_state.remove_dialog.as_ref().expect("dialog");
    let content = f.app.remove_content(dialog, signex_i18n::I18n::en_us_ref());
    content.delete_warnings()
}

/// A library's delete refuses over unsaved edits, so the card says that, not
/// that they are lost: a symbol of its folder and a component row.
#[test]
fn the_delete_card_names_the_unsaved_edits_a_library_delete_waits_for() {
    let mut f = fixture();
    assert!(delete_warnings(&mut f).is_empty());
    let symbol = f.dir.join("symbols/a.snxsym");
    footprint_tab(&mut f, &symbol);
    f.app.document_state.mark_document_dirty(&symbol);
    assert_eq!(
        delete_warnings(&mut f),
        [
            "a.snxsym has unsaved edits, so the library cannot be deleted yet. \
          Save or close it first."
        ]
    );

    let row = half_typed_preview(&mut f);
    let row = crate::library::state::editor_label(&f.app.document_state.row_drafts, &row);
    let said = delete_warnings(&mut f);
    assert_eq!(said.len(), 1, "{said:?}");
    let both = format!("2 items of this library have unsaved edits: {row}, a.snxsym,");
    assert!(said[0].starts_with(&both), "{said:?}");
}

#[test]
fn exclude_drops_a_clean_row_editor_with_the_library() {
    let mut f = fixture();
    let address = parked_row(&mut f);

    remove(&mut f, RemoveChoice::ExcludeFromProject);

    assert!(f.app.library.close_library_confirm.is_none());
    assert!(f.app.library.library_at(&f.manifest).is_none());
    assert!(!f.app.document_state.row_drafts.contains_key(&address));
}

#[test]
fn a_sibling_library_in_the_folder_keeps_its_primitives() {
    let mut f = fixture();
    fs::write(f.dir.join("Other.snxlib"), b"sibling").unwrap();

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(!f.manifest.exists());
    assert!(f.dir.join("Other.snxlib").exists());
    assert!(f.dir.join("symbols/a.snxsym").exists());
}

#[test]
fn the_libraries_lock_files_go_with_it() {
    let mut f = fixture();
    fs::write(f.dir.join(".Power.snxlib.signex-writelock"), b"").unwrap();
    fs::write(f.dir.join(".Power.snxlib.signex-writelock.queue"), b"").unwrap();

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(!f.dir.join(".Power.snxlib.signex-writelock").exists());
    assert!(!f.dir.join(".Power.snxlib.signex-writelock.queue").exists());
}

/// #2652: a library Delete sends the manifest, its lock files and its known
/// files to the bin; the user's own file stays.
#[test]
fn a_library_delete_moves_the_manifest_and_its_lock_files_to_the_bin() {
    let mut f = fixture();
    let lock = f.dir.join(".Power.snxlib.signex-writelock");
    let queue = f.dir.join(".Power.snxlib.signex-writelock.queue");
    fs::write(&lock, b"").unwrap();
    fs::write(&queue, b"").unwrap();
    let fake = crate::io_ports::FakeBin::default();
    crate::test_adapter::deletes_into(&mut f.app, fake.clone());

    remove(&mut f, RemoveChoice::DeleteFile);

    // The store hands the bin resolved paths.
    let dir = f.dir.canonicalize().unwrap();
    let moved = fake.moved();
    let first = [&f.manifest, &lock, &queue].map(|path| dir.join(path.file_name().unwrap()));
    assert_eq!(moved[..3], first);
    assert!(moved.contains(&dir.join("symbols/a.snxsym")), "{moved:?}");
    assert!(
        moved.contains(&dir.join("assets/datasheets/d.pdf")),
        "{moved:?}"
    );
    assert!(!moved.contains(&dir.join("my-notes.txt")), "{moved:?}");
    assert_eq!(fs::read(f.dir.join("my-notes.txt")).unwrap(), b"keep me");
}

/// #2652: a bin that refuses the manifest keeps the library on disk and in
/// the project.
#[test]
fn a_library_the_bin_refuses_stays_on_disk() {
    let mut f = fixture();
    let refusal = crate::io_ports::BinRefusal::NoBin;
    let fake = crate::io_ports::FakeBin::refusing(refusal);
    crate::test_adapter::deletes_into(&mut f.app, fake);

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(f.manifest.exists());
    assert!(f.dir.join("symbols/a.snxsym").exists());
    assert_eq!(f.app.document_state.projects[0].data.libraries.len(), 1);
    assert!(f.app.document_view.error_notice.is_some());
}

fn left_on_disk_was_logged(caught: &OwnLines, left: &std::path::Path) -> bool {
    let left = format!("left on disk: {}", left.display());
    let entries = caught.lines();
    entries.iter().any(|entry| entry.message.contains(&left))
}

#[test]
fn a_library_delete_drops_the_saved_entry_and_reports_leftovers() {
    let caught = OwnLines::begin();
    let mut f = fixture();
    let project = &f.app.document_state.projects[0];
    let project_file = project.path.clone();
    signex_types::project::write_project(&project_file, &project.data).unwrap();

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(!f.manifest.exists());
    assert!(!f.dir.join("symbols").exists() && !f.dir.join("assets").exists());
    let saved = signex_types::project::parse_project(&project_file).unwrap();
    assert!(saved.libraries.is_empty());
    assert!(left_on_disk_was_logged(
        &caught,
        &f.dir.join("my-notes.txt")
    ));
}

/// The library's own folder is not known to be one Signex made, so it stays
/// when nothing is left in it, and Messages says so (write-ledger.md, E2).
#[test]
fn an_emptied_library_folder_stays_and_is_reported() {
    let caught = OwnLines::begin();
    let mut f = fixture();
    fs::remove_file(f.dir.join("my-notes.txt")).unwrap();
    let symbol = f.dir.join("symbols/a.snxsym");
    footprint_tab(&mut f, &symbol);

    remove(&mut f, RemoveChoice::DeleteFile);

    assert_eq!(fs::read_dir(&f.dir).unwrap().count(), 0);
    assert!(left_on_disk_was_logged(&caught, &f.dir));
    let tabs = &f.app.document_state.tabs;
    assert!(tabs.iter().all(|tab| tab.path != symbol), "its tab closed");
}

/// A clean footprint editor tab on `path`.
fn footprint_tab(f: &mut Fixture, path: &std::path::Path) {
    let file =
        signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("fp"));
    f.app.document_state.footprint_editors.insert(
        path.to_path_buf(),
        crate::app::FootprintDocument::new(path.to_path_buf(), file),
    );
    f.app.document_state.tabs.push(crate::app::TabInfo {
        title: "fp".into(),
        path: path.to_path_buf(),
        project_id: None,
        kind: crate::app::TabKind::FootprintEditor(path.to_path_buf()),
    });
}

#[test]
fn delete_closes_the_tabs_of_the_primitives_it_removed() {
    let mut f = fixture();
    let removed = f.dir.join("symbols/a.snxsym");
    let kept = f.dir.join("my-notes.txt");
    footprint_tab(&mut f, &removed);
    footprint_tab(&mut f, &kept);

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(
        !f.app
            .document_state
            .footprint_editors
            .contains_key(&removed)
    );
    assert!(f.app.document_state.footprint_editors.contains_key(&kept));
    let tabs: Vec<_> = f.app.document_state.tabs.iter().map(|t| &t.path).collect();
    assert_eq!(tabs, [&kept]);
}

#[test]
fn delete_is_refused_while_a_primitive_draft_is_unsaved() {
    let mut f = fixture();
    let draft = f.dir.join("symbols/a.snxsym");
    footprint_tab(&mut f, &draft);
    f.app.document_state.mark_document_dirty(&draft);

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(f.manifest.exists());
    assert!(draft.exists());
    assert!(f.app.document_view.error_notice.is_some());
    assert!(f.app.document_state.is_document_dirty(&draft));
}

#[test]
fn delete_is_refused_while_a_library_write_is_queued() {
    let mut f = fixture();
    let _turn = f.app.library.writes.turn(&f.manifest);

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(f.manifest.exists());
    assert!(f.app.document_view.error_notice.is_some());
}

#[test]
fn delete_is_refused_while_the_library_is_still_mounting() {
    let mut f = fixture();
    f.app.library.pending_mounts.insert(
        f.manifest.clone(),
        crate::library::mount::MountIntent::Silent,
    );

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(f.manifest.exists());
    assert!(f.app.document_view.error_notice.is_some());
}

#[test]
fn delete_unmounts_even_when_another_project_lists_it() {
    let mut f = fixture();
    list_in_second_project(&mut f);

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(!f.manifest.exists());
    assert!(f.app.library.library_at(&f.manifest).is_none());
}

#[test]
fn a_project_model_folder_beside_the_library_survives_delete() {
    let mut f = fixture();
    fs::create_dir_all(f.dir.join("models")).unwrap();
    fs::write(f.dir.join("models/board.step"), b"pcb model").unwrap();

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(!f.manifest.exists());
    assert_eq!(
        fs::read(f.dir.join("models/board.step")).unwrap(),
        b"pcb model"
    );
}

#[test]
fn a_primitive_under_the_library_cannot_be_saved_while_its_delete_runs() {
    let mut f = fixture();
    let draft = f.dir.join("symbols/a.snxsym");
    footprint_tab(&mut f, &draft);
    // The delete worker is started but not run yet.
    let _worker = start_delete(&mut f);
    assert!(
        f.app.refuse_while_path_op(&draft, "saved").is_err(),
        "a save during the delete worker is either deleted after it reports saved, or recreates an orphan"
    );
}

#[test]
fn delete_with_a_dirty_component_editor_is_refused() {
    let mut f = fixture();
    let row = crate::library::component_preview::test_row();
    let address = crate::library::state::EditorAddress::new(
        f.manifest.clone(),
        "components".into(),
        signex_library::RowId::from_uuid(row.row_id),
    );
    let mut preview = crate::library::state::ComponentPreviewState::from_row(row);
    preview.draft.dirty = true;
    f.app.open_row_editor(address.clone(), preview);

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(
        f.manifest.exists(),
        "unsaved row edits dropped without asking"
    );
    assert!(f.app.document_view.error_notice.is_some());
    let draft = f.app.document_state.row_drafts.get(&address);
    assert!(draft.is_some_and(|draft| draft.dirty), "the edits are kept");
}

#[test]
fn a_folder_with_a_project_file_keeps_its_primitives() {
    let mut f = fixture();
    fs::write(f.dir.join("Board.SNXPRJ"), b"{}").unwrap();

    remove(&mut f, RemoveChoice::DeleteFile);

    assert!(!f.manifest.exists());
    assert!(f.dir.join("symbols/a.snxsym").exists());
}

/// Guard for the report path: the primitive editor dispatch refuses edits
/// during a library delete (#1939), but the Component Preview and undo/redo
/// can still dirty an editor, so the test dirties it directly.
#[test]
fn an_editor_dirtied_while_the_delete_ran_is_reported_not_dropped_silently() {
    // The delete's result is handled with the app, on this thread.
    let caught = OwnLines::begin();
    let mut f = fixture();
    let delete = start_delete(&mut f);
    // The editor goes dirty after Confirm checked for dirty ones, while the
    // delete worker runs.
    dirty_preview(&mut f);
    crate::app::path_ops::settle_task(&mut f.app, delete);

    assert!(!f.manifest.exists(), "the delete went through");
    assert_eq!(
        lost_edit_lines(&caught, &f),
        1,
        "the discarded edits are named in Messages, with this library's path"
    );
}

/// The same for a primitive in the library's folders, counted once.
#[test]
fn a_primitive_dirtied_while_the_delete_ran_is_reported_once() {
    // The delete's result is handled with the app, on this thread.
    let caught = OwnLines::begin();
    let mut f = fixture();
    let delete = start_delete(&mut f);
    let symbol = f.dir.join("symbols/a.snxsym");
    footprint_tab(&mut f, &symbol);
    f.app.document_state.mark_document_dirty(&symbol);
    crate::app::path_ops::settle_task(&mut f.app, delete);

    assert!(!symbol.exists(), "the delete went through");
    assert!(f.app.document_state.tabs.iter().all(|t| t.path != symbol));
    let folder = f.dir.display().to_string();
    let lines: Vec<_> = (caught.lines().iter())
        .filter(|e| e.message.contains(&folder) && e.message.contains("unsaved document(s)"))
        .map(|e| e.message.clone())
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains("discarded 1 "), "{lines:?}");
}

/// #2326 slice 4a (R2c): a deleted library's rows leave the core map, the
/// clean one open before the delete and the one dirtied while it ran, so
/// neither Save All nor the quit prompt can list a row of a library that
/// is gone.
#[test]
fn a_delete_drops_the_library_rows_from_the_core_map() {
    let mut f = fixture();
    let clean = parked_row(&mut f);
    let delete = start_delete(&mut f);
    let row = crate::library::component_preview::test_row();
    let dirtied = crate::library::state::EditorAddress::new(
        f.manifest.clone(),
        "components".into(),
        signex_library::RowId::from_uuid(row.row_id),
    );
    let mut preview = crate::library::state::ComponentPreviewState::from_row(row);
    preview.draft.dirty = true;
    f.app.open_row_editor(dirtied.clone(), preview);
    crate::app::path_ops::settle_task(&mut f.app, delete);

    assert!(f.app.library.library_at(&f.manifest).is_none());
    assert!(!f.app.document_state.row_drafts.contains_key(&clean));
    assert!(!f.app.document_state.row_drafts.contains_key(&dirtied));
    assert!(
        f.app
            .library
            .dirty_editors(&f.app.document_state.row_drafts)
            .is_empty(),
        "nothing left for Save All or the quit prompt"
    );
}

#[test]
fn a_delete_that_found_nothing_on_disk_still_says_the_editor_was_dropped() {
    let caught = OwnLines::begin();
    let mut f = fixture();
    let delete = start_delete(&mut f);
    // The file is gone before the worker looks: this app deletes nothing.
    fs::remove_file(&f.manifest).unwrap();
    dirty_preview(&mut f);
    crate::app::path_ops::settle_task(&mut f.app, delete);

    assert_eq!(
        lost_edit_lines(&caught, &f),
        1,
        "the dropped edits are named"
    );
    let library = f.manifest.display().to_string();
    assert!(
        caught.lines().iter().any(|e| {
            e.message.contains(&library) && e.message.contains("already gone from disk")
        }),
        "the line says the file was already gone, not that it was deleted"
    );
}

/// The bin took one file of a library folder and refused the other: the
/// unsaved diagram of the one left keeps its edits, its mark and its view.
#[test]
fn a_diagram_whose_file_the_delete_left_keeps_its_edits_and_its_view() {
    use crate::app::core::block_diagram_editor::BlockDiagramEditor;
    use crate::app::state::scope::CaseFold;
    use signex_types::block_diagram::BlockDiagram;
    use signex_types::document_id::DocumentId;

    let mut f = fixture();
    let [gone, left] = ["gone.snxblk", "left.snxblk"].map(|n| f.dir.join("symbols").join(n));
    for path in [&gone, &left] {
        let editor = BlockDiagramEditor::created(BlockDiagram::with_id(DocumentId::new()));
        let docs = &mut f.app.document_state;
        docs.block_diagrams.editors.insert(path.clone(), editor);
        docs.mark_document_dirty(path);
        crate::app::block_diagram::view_of(&mut f.app.document_view.block_diagrams, path);
    }

    let stayed = [left.clone()];
    let _ = (f.app).forget_deleted_library_folders(&f.dir, &stayed, CaseFold::PRESERVE);

    let docs = &f.app.document_state;
    let views = &f.app.document_view.block_diagrams;
    for (path, is_kept) in [(&gone, false), (&left, true)] {
        let name = path.display();
        let is_held = docs.block_diagrams.editors.contains_key(path);
        assert_eq!(is_held, is_kept, "{name}: held");
        assert_eq!(docs.is_document_dirty(path), is_kept, "{name}: unsaved");
        assert_eq!(views.contains_key(path), is_kept, "{name}: view");
    }
}

/// Open the Remove dialog for `f`'s library and confirm Delete; the worker
/// task is returned unrun.
fn start_delete(f: &mut Fixture) -> iced::Task<Message> {
    crate::test_adapter::saves_to_disk(&mut f.app);
    let _ = f
        .app
        .update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
            ProjectTreeAction::RemoveLibrary(f.row.clone()),
        )));
    f.app.update(Message::Remove(RemoveMsg::Confirm(
        RemoveChoice::DeleteFile,
    )))
}

/// A Component Preview of `f`'s library, made dirty.
fn dirty_preview(f: &mut Fixture) {
    let row = crate::library::component_preview::test_row();
    let address = crate::library::state::EditorAddress::new(
        f.manifest.clone(),
        "components".into(),
        signex_library::RowId::from_uuid(row.row_id),
    );
    let mut preview = crate::library::state::ComponentPreviewState::from_row(row);
    preview.draft.dirty = true;
    f.app.open_row_editor(address, preview);
}

/// Messages that name the library at `f.manifest` and say edits were lost.
fn lost_edit_lines(caught: &OwnLines, f: &Fixture) -> usize {
    let library = f.manifest.display().to_string();
    (caught.lines().iter())
        .filter(|e| e.message.contains(&library) && e.message.contains("unsaved edits"))
        .count()
}
