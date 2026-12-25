//! Project/document lifecycle: modals, git pipeline, exit guard, open-gating.

use signex_app::app::{
    ContextMenuMsg, EditMsg, FileMsg, LoadedProject, Message, ProjectCloseChoice, ProjectMsg,
    ProjectTreeAction, RemoveChoice, RemoveDialogState, RemoveMsg, RenameDialogState, RenameMsg,
    Signex, WindowMsg,
};
use signex_i18n::RenderTranslatable;
use signex_types::project::{ProjectData, SheetEntry};

use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

// The general "exercise dispatchers without the iced runtime" methodology
// this whole regression suite follows lives in the parent module doc at
// `tests/regression.rs`.

// ─────────────────────────────────────────────────────────────────
// Smoke — `Signex::new()` constructs cleanly without iced runtime
// ─────────────────────────────────────────────────────────────────

#[test]
fn signex_new_constructs_with_default_state() {
    let (app, _initial_task) = Signex::new();
    // Empty workspace — nothing loaded.
    assert!(app.document_state.projects.is_empty());
    assert_eq!(app.document_state.active_project, None);
    assert!(app.document_state.tabs.is_empty());
    assert!(!app.document_state.has_dirty_documents());
    // Modals all closed.
    assert!(app.ui_state.rename_dialog.is_none());
    assert!(app.ui_state.remove_dialog.is_none());
    assert!(app.ui_state.project_close_confirm.is_none());
}

// ─────────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────────

/// Project skeleton: writes `<stem>.snxprj` + companion
/// `<stem>.snxsch` + `<stem>.snxpcb` into a fresh tempdir and
/// returns a populated `Signex` with the project loaded.
fn fixture_project_with_companions(stem: &str) -> (Signex, TempDir, PathBuf) {
    let tmp = TempDir::new().expect("tempdir");
    let dir = tmp.path().to_path_buf();

    let prj_path = dir.join(format!("{stem}.snxprj"));
    let sch_path = dir.join(format!("{stem}.snxsch"));
    let pcb_path = dir.join(format!("{stem}.snxpcb"));

    fs::write(&prj_path, b"{}").expect("write .snxprj");
    fs::write(&sch_path, b"schematic-bytes").expect("write .snxsch");
    fs::write(&pcb_path, b"pcb-bytes").expect("write .snxpcb");

    let (mut app, _initial_task) = Signex::new();

    let id = app.document_state.mint_project_id();
    let data = ProjectData {
        document_id: None,
        description: None,
        name: stem.to_string(),
        dir: dir.to_string_lossy().into_owned(),
        schematic_root: Some(format!("{stem}.snxsch")),
        pcb_file: Some(format!("{stem}.snxpcb")),
        sheets: Vec::new(),
        variant_definitions: Vec::new(),
        active_variant: None,
        variant_settings: Default::default(),
        libraries: Vec::new(),
        enable_git: false,
        net_classes: Vec::new(),
        rules: None,
        annotation: None,
        schematic_defaults: Default::default(),
        project_defaults: Default::default(),
        agent_journal: Default::default(),
        schematic_design: Default::default(),
        fab_outputs: None,
        router_tool_diameter: None,
        bom_alternates: Vec::new(),
        layout: None,
        extensions: Default::default(),
        lib_symbols: Default::default(),
        requirements: Default::default(),
        parameters: Default::default(),
        unknown: Default::default(),
    };
    app.document_state.projects.push(LoadedProject {
        id,
        path: prj_path.clone(),
        data,
        pending_libraries: std::collections::HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);

    (app, tmp, prj_path)
}

/// Open the rename modal targeting a project root.
fn arm_project_rename(app: &mut Signex, target: &Path, new_stem: &str) {
    app.ui_state.rename_dialog = Some(Box::new(RenameDialogState {
        project_id: None,
        target_path: target.to_path_buf(),
        tree_path: vec![0],
        buffer: new_stem.to_string(),
        error: None,
        is_project_rename: true,
        placing_symbols: Vec::new(),
        name_clash: None,
        placing_known: true,
    }));
}

/// Open the remove modal for a tree leaf.
fn arm_remove_dialog(app: &mut Signex, target: &Path) {
    app.ui_state.remove_dialog = Some(RemoveDialogState {
        project_id: None,
        target_path: target.to_path_buf(),
        tree_path: vec![0, 0],
        display_name: target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: target.is_dir(),
        choice: None,
    });
}

// ─────────────────────────────────────────────────────────────────
// F6 — Project rename scopes to .snxprj only
// ─────────────────────────────────────────────────────────────────

#[test]
fn f6_project_rename_does_not_touch_companion_snxsch_snxpcb() {
    let (mut app, tmp, old_prj) = fixture_project_with_companions("OldProj");
    let dir = tmp.path();
    let companion_sch = dir.join("OldProj.snxsch");
    let companion_pcb = dir.join("OldProj.snxpcb");

    arm_project_rename(&mut app, &old_prj, "NewProj");
    crate::settle_support::settle(&mut app, Message::Rename(RenameMsg::Submit));

    let new_prj = dir.join("NewProj.snxprj");
    assert!(!old_prj.exists(), "old .snxprj must be removed");
    assert!(new_prj.exists(), "new .snxprj must exist");

    // The whole point of F6: companion sheets / boards stay put.
    assert!(
        companion_sch.exists(),
        "companion .snxsch must NOT be renamed (F6)"
    );
    assert!(
        companion_pcb.exists(),
        "companion .snxpcb must NOT be renamed (F6)"
    );

    // No same-stem .snxsch/.snxpcb should appear under the new stem either.
    assert!(
        !dir.join("NewProj.snxsch").exists(),
        "must not produce a NewProj.snxsch shadow"
    );
    assert!(
        !dir.join("NewProj.snxpcb").exists(),
        "must not produce a NewProj.snxpcb shadow"
    );

    // In-memory state migrated to the new path.
    let project = &app.document_state.projects[0];
    assert_eq!(project.path, new_prj);
    assert_eq!(project.data.name, "NewProj");
    assert!(
        app.ui_state.rename_dialog.is_none(),
        "modal closed on success"
    );
}

#[test]
fn f6_project_rename_refuses_to_overwrite_existing_target() {
    let (mut app, tmp, old_prj) = fixture_project_with_companions("Alpha");

    // Pre-existing target file blocks the rename.
    let collision = tmp.path().join("Beta.snxprj");
    fs::write(&collision, b"existing content").unwrap();

    arm_project_rename(&mut app, &old_prj, "Beta");
    crate::settle_support::settle(&mut app, Message::Rename(RenameMsg::Submit));

    assert!(
        old_prj.exists(),
        "old .snxprj must NOT be removed on collision"
    );
    assert!(
        collision.exists(),
        "pre-existing target file must remain untouched"
    );
    let dlg = app
        .ui_state
        .rename_dialog
        .as_ref()
        .expect("modal should remain open with an error");
    assert!(dlg.error.is_some(), "modal carries an error message");
}

#[test]
fn f6_project_rename_rejects_path_separators_in_buffer() {
    let (mut app, _tmp, old_prj) = fixture_project_with_companions("Gamma");

    arm_project_rename(&mut app, &old_prj, "../Escape");
    crate::settle_support::settle(&mut app, Message::Rename(RenameMsg::Submit));

    assert!(old_prj.exists(), ".snxprj must remain untouched");
    let dlg = app
        .ui_state
        .rename_dialog
        .as_ref()
        .expect("modal stays open after validation error");
    assert!(dlg.error.is_some(), "modal carries an error message");
}

#[test]
fn f6_project_rename_with_unchanged_stem_is_a_silent_noop() {
    let (mut app, _tmp, prj_path) = fixture_project_with_companions("Delta");

    arm_project_rename(&mut app, &prj_path, "Delta");
    crate::settle_support::settle(&mut app, Message::Rename(RenameMsg::Submit));

    assert!(prj_path.exists(), "file remains at original path");
    assert!(
        app.ui_state.rename_dialog.is_none(),
        "modal closes on noop submit"
    );
}

// ─────────────────────────────────────────────────────────────────
// §3.6 — Remove from Project: Delete vs Exclude file effect
// ─────────────────────────────────────────────────────────────────

#[test]
fn remove_with_delete_choice_unlinks_the_file() {
    let (mut app, tmp, _prj) = fixture_project_with_companions("Echo");
    let target = tmp.path().join("Echo.snxsch");
    assert!(target.exists());

    arm_remove_dialog(&mut app, &target);
    crate::settle_support::settle(
        &mut app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::DeleteFile)),
    );

    assert!(
        !target.exists(),
        "DeleteFile must remove the file from disk"
    );
}

#[test]
fn remove_with_exclude_choice_keeps_the_file_on_disk() {
    let (mut app, tmp, _prj) = fixture_project_with_companions("Foxtrot");
    let target = tmp.path().join("Foxtrot.snxsch");
    assert!(target.exists());

    arm_remove_dialog(&mut app, &target);
    crate::settle_support::settle(
        &mut app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::ExcludeFromProject)),
    );

    assert!(
        target.exists(),
        "ExcludeFromProject must NOT delete the file on disk"
    );
}

/// #139 — a Shared library package lives outside the project root and is
/// referenced by absolute path. Returns its directory (a `.snxlib` package
/// holding one file) and the temp dir that owns it.
fn register_shared_library(app: &mut Signex) -> (TempDir, PathBuf, PathBuf) {
    let shared = TempDir::new().expect("shared tempdir");
    let lib_dir = shared.path().join("Power.snxlib");
    fs::create_dir(&lib_dir).expect("create .snxlib package");
    let inner = lib_dir.join("part.snxsym");
    fs::write(&inner, b"shared-symbol").expect("write shared part");
    app.document_state.projects[0]
        .data
        .libraries
        .push(signex_types::project::LibraryEntry {
            path: lib_dir.clone(),
            kind: signex_types::project::LibraryEntryKind::Shared,
            library_id: None,
            unknown: Default::default(),
        });
    (shared, lib_dir, inner)
}

#[test]
fn remove_delete_choice_refuses_shared_library_outside_project() {
    let (mut app, _tmp, _prj) = fixture_project_with_companions("Golf");
    let (_shared, lib_dir, inner) = register_shared_library(&mut app);

    // Dialog state deliberately WRONG (flag false): the handler guard must
    // hold on its own.
    arm_remove_dialog(&mut app, &lib_dir);
    crate::settle_support::settle(
        &mut app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::DeleteFile)),
    );

    assert!(lib_dir.is_dir(), "shared library must survive DeleteFile");
    assert!(inner.exists(), "shared library contents must survive");
    let notice = app
        .document_view
        .error_notice
        .as_ref()
        .expect("refusal must be surfaced to the user");
    assert_eq!(notice.title.render_en_us(), "Delete Refused");
    // Still excluded from the project's in-memory list.
    assert!(app.document_state.projects[0].data.libraries.is_empty());
}

#[test]
fn remove_delete_choice_refuses_shared_library_file_outside_project() {
    let (mut app, _tmp, _prj) = fixture_project_with_companions("Hotel");
    let shared = TempDir::new().expect("shared tempdir");
    let outside = shared.path().join("Shared.snxlib");
    fs::write(&outside, b"shared-lib-file").expect("write shared lib file");

    arm_remove_dialog(&mut app, &outside);
    crate::settle_support::settle(
        &mut app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::DeleteFile)),
    );

    assert!(outside.exists(), "file outside the project must survive");
    assert!(app.document_view.error_notice.is_some());
}

#[test]
fn remove_delete_choice_still_deletes_project_local_library() {
    let (mut app, tmp, _prj) = fixture_project_with_companions("India");
    let lib_dir = tmp.path().join("Local.snxlib");
    fs::create_dir(&lib_dir).expect("create local package");
    fs::write(lib_dir.join("part.snxsym"), b"local").expect("write part");

    arm_remove_dialog(&mut app, &lib_dir);
    crate::settle_support::settle(
        &mut app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::DeleteFile)),
    );

    assert!(!lib_dir.exists(), "project-local package may be deleted");
    assert!(app.document_view.error_notice.is_none());
}

/// #139 — kind beats path: a Shared library whose package physically sits
/// inside the project folder is still not the project's to delete.
#[test]
fn remove_delete_choice_refuses_shared_library_inside_project_folder() {
    let (mut app, tmp, _prj) = fixture_project_with_companions("Juliet");
    let lib_dir = tmp.path().join("Vendored.snxlib");
    fs::create_dir(&lib_dir).expect("create package");
    let inner = lib_dir.join("part.snxsym");
    fs::write(&inner, b"shared").expect("write part");
    app.document_state.projects[0]
        .data
        .libraries
        .push(signex_types::project::LibraryEntry {
            path: lib_dir.clone(),
            kind: signex_types::project::LibraryEntryKind::Shared,
            library_id: None,
            unknown: Default::default(),
        });

    arm_remove_dialog(&mut app, &lib_dir);
    crate::settle_support::settle(
        &mut app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::DeleteFile)),
    );

    assert!(lib_dir.is_dir(), "Shared library must survive DeleteFile");
    assert!(inner.exists(), "Shared library contents must survive");
    let notice = app
        .document_view
        .error_notice
        .as_ref()
        .expect("refusal must be surfaced");
    assert_eq!(notice.title.render_en_us(), "Delete Refused");
    assert!(app.document_state.projects[0].data.libraries.is_empty());
}

/// Rebuild the cached project tree. The Remove confirm path refreshes it,
/// and a dialog whose target matches nothing prunes nothing.
fn refresh_tree(app: &mut Signex) {
    arm_remove_dialog(app, Path::new("no-such-file.snxsch"));
    crate::settle_support::settle(
        app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::ExcludeFromProject)),
    );
}

/// Tree path of the first node labelled `label`, depth-first.
fn find_tree_path(
    nodes: &[signex_widgets::tree_view::TreeNode],
    label: &str,
    prefix: &mut Vec<usize>,
) -> Option<Vec<usize>> {
    for (i, n) in nodes.iter().enumerate() {
        prefix.push(i);
        if n.label.trim_end_matches("  (missing)") == label {
            return Some(prefix.clone());
        }
        if let Some(found) = find_tree_path(&n.children, label, prefix) {
            return Some(found);
        }
        prefix.pop();
    }
    None
}

fn open_remove_dialog_for_label(app: &mut Signex, label: &str) {
    refresh_tree(app);
    let path = find_tree_path(
        &app.document_view.panel_ctx.project_tree,
        label,
        &mut Vec::new(),
    )
    .unwrap_or_else(|| panic!("tree row {label} must exist"));
    let key = signex_widgets::tree_view::key_of(&app.document_view.panel_ctx.project_tree, &path)
        .expect("row key");
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        ProjectTreeAction::OpenRemoveDialog(key),
    )));
}

#[test]
fn remove_dialog_flags_shared_library_as_outside_project() {
    let (mut app, _tmp, _prj) = fixture_project_with_companions("Kilo");
    let (_shared, _lib_dir, _inner) = register_shared_library(&mut app);

    open_remove_dialog_for_label(&mut app, "Power.snxlib");

    let dialog = app.ui_state.remove_dialog.as_ref().expect("dialog opened");
    assert!(dialog.is_outside_project, "Shared library is outside");
}

/// #139 — the dialog decides by kind too: a Shared library whose package
/// sits inside the project folder must not be offered "Delete file".
#[test]
fn remove_dialog_flags_shared_library_inside_project_folder() {
    let (mut app, tmp, _prj) = fixture_project_with_companions("Mike");
    let lib_dir = tmp.path().join("Vendored.snxlib");
    fs::create_dir(&lib_dir).expect("create package");
    app.document_state.projects[0]
        .data
        .libraries
        .push(signex_types::project::LibraryEntry {
            path: lib_dir.clone(),
            kind: signex_types::project::LibraryEntryKind::Shared,
            library_id: None,
            unknown: Default::default(),
        });

    open_remove_dialog_for_label(&mut app, "Vendored.snxlib");

    let dialog = app.ui_state.remove_dialog.as_ref().expect("dialog opened");
    assert!(dialog.is_outside_project, "Shared kind wins over path");
}

#[test]
fn remove_dialog_does_not_flag_project_local_library() {
    let (mut app, tmp, _prj) = fixture_project_with_companions("Lima");
    let lib_dir = tmp.path().join("Local.snxlib");
    fs::create_dir(&lib_dir).expect("create local package");
    app.document_state.projects[0]
        .data
        .libraries
        .push(signex_types::project::LibraryEntry {
            path: PathBuf::from("Local.snxlib"),
            kind: signex_types::project::LibraryEntryKind::ProjectLocal,
            library_id: None,
            unknown: Default::default(),
        });

    open_remove_dialog_for_label(&mut app, "Local.snxlib");

    let dialog = app.ui_state.remove_dialog.as_ref().expect("dialog opened");
    assert!(!dialog.is_outside_project, "project-local is inside");
}

// ─────────────────────────────────────────────────────────────────
// F10 — Project dirty bit clears + panel_ctx refreshes after save
// ─────────────────────────────────────────────────────────────────

#[test]
fn f10_save_clears_dirty_paths_and_refreshes_panel_ctx() {
    let (mut app, _tmp, prj_path) = fixture_project_with_companions("Golf");

    // Mark the project dirty (matches what `Add Existing` / project
    // metadata mutations would do).
    app.document_state.mark_document_dirty(&prj_path);
    assert!(app.document_state.is_document_dirty(&prj_path));

    crate::settle_support::settle(&mut app, Message::File(FileMsg::Save));

    // Title strip: dirty_paths empty → "(N unsaved)" suffix gone.
    assert!(
        !app.document_state.is_document_dirty(&prj_path),
        "save must remove the project from dirty_paths"
    );

    // Tree row dirty dot: panel_ctx.projects[0].is_dirty must read false
    // after save. Pre-F10 fix, refresh_panel_ctx wasn't called inside
    // save_active_document so the cached snapshot kept is_dirty=true.
    let projects = &app.document_view.panel_ctx.projects;
    assert!(
        !projects.is_empty(),
        "panel_ctx.projects must be populated after save (proves refresh ran)"
    );
    assert!(
        !projects[0].is_dirty,
        "panel_ctx.projects[0].is_dirty must clear after save (F10)"
    );
}

#[test]
fn f10_save_persists_snxprj_as_valid_json() {
    let (mut app, _tmp, prj_path) = fixture_project_with_companions("Hospital");

    // Mutate the in-memory ProjectData — change the variant list,
    // for example — then mark dirty and save.
    {
        let proj = &mut app.document_state.projects[0];
        proj.data.variant_definitions = vec!["Production".into(), "Prototype".into()];
        proj.data.active_variant = Some("Production".into());
    }
    app.document_state.mark_document_dirty(&prj_path);

    crate::settle_support::settle(&mut app, Message::File(FileMsg::Save));

    // Re-parse the file from disk — assert the mutations landed.
    let reloaded = signex_types::project::parse_project(&prj_path).expect("parse");
    assert_eq!(reloaded.name, "Hospital");
    assert_eq!(reloaded.variant_definitions.len(), 2);
    assert_eq!(reloaded.active_variant.as_deref(), Some("Production"));
}

// ─────────────────────────────────────────────────────────────────
// §3.3 — Add Existing dedup: same file twice is silently skipped
// ─────────────────────────────────────────────────────────────────

/// Stand-in for the off-thread worker `AddExistingFilePicked` starts: the
/// files already sit at their final paths, so deliver the completion.
fn add_existing_landed(app: &mut Signex, paths: &[std::path::PathBuf]) {
    let _ = app.update(Message::Project(ProjectMsg::AddExistingFilesCopied {
        project_id: app.document_state.projects[0].id,
        project_dir: std::path::PathBuf::new(),
        results: Ok(paths.iter().cloned().map(Ok).collect()),
    }));
}

#[test]
fn add_existing_same_file_twice_is_silently_skipped() {
    let (mut app, tmp, _prj) = fixture_project_with_companions("India");
    let dir = tmp.path();

    // The fixture wrote India.snxsch but didn't register it on the
    // project's sheets list. Pick it up via Add Existing.
    let new_sheet = dir.join("India.snxsch");
    assert!(new_sheet.exists());

    // First add — succeeds, sheet appears.
    add_existing_landed(&mut app, std::slice::from_ref(&new_sheet));
    assert_eq!(
        app.document_state.projects[0].data.sheets.len(),
        1,
        "first add registers the sheet"
    );

    // Second add — silent no-op, list size unchanged.
    add_existing_landed(&mut app, std::slice::from_ref(&new_sheet));
    assert_eq!(
        app.document_state.projects[0].data.sheets.len(),
        1,
        "second add of same file must NOT duplicate the entry (§3.3)"
    );
}

#[test]
fn add_existing_with_external_path_copies_into_project_dir() {
    let (mut app, tmp, _prj) = fixture_project_with_companions("Juliet");
    let project_dir = tmp.path();

    // External tempdir — separate from the project directory.
    let external = TempDir::new().unwrap();
    let external_sheet = external.path().join("ExternalSheet.snxsch");
    fs::write(&external_sheet, b"external sheet bytes").unwrap();

    // `update` only plans the copy (no IO on the UI thread)...
    let _ = app.update(Message::Project(ProjectMsg::AddExistingFilePicked {
        project_id: app.document_state.projects[0].id,
        paths: Some(vec![external_sheet.clone()]),
    }));
    assert!(!project_dir.join("ExternalSheet.snxsch").exists());

    // ...the worker copies, then the completion registers the sheet.
    let copied = project_dir.join("ExternalSheet.snxsch");
    let landed = Signex::copy_into_project_blocking(external_sheet.clone(), copied.clone())
        .expect("the worker copies the sheet");
    assert_eq!(landed, copied);
    add_existing_landed(&mut app, std::slice::from_ref(&copied));
    assert!(
        copied.exists(),
        "external sheet must be copied into the project dir"
    );
    assert!(
        external_sheet.exists(),
        "external source file must remain in place (copy, not move)"
    );
    assert_eq!(
        app.document_state.projects[0].data.sheets.len(),
        1,
        "copied sheet registers as a project entry"
    );
}

// ─────────────────────────────────────────────────────────────────
// §3.4 — Project rename migrates engine-map / dirty / active state
// ─────────────────────────────────────────────────────────────────

#[test]
fn project_rename_migrates_dirty_paths_to_new_path() {
    let (mut app, tmp, old_prj) = fixture_project_with_companions("Kilo");

    // Project dirty before rename.
    app.document_state.mark_document_dirty(&old_prj);

    arm_project_rename(&mut app, &old_prj, "Lima");
    crate::settle_support::settle(&mut app, Message::Rename(RenameMsg::Submit));

    let new_prj = tmp.path().join("Lima.snxprj");
    assert!(
        !app.document_state.is_document_dirty(&old_prj),
        "old path no longer in dirty_paths"
    );
    assert!(
        app.document_state.is_document_dirty(&new_prj),
        "new path migrated into dirty_paths"
    );
}

// ─────────────────────────────────────────────────────────────────
// §3.2 — Add New ▸ Schematic (post-Save-As-dialog dispatch)
// ─────────────────────────────────────────────────────────────────

#[test]
fn add_new_schematic_writes_blank_snxsch_marks_project_dirty_no_tab_open() {
    let (mut app, tmp, prj_path) = fixture_project_with_companions("Mike");
    let new_sheet = tmp.path().join("FreshSheet.snxsch");
    assert!(!new_sheet.exists());

    let project_id = app.document_state.projects[0].id;
    let _ = app.update(Message::Project(ProjectMsg::AddNewSchematicPicked {
        project_id,
        path: Some(new_sheet.clone()),
        choice: None,
    }));
    assert!(!new_sheet.exists(), "update itself does no IO");

    // The worker writes the sheet; the completion registers it.
    Signex::write_blank_schematic_blocking(&new_sheet).expect("the worker writes the sheet");
    let text = fs::read_to_string(&new_sheet).unwrap();
    signex_types::format::SnxSchematic::parse(&text)
        .expect("the blank sheet must be a valid .snxsch");
    let _ = app.update(Message::Project(ProjectMsg::AddNewSchematicWritten {
        project_id,
        path: new_sheet.clone(),
        result: Ok(signex_app::app::project_entry_disk::EntryPatch::NoProjectFile),
        designators: None,
    }));

    assert!(new_sheet.exists(), "new .snxsch must land on disk");
    assert_eq!(
        app.document_state.projects[0].data.sheets.len(),
        1,
        "new sheet appears in the project's sheets list"
    );
    assert!(
        app.document_state.is_document_dirty(&prj_path),
        "project marked dirty so user knows to Save"
    );

    // §3.2 important UX: NO tab opens automatically. The user clicks
    // the tree entry to open it. Pre-fix the Add New flow would have
    // opened a tab as a side effect.
    assert!(
        app.document_state.tabs.is_empty(),
        "Add New ▸ Schematic must NOT auto-open a tab (§3.2)"
    );
}

#[test]
fn add_new_schematic_cancelled_picker_is_a_clean_noop() {
    let (mut app, _tmp, prj_path) = fixture_project_with_companions("November");

    let _ = app.update(Message::Project(ProjectMsg::AddNewSchematicPicked {
        project_id: app.document_state.projects[0].id,
        path: None, // user cancelled the Save-As dialog
        choice: None,
    }));

    assert!(
        app.document_state.projects[0].data.sheets.is_empty(),
        "cancellation makes no project mutations"
    );
    assert!(
        !app.document_state.is_document_dirty(&prj_path),
        "cancellation does not flip the dirty bit"
    );
    assert!(app.document_state.tabs.is_empty());
}

// §3.5 — Project Options now opens the Project tab: see `project_tab.rs`.

// ─────────────────────────────────────────────────────────────────
// Modal lifecycle (rename / remove): buffer edit + close-without-submit
// ─────────────────────────────────────────────────────────────────

#[test]
fn rename_buffer_changed_updates_modal_buffer() {
    let (mut app, _tmp, prj_path) = fixture_project_with_companions("Papa");
    arm_project_rename(&mut app, &prj_path, "");

    crate::settle_support::settle(
        &mut app,
        Message::Rename(RenameMsg::BufferChanged("PartialName".into())),
    );
    let dlg = app.ui_state.rename_dialog.as_ref().unwrap();
    assert_eq!(dlg.buffer, "PartialName");

    crate::settle_support::settle(
        &mut app,
        Message::Rename(RenameMsg::BufferChanged("LongerName".into())),
    );
    let dlg = app.ui_state.rename_dialog.as_ref().unwrap();
    assert_eq!(dlg.buffer, "LongerName");
}

#[test]
fn close_rename_dialog_dismisses_modal_without_filesystem_changes() {
    let (mut app, _tmp, prj_path) = fixture_project_with_companions("Quebec");
    arm_project_rename(&mut app, &prj_path, "WouldBeRenamed");

    crate::settle_support::settle(&mut app, Message::Rename(RenameMsg::Close));

    assert!(app.ui_state.rename_dialog.is_none(), "modal closed");
    assert!(
        prj_path.exists(),
        "no rename happened — original still there"
    );
    assert!(
        !prj_path.with_file_name("WouldBeRenamed.snxprj").exists(),
        "no new file created"
    );
}

#[test]
fn close_remove_dialog_dismisses_modal_without_filesystem_changes() {
    let (mut app, tmp, _prj) = fixture_project_with_companions("Romeo");
    let target = tmp.path().join("Romeo.snxsch");
    assert!(target.exists());

    arm_remove_dialog(&mut app, &target);
    crate::settle_support::settle(&mut app, Message::Remove(RemoveMsg::Close));

    assert!(app.ui_state.remove_dialog.is_none(), "modal closed");
    assert!(target.exists(), "no removal happened — file still there");
}

// ─────────────────────────────────────────────────────────────────
// F13 — New Library: register-pending only, materialise on save
// ─────────────────────────────────────────────────────────────────

#[test]
fn f13_register_pending_library_does_not_touch_disk() {
    let tmp = TempDir::new().unwrap();
    let lib_path = tmp.path().join("MyLib.snxlib");

    let (library_id, spec) = signex_app::library::commands::register_pending_library(
        lib_path.clone(),
        false, // enable_git
        false, // use_lfs
    )
    .expect("register pending");

    // F13 load-bearing assertion: nothing on disk yet.
    assert!(!lib_path.exists(), "register must NOT touch disk");
    assert_eq!(spec.lib_path, lib_path);
    assert_eq!(spec.display_name, "MyLib");
    assert!(!spec.enable_git);
    assert!(!spec.use_lfs);
    // A real Uuid v7 was minted (timestamp-prefixed).
    assert_ne!(library_id, uuid::Uuid::nil());
}

#[test]
fn f13_register_pending_rejects_existing_path() {
    let tmp = TempDir::new().unwrap();
    let lib_path = tmp.path().join("Existing.snxlib");
    fs::create_dir_all(&lib_path).unwrap();

    let result =
        signex_app::library::commands::register_pending_library(lib_path.clone(), false, false);
    assert!(result.is_err(), "must reject paths that already exist");
}

#[test]
fn f13_register_pending_rejects_non_snxlib_extension() {
    let tmp = TempDir::new().unwrap();
    let bad_path = tmp.path().join("BadExt.snxsch");

    let result = signex_app::library::commands::register_pending_library(bad_path, false, false);
    assert!(
        result.is_err(),
        "must reject paths whose extension isn't .snxlib"
    );
}

// ─────────────────────────────────────────────────────────────────
// §8.2 — `.snxprj` round-trip (engine-level — adds to the
// `signex-types::project` tests by exercising the multi-project
// `LoadedProject` shape that signex-app actually uses)
// ─────────────────────────────────────────────────────────────────

#[test]
fn loaded_project_data_round_trips_via_write_then_parse() {
    let tmp = TempDir::new().unwrap();
    let path = tmp.path().join("Hotel.snxprj");
    let data = ProjectData {
        document_id: None,
        description: None,
        name: "Hotel".into(),
        dir: tmp.path().to_string_lossy().into_owned(),
        schematic_root: Some("Hotel.snxsch".into()),
        pcb_file: Some("Hotel.snxpcb".into()),
        sheets: Vec::new(),
        variant_definitions: vec!["Production".into(), "Prototype".into()],
        active_variant: Some("Production".into()),
        variant_settings: Default::default(),
        libraries: Vec::new(),
        enable_git: false,
        net_classes: Vec::new(),
        rules: None,
        annotation: None,
        schematic_defaults: Default::default(),
        project_defaults: Default::default(),
        agent_journal: Default::default(),
        schematic_design: Default::default(),
        fab_outputs: None,
        router_tool_diameter: None,
        bom_alternates: Vec::new(),
        layout: None,
        extensions: Default::default(),
        lib_symbols: Default::default(),
        requirements: Default::default(),
        parameters: Default::default(),
        unknown: Default::default(),
    };

    signex_types::project::write_project(&path, &data).expect("write");
    let loaded = signex_types::project::parse_project(&path).expect("parse");

    assert_eq!(loaded.name, "Hotel");
    assert_eq!(loaded.schematic_root.as_deref(), Some("Hotel.snxsch"));
    assert_eq!(loaded.pcb_file.as_deref(), Some("Hotel.snxpcb"));
    assert_eq!(loaded.variant_definitions.len(), 2);
    assert_eq!(loaded.active_variant.as_deref(), Some("Production"));
}

// ─────────────────────────────────────────────────────────────────
// v0.23 — async git commit pipeline
// ─────────────────────────────────────────────────────────────────

#[test]
fn project_git_commit_done_clears_inflight_entry() {
    // The async pipeline tracks (project_root, rel_path) pairs in
    // `inflight_git_commits` while the commit runs in the
    // background. `Message::Project(ProjectMsg::GitCommitDone)` must
    // remove the pair regardless of success/failure so the "Saving…" pill
    // clears.
    let (mut app, _tmp, prj_path) = fixture_project_with_companions("Foxtrot");
    let project_root = prj_path.parent().unwrap().to_path_buf();
    let rel_path = PathBuf::from("Foxtrot.snxsch");
    let key = (project_root.clone(), rel_path.clone());
    app.document_state.inflight_git_commits.insert(key.clone());
    assert!(app.document_state.inflight_git_commits.contains(&key));

    // Success path.
    let _ = app.update(Message::Project(ProjectMsg::GitCommitDone {
        project_root: project_root.clone(),
        rel_path: rel_path.clone(),
        result: Ok(Some("deadbeef".to_string())),
    }));
    assert!(
        !app.document_state.inflight_git_commits.contains(&key),
        "inflight entry must be cleared on success"
    );

    // Unchanged save (no commit made, #149) also clears.
    app.document_state.inflight_git_commits.insert(key.clone());
    let _ = app.update(Message::Project(ProjectMsg::GitCommitDone {
        project_root: project_root.clone(),
        rel_path: rel_path.clone(),
        result: Ok(None),
    }));
    assert!(
        !app.document_state.inflight_git_commits.contains(&key),
        "inflight entry must be cleared on an unchanged save"
    );

    // Failure path also clears (data is on disk regardless of git).
    app.document_state.inflight_git_commits.insert(key.clone());
    let _ = app.update(Message::Project(ProjectMsg::GitCommitDone {
        project_root: project_root.clone(),
        rel_path: rel_path.clone(),
        result: Err(signex_app::app::GitCommitFailure::Failed(
            "commit_path: …".to_string(),
        )),
    }));
    assert!(
        !app.document_state.inflight_git_commits.contains(&key),
        "inflight entry must be cleared on failure too"
    );
}

#[test]
fn commit_save_to_project_git_skips_when_enable_git_off() {
    // The save-handler should silently skip the queue + inflight
    // mutation when the owning project hasn't opted into git.
    // Otherwise every save would burn an entry the dispatcher
    // would later have to clear.
    let (mut app, _tmp, prj_path) = fixture_project_with_companions("Golf");
    let project_root = prj_path.parent().unwrap().to_path_buf();
    let sch_path = project_root.join("Golf.snxsch");
    assert!(!app.document_state.projects[0].data.enable_git);

    app.commit_save_to_project_git(&sch_path, "Save Golf.snxsch");
    assert!(app.document_state.pending_git_commits.is_empty());
    assert!(app.document_state.inflight_git_commits.is_empty());
}

#[test]
fn commit_save_to_project_git_enqueues_when_enable_git_on() {
    // With enable_git on, save handler pushes a PendingGitCommit
    // and adds (project_root, rel_path) to the inflight set so the
    // status bar's "Saving…" pill renders immediately.
    let (mut app, _tmp, prj_path) = fixture_project_with_companions("Hotel2");
    app.document_state.projects[0].data.enable_git = true;
    let project_root = prj_path.parent().unwrap().to_path_buf();
    let sch_path = project_root.join("Hotel2.snxsch");

    app.commit_save_to_project_git(&sch_path, "Save Hotel2.snxsch");
    assert_eq!(app.document_state.pending_git_commits.len(), 1);
    assert_eq!(app.document_state.inflight_git_commits.len(), 1);

    // Idempotent: a second enqueue for the same (root, rel) while
    // the first is still inflight is a silent no-op.
    app.commit_save_to_project_git(&sch_path, "Save Hotel2.snxsch (retry)");
    assert_eq!(
        app.document_state.pending_git_commits.len(),
        1,
        "duplicate enqueue must be ignored while inflight"
    );
}

// ─────────────────────────────────────────────────────────────────
// App-exit unsaved-changes guard (issue #95)
//
// Chrome ✕, File ▸ Exit and OS close (Alt+F4) all funnel through
// Message::Window(WindowMsg::CloseMainWindow) / Message::Window(WindowMsg::WindowCloseRequested). With
// unsaved edits present the app must open the confirm modal instead
// of exiting; without them it may close. Save All must never lose a
// file it cannot save — it keeps the app open and reports it.
// ─────────────────────────────────────────────────────────────────

#[test]
fn app_exit_with_no_dirty_paths_does_not_open_confirm_modal() {
    let (mut app, _t) = Signex::new();
    assert!(!app.document_state.has_dirty_documents());

    // Clean workspace: exit request must not raise the guard modal.
    let _ = app.update(Message::Window(WindowMsg::CloseMainWindow));
    assert!(
        app.ui_state.app_quit_confirm.is_none(),
        "a clean workspace must exit without the unsaved-changes modal"
    );
}

#[test]
fn app_exit_with_dirty_paths_opens_confirm_modal_instead_of_exiting() {
    let (mut app, _t) = Signex::new();
    let dirty = PathBuf::from("/tmp/does-not-matter/board.snxsch");
    app.document_state.mark_document_dirty(&dirty);

    let _ = app.update(Message::Window(WindowMsg::CloseMainWindow));

    let modal = app
        .ui_state
        .app_quit_confirm
        .as_ref()
        .expect("dirty workspace must open the app-quit confirm modal");
    assert!(
        modal.dirty_paths.contains(&dirty),
        "the modal must list the dirty file the user is about to lose"
    );
    // Data-loss guard: the dirty entry must still be present — nothing
    // was discarded by merely asking to exit.
    assert!(app.document_state.is_document_dirty(&dirty));
}

/// Every window opens with `exit_on_close_request: false`, so an OS close of
/// the main window arrives as `WindowCloseRequested` and must hit the guard.
#[test]
fn os_close_of_the_main_window_with_dirty_paths_asks_before_quitting() {
    let (mut app, _t) = Signex::new();
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    let dirty = PathBuf::from("/tmp/does-not-matter/board.snxsch");
    app.document_state.mark_document_dirty(&dirty);

    let task = app.update(Message::Window(WindowMsg::WindowCloseRequested(main)));

    let modal = app
        .ui_state
        .app_quit_confirm
        .as_ref()
        .expect("an OS close with unsaved edits must open the quit confirm modal");
    assert!(modal.dirty_paths.contains(&dirty));
    assert!(app.document_state.is_document_dirty(&dirty));
    assert_eq!(
        task.units(),
        0,
        "the window must not be closed or the app exited behind the modal"
    );
}

#[test]
fn os_close_of_the_main_window_with_no_dirty_paths_closes_it() {
    let (mut app, _t) = Signex::new();
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    assert!(!app.document_state.has_dirty_documents());

    let task = app.update(Message::Window(WindowMsg::WindowCloseRequested(main)));

    assert!(app.ui_state.app_quit_confirm.is_none());
    assert!(task.units() > 0, "a clean workspace proceeds to close");
}

#[test]
fn app_exit_confirm_cancel_dismisses_modal_and_keeps_dirty_state() {
    let (mut app, _t) = Signex::new();
    let dirty = PathBuf::from("/tmp/does-not-matter/board.snxsch");
    app.document_state.mark_document_dirty(&dirty);
    let _ = app.update(Message::Window(WindowMsg::CloseMainWindow));
    assert!(app.ui_state.app_quit_confirm.is_some());

    let _ = app.update(Message::Project(ProjectMsg::AppQuitConfirm(
        ProjectCloseChoice::Cancel,
    )));
    assert!(
        app.ui_state.app_quit_confirm.is_none(),
        "Cancel must dismiss the modal"
    );
    assert!(
        app.document_state.is_document_dirty(&dirty),
        "Cancel must not touch the dirty state"
    );
}

#[test]
fn app_exit_confirm_discard_all_clears_modal() {
    let (mut app, _t) = Signex::new();
    app.document_state
        .mark_document_dirty(&PathBuf::from("/tmp/does-not-matter/board.snxsch"));
    let _ = app.update(Message::Window(WindowMsg::CloseMainWindow));
    assert!(app.ui_state.app_quit_confirm.is_some());

    // Discard All resolves the modal (and returns the exit task).
    let _ = app.update(Message::Project(ProjectMsg::AppQuitConfirm(
        ProjectCloseChoice::DiscardAll,
    )));
    assert!(
        app.ui_state.app_quit_confirm.is_none(),
        "Discard All must resolve the modal"
    );
}

#[test]
fn app_exit_save_all_never_loses_an_unsaveable_file() {
    // A dirty path with no live engine (e.g. a .snxprj or primitive
    // draft) cannot be saved through the engine path. Save All must
    // NOT exit and lose it — it keeps the app open and surfaces it.
    let (mut app, _t) = Signex::new();
    let dirty = PathBuf::from("/tmp/does-not-matter/proj.snxprj");
    app.document_state.mark_document_dirty(&dirty);
    let _ = app.update(Message::Window(WindowMsg::CloseMainWindow));
    assert!(app.ui_state.app_quit_confirm.is_some());

    crate::settle_support::settle(
        &mut app,
        Message::Project(ProjectMsg::AppQuitConfirm(ProjectCloseChoice::SaveAll)),
    );

    // Modal resolved, but the unsaveable file is reported and retained.
    assert!(app.ui_state.app_quit_confirm.is_none());
    assert!(
        app.document_view.error_notice.is_some(),
        "Save All must report files it could not save"
    );
    assert!(
        app.document_state.is_document_dirty(&dirty),
        "an unsaveable dirty file must be kept, never silently dropped"
    );
}

// ─────────────────────────────────────────────────────────────────
// New Project must not truncate an existing .snxprj (issue #104)
// ─────────────────────────────────────────────────────────────────

#[test]
fn new_project_beside_a_loose_non_empty_snxprj_leaves_it_intact() {
    // File ▸ New Project pointing at an existing, non-empty .snxprj used
    // to write an empty marker over it, destroying the project. Since
    // #1205 the new project gets its own `<stem>/` folder (a loose
    // `.snxprj` does not make its folder a project), so the existing file
    // stays byte-for-byte intact.
    let (mut app, _tmp, prj_path) = fixture_project_with_companions("Board");
    let before = std::fs::read(&prj_path).expect("read .snxprj");
    assert!(!before.is_empty(), "fixture .snxprj should be non-empty");

    crate::settle_support::settle(
        &mut app,
        Message::File(FileMsg::NewProject(Some(prj_path.clone()))),
    );

    let after = std::fs::read(&prj_path).expect("read .snxprj after");
    assert_eq!(
        after, before,
        "New Project must not overwrite an existing .snxprj"
    );
    assert!(
        prj_path
            .parent()
            .unwrap()
            .join("Board")
            .join("Board.snxprj")
            .exists(),
        "the new project lives in its own folder"
    );
}

#[test]
fn new_project_opens_the_project_and_returns_the_open_task() {
    // #693 — File ▸ New Project must open the project it just created
    // and hand the open Task(s) back to the runtime. The project-open
    // Task carries the cold `.snxlib` mount preparations and must be
    // propagated, never dropped; the schematic tab's read+parse Task
    // rides alongside it.
    let tmp = TempDir::new().expect("tempdir");
    let chosen = tmp.path().join("Fresh.snxprj");
    let prj_path = tmp.path().join("Fresh").join("Fresh.snxprj");
    let sch_path = tmp.path().join("Fresh").join("Fresh.snxsch");

    let (mut app, _t) = Signex::new();
    let first = app.update(Message::File(FileMsg::NewProject(Some(chosen))));
    assert!(first.units() >= 1, "the file writes must be a Task");
    assert!(
        !prj_path.exists() && !sch_path.exists(),
        "nothing is written until the task runs"
    );
    // Run the writes, then feed the completion back for the project open.
    let mut messages = Vec::new();
    {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let mut stream = iced_runtime::task::into_stream(first).expect("a task");
        runtime.block_on(async {
            while let Some(action) = futures::StreamExt::next(&mut stream).await {
                if let iced_runtime::Action::Output(m) = action {
                    messages.push(m);
                }
            }
        });
    }
    assert_eq!(messages.len(), 1, "one completion message");
    let task = app.update(messages.pop().unwrap());

    assert!(
        app.document_view.error_notice.is_none(),
        "creating a project in an empty directory must not raise an error notice"
    );
    assert!(prj_path.exists() && sch_path.exists(), "files not created");
    let project = app
        .document_state
        .projects
        .iter()
        .find(|p| p.path == prj_path)
        .expect("the new project must be loaded into the workspace");
    assert_eq!(app.document_state.active_project, Some(project.id));
    // The blank project carries no libraries yet, so its mount Task is
    // empty; the schematic read+parse Task is the one unit that must
    // reach the runtime.
    assert!(
        task.units() >= 1,
        "the schematic open Task must be returned to the runtime"
    );
    assert!(
        app.document_state.pending_opens.contains(&sch_path),
        "the companion schematic must be recorded as opening"
    );
}

// ─────────────────────────────────────────────────────────────────
// Footprint editor gated off for release
//
// The footprint / sketch editor is feature-incomplete and is hidden
// behind `signex_app::feature_flags::FOOTPRINT_EDITOR_ENABLED` for the
// v0.13.0 "Symbol & Library" release. These tests pin the gate at the
// two behavioural funnels every footprint-editor entry routes through:
//
//   * OPEN  — `Message::File(FileMsg::Opened)` → `open_document_path` →
//     `handle_open_primitive` ("snxfpt" arm). A valid `.snxfpt` must
//     NOT push an editable FootprintEditor tab while the flag is off.
//   * The symbol path (`.snxsym`) is the positive control — it MUST
//     still open, proving the gate is footprint-specific, not a
//     blanket primitive-open break.
//
// When the footprint editor is ready, flip the flag to `true` and
// these tests flip with it (the open-blocked assertion is guarded on
// the flag so it documents intent rather than hard-coding "off").
// ─────────────────────────────────────────────────────────────────

/// Write a valid single-footprint `.snxfpt` envelope to `path`.
/// Uses the real `FootprintFile::to_toml_string` so the file parses
/// cleanly — the test then proves the *gate* blocks the open, not a
/// parse failure (which would be a false green).
fn write_valid_snxfpt(path: &Path, name: &str) {
    use signex_library::{Footprint, FootprintFile};
    let file = FootprintFile::from_footprint(Footprint::empty(name));
    let toml = file.to_toml_string().expect("serialise .snxfpt envelope");
    fs::write(path, toml).expect("write .snxfpt");
}

/// Write a valid single-symbol `.snxsym` envelope to `path`.
fn write_valid_snxsym(path: &Path, name: &str) {
    use signex_library::{Symbol, SymbolFile};
    let file = SymbolFile::from_symbol(Symbol::empty(name));
    let toml = file.to_toml_string().expect("serialise .snxsym envelope");
    fs::write(path, toml).expect("write .snxsym");
}

#[test]
fn opening_snxfpt_does_not_create_editable_tab_when_gated() {
    use signex_app::app::TabKind;
    let tmp = TempDir::new().expect("tempdir");
    let fpt = tmp.path().join("gated.snxfpt");
    write_valid_snxfpt(&fpt, "GATED");
    let (mut app, _t) = Signex::new();
    crate::settle_support::settle(&mut app, Message::File(FileMsg::Opened(Some(fpt.clone()))));
    let opened_footprint_tab = app
        .document_state
        .tabs
        .iter()
        .any(|t| matches!(t.kind, TabKind::FootprintEditor(_)));
    if signex_app::feature_flags::FOOTPRINT_EDITOR_ENABLED {
        assert!(
            opened_footprint_tab,
            "flag is ON — a valid .snxfpt should open a FootprintEditor tab"
        );
    } else {
        assert!(
            !opened_footprint_tab,
            "flag is OFF — opening a .snxfpt must not create a FootprintEditor tab"
        );
        assert!(
            !app.document_state.footprint_editors.contains_key(&fpt),
            "flag is OFF — no FootprintEditorState should be registered for the path"
        );
    }
}

#[test]
fn opening_snxsym_still_creates_editable_tab() {
    use signex_app::app::TabKind;
    let tmp = TempDir::new().expect("tempdir");
    let sym = tmp.path().join("control.snxsym");
    write_valid_snxsym(&sym, "CONTROL");
    let (mut app, _t) = Signex::new();
    crate::settle_support::settle(&mut app, Message::File(FileMsg::Opened(Some(sym.clone()))));
    // Positive control: the symbol editor is the headline feature of
    // v0.13.0 and must open regardless of the footprint gate.
    assert!(
        app.document_state
            .tabs
            .iter()
            .any(|t| matches!(t.kind, TabKind::SymbolEditor(_))),
        "a valid .snxsym must open a SymbolEditor tab (footprint gate must not affect symbols)"
    );
    assert!(
        app.document_state.symbol_editors.contains_key(&sym),
        "a SymbolDocument should be registered for the opened .snxsym path"
    );
}

// ─────────────────────────────────────────────────────────────────
// #532 — a failed primitive open must say so.
//
// Every failure leg of `handle_open_primitive` used to be a
// `tracing::warn!` and a bare return. The user double-clicked a corrupt
// `.snxsym` and nothing happened: no tab, no card, indistinguishable
// from a mis-click. The warning reached the Messages panel, but that is
// a panel you have to already suspect something to open.
// ─────────────────────────────────────────────────────────────────

#[test]
fn a_corrupt_snxsym_raises_the_error_card_naming_the_file() {
    let tmp = TempDir::new().expect("tempdir");
    let sym = tmp.path().join("corrupt.snxsym");
    fs::write(&sym, b"this is not a symbol envelope\x00\xff").expect("write corrupt .snxsym");
    let (mut app, _t) = Signex::new();

    crate::settle_support::settle(&mut app, Message::File(FileMsg::Opened(Some(sym.clone()))));

    let notice = app
        .document_view
        .error_notice
        .as_ref()
        .expect("a corrupt .snxsym must raise the error card, not fail silently");
    assert_eq!(
        notice.title.render_en_us(),
        "Open Failed",
        "the shared card must name the operation that failed — it read \"Export Failed\" for \
         every caller until #532"
    );
    assert!(
        notice.detail.render_en_us().contains("corrupt.snxsym"),
        "the card must name the file the user tried to open, got: {}",
        notice.detail.render_en_us()
    );
    assert!(
        !app.document_state.tabs.iter().any(|t| t.path == sym),
        "a file that would not parse must not leave a tab behind"
    );
}

#[test]
fn a_valid_snxsym_leaves_the_error_card_clear() {
    // Negative control: without this the test above passes just as well
    // against an implementation that raises the card on every open.
    let tmp = TempDir::new().expect("tempdir");
    let sym = tmp.path().join("fine.snxsym");
    write_valid_snxsym(&sym, "FINE");
    let (mut app, _t) = Signex::new();

    crate::settle_support::settle(&mut app, Message::File(FileMsg::Opened(Some(sym))));

    assert!(
        app.document_view.error_notice.is_none(),
        "a successful open must not raise the error card"
    );
}

#[test]
fn dismissing_the_card_clears_it() {
    use signex_app::app::contracts::OverlayMsg;
    let tmp = TempDir::new().expect("tempdir");
    let sym = tmp.path().join("corrupt.snxsym");
    fs::write(&sym, b"not a symbol envelope").expect("write corrupt .snxsym");
    let (mut app, _t) = Signex::new();
    crate::settle_support::settle(&mut app, Message::File(FileMsg::Opened(Some(sym))));
    assert!(
        app.document_view.error_notice.is_some(),
        "card should be up"
    );

    // The dismiss moved off `ExportMsg` in #532 — an open failure
    // acknowledged by a message called `Export` was the same naming
    // drift that put "Export Failed" over a failed project close.
    let _ = app.update(Message::Overlay(OverlayMsg::DismissErrorNotice));

    assert!(
        app.document_view.error_notice.is_none(),
        "OverlayMsg::DismissErrorNotice must clear the card"
    );
}

/// A schematic engine with one plain `Symbol` (cuttable) and one
/// `ChildSheet` (not cuttable — Copy drops it) already loaded and
/// made active, so `EditMsg::Cut` routes to
/// `handle_selection_cut_requested` against real engine state.
/// Returns the app plus both element UUIDs.
fn fixture_schematic_with_symbol_and_child_sheet()
-> (signex_app::app::Signex, uuid::Uuid, uuid::Uuid) {
    use signex_types::schematic::{ChildSheet, FillType, Point, SchematicSheet, Symbol};
    use std::collections::HashMap;

    let symbol_uuid = uuid::Uuid::now_v7();
    let sheet_uuid = uuid::Uuid::now_v7();

    let sheet = SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        symbols: vec![Symbol {
            unknown_columns: Default::default(),
            unknown: Default::default(),
            uuid: symbol_uuid,
            lib_id: "Device:R".to_string(),
            body_ref: String::new(),
            reference: "R1".to_string(),
            value: "10k".to_string(),
            footprint: String::new(),
            datasheet: String::new(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            mirror_x: false,
            mirror_y: false,
            unit: 1,
            body_style: Default::default(),
            is_power: false,
            ref_text: None,
            val_text: None,
            field_texts: Vec::new(),
            fields_autoplaced: false,
            fields_user_placed: false,
            dnp: false,
            in_bom: true,
            on_board: true,
            exclude_from_sim: false,
            locked: false,
            net_tie: false,
            fields: HashMap::new(),
            custom_properties: Vec::new(),
            pin_uuids: HashMap::new(),
            instances: Vec::new(),
            library_id: None,
            row_id: None,
            library_version: String::new(),
            library_stamp: None,
        }],
        child_sheets: vec![ChildSheet {
            uuid: sheet_uuid,
            name: "Power".to_string(),
            filename: "power.snxsch".to_string(),
            position: Point::new(20.0, 20.0),
            size: (30.0, 30.0),
            stroke_width: 0.12,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: Vec::new(),
            instances: Vec::new(),
            library_sheet: None,
        }],
        ..Default::default()
    };

    let path = PathBuf::from("cut-gating.snxsch");
    let engine = signex_engine::Engine::new(sheet).expect("engine");
    let (mut app, _initial_task) = Signex::new();
    app.document_state.engines.insert(path.clone(), engine);
    app.document_state.active_path = Some(path.clone());
    // A `TabInfo` at `active_tab` whose path matches, so the fixture is a
    // real open sheet for `finish_schematic_mutation` (the tail of every
    // engine-command apply, including Delete inside Cut).
    app.document_state.tabs.push(signex_app::app::TabInfo {
        title: "cut-gating".to_string(),
        path: path.clone(),
        project_id: None,
        kind: signex_app::app::TabKind::Schematic,
    });
    app.document_state.active_tab = 0;

    (app, symbol_uuid, sheet_uuid)
}

#[test]
fn cut_leaves_non_cuttable_child_sheet_in_place_and_selected() {
    use signex_types::schematic::{SelectedItem, SelectedKind};

    let (mut app, symbol_uuid, sheet_uuid) = fixture_schematic_with_symbol_and_child_sheet();

    app.interaction_state.active_canvas_mut().selected = vec![
        SelectedItem::new(symbol_uuid, SelectedKind::Symbol),
        SelectedItem::new(sheet_uuid, SelectedKind::ChildSheet),
    ];

    let _ = app.update(Message::Edit(EditMsg::Cut));

    let doc = app
        .document_state
        .active_engine()
        .expect("engine still loaded")
        .document();

    // The Symbol was cut: gone from the document, landed on the clipboard.
    assert!(
        doc.symbols.is_empty(),
        "Cut must remove the cuttable Symbol from the engine document"
    );
    let clipboard = app
        .interaction_state
        .clipboard
        .as_ref()
        .expect("Cut must populate the clipboard");
    assert_eq!(
        clipboard.payload.fragment().symbols.len(),
        1,
        "Cut must populate the clipboard with the cuttable Symbol"
    );
    assert_eq!(clipboard.payload.fragment().symbols[0].uuid, symbol_uuid);

    // The ChildSheet is not cuttable: still in the document, still selected.
    assert_eq!(
        doc.child_sheets.len(),
        1,
        "Cut must leave the non-cuttable ChildSheet in the document"
    );
    assert_eq!(doc.child_sheets[0].uuid, sheet_uuid);
    assert_eq!(
        app.interaction_state.active_canvas().selected,
        vec![SelectedItem::new(sheet_uuid, SelectedKind::ChildSheet)],
        "the ChildSheet must remain selected after Cut"
    );
}

#[test]
fn save_all_writes_dirty_snxprj_and_clears_dirty_marker() {
    let (mut app, _tmp, prj_path) = fixture_project_with_companions("SaveAllProj");

    app.document_state.mark_document_dirty(&prj_path);
    assert!(app.document_state.is_document_dirty(&prj_path));

    // Raise the app-quit confirm modal (dirty workspace).
    let _ = app.update(Message::Window(WindowMsg::CloseMainWindow));
    assert!(
        app.ui_state.app_quit_confirm.is_some(),
        "a dirty workspace must open the app-quit confirm modal"
    );

    // Resolve it with Save All.
    crate::settle_support::settle(
        &mut app,
        Message::Project(ProjectMsg::AppQuitConfirm(ProjectCloseChoice::SaveAll)),
    );

    assert!(
        app.ui_state.app_quit_confirm.is_none(),
        "Save All must resolve the modal"
    );
    assert!(
        app.document_view.error_notice.is_none(),
        "the real project's .snxprj is saveable — Save All must not report a failure"
    );
    assert!(
        !app.document_state.is_document_dirty(&prj_path),
        "Save All must clear the dirty marker once the .snxprj is written"
    );

    // The file on disk must exist, be non-empty, and round-trip.
    let bytes = fs::read(&prj_path).expect("save_project_at_path must write the .snxprj");
    assert!(!bytes.is_empty(), "saved .snxprj must not be empty");
    let reloaded = signex_types::project::parse_project(&prj_path)
        .expect("saved .snxprj must parse back as valid project JSON");
    assert_eq!(reloaded.name, "SaveAllProj");
}

// ─────────────────────────────────────────────────────────────────
// #855 — dialogs resolve their project by id; no duplicate pending libs
// ─────────────────────────────────────────────────────────────────

/// A second loaded project in its own tempdir, inserted at `index`.
fn insert_other_project(app: &mut Signex, index: usize) -> (TempDir, PathBuf) {
    let tmp = TempDir::new().expect("tempdir");
    let prj = tmp.path().join("Other.snxprj");
    fs::write(&prj, b"{}").expect("write .snxprj");
    let id = app.document_state.mint_project_id();
    app.document_state.projects.insert(
        index,
        LoadedProject {
            id,
            path: prj.clone(),
            data: ProjectData {
                document_id: None,
                description: None,
                name: "Other".to_string(),
                dir: tmp.path().to_string_lossy().into_owned(),
                schematic_root: None,
                pcb_file: None,
                sheets: Vec::new(),
                variant_definitions: Vec::new(),
                active_variant: None,
                variant_settings: Default::default(),
                libraries: Vec::new(),
                enable_git: false,
                net_classes: Vec::new(),
                rules: None,
                annotation: None,
                schematic_defaults: Default::default(),
                project_defaults: Default::default(),
                agent_journal: Default::default(),
                schematic_design: Default::default(),
                fab_outputs: None,
                router_tool_diameter: None,
                bom_alternates: Vec::new(),
                layout: None,
                extensions: Default::default(),
                lib_symbols: Default::default(),
                requirements: Default::default(),
                parameters: Default::default(),
                unknown: Default::default(),
            },
            pending_libraries: std::collections::HashMap::new(),
            case_fold: Default::default(),
            case_probed: false,
            case_decided: false,
        },
    );
    (tmp, prj)
}

/// A project opened ahead of the dialog's own project shifts every index.
/// The rename must still land on the project the dialog was opened for.
#[test]
fn rename_dialog_follows_its_project_when_another_is_opened_before_it() {
    let (mut app, tmp, old_prj) = fixture_project_with_companions("Mine");
    let mine = app.document_state.projects[0].id;
    // Opened through the real tree action, so the id capture is exercised.
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        ProjectTreeAction::OpenProjectRenameDialog(vec![
            app.document_state.projects[0].id.to_string(),
        ]),
    )));
    let dialog = app.ui_state.rename_dialog.as_mut().expect("dialog opened");
    assert_eq!(dialog.project_id, Some(mine));
    dialog.buffer = "Renamed".to_string();
    let (_other_tmp, other_prj) = insert_other_project(&mut app, 0);

    crate::settle_support::settle(&mut app, Message::Rename(RenameMsg::Submit));

    assert!(tmp.path().join("Renamed.snxprj").exists());
    assert!(
        !old_prj.exists(),
        "the dialog's own project file was renamed"
    );
    assert!(other_prj.exists(), "the other project must be untouched");
    assert_eq!(app.document_state.projects[0].path, other_prj);
    assert_eq!(app.document_state.projects[1].data.name, "Renamed");
}

fn add_sheet_entry(app: &mut Signex, project: usize, filename: &str) {
    app.document_state.projects[project]
        .data
        .sheets
        .push(SheetEntry {
            name: filename.trim_end_matches(".snxsch").into(),
            filename: filename.into(),
            symbols_count: 0,
            wires_count: 0,
            labels_count: 0,
            unknown: Default::default(),
        });
}

fn has_sheet(app: &Signex, project: usize, filename: &str) -> bool {
    app.document_state.projects[project]
        .data
        .sheets
        .iter()
        .any(|s| s.filename == filename)
}

/// The harm #855 prevents is in-memory: a stale `tree_path[0]` made Remove
/// prune a same-named sheet from the wrong project and mark that project
/// dirty, so its next save dropped a sheet the user never touched. Here a
/// project is opened ahead of the dialog's own while it is open.
#[test]
fn remove_dialog_follows_its_project_when_another_is_opened_before_it() {
    let (mut app, _tmp, _prj) = fixture_project_with_companions("Mine");
    add_sheet_entry(&mut app, 0, "Shared.snxsch");
    open_remove_dialog_for_label(&mut app, "Shared.snxsch");
    let (_other_tmp, other_prj) = insert_other_project(&mut app, 0);
    add_sheet_entry(&mut app, 0, "Shared.snxsch");

    crate::settle_support::settle(
        &mut app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::ExcludeFromProject)),
    );

    assert!(has_sheet(&app, 0, "Shared.snxsch"), "Other keeps its sheet");
    assert!(!app.document_state.is_document_dirty(&other_prj));
    assert!(
        !has_sheet(&app, 1, "Shared.snxsch"),
        "Mine's sheet is removed"
    );
}

/// Closing the dialog's project while it is open cancels the Remove instead
/// of applying it to whichever project now sits at that index.
#[test]
fn remove_dialog_is_cancelled_when_its_project_was_closed() {
    let (mut app, _tmp, _prj) = fixture_project_with_companions("Mine");
    add_sheet_entry(&mut app, 0, "Shared.snxsch");
    open_remove_dialog_for_label(&mut app, "Shared.snxsch");
    let (_other_tmp, other_prj) = insert_other_project(&mut app, 1);
    add_sheet_entry(&mut app, 1, "Shared.snxsch");
    app.document_state.projects.remove(0);

    crate::settle_support::settle(
        &mut app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::ExcludeFromProject)),
    );

    assert!(has_sheet(&app, 0, "Shared.snxsch"), "Other keeps its sheet");
    assert!(!app.document_state.is_document_dirty(&other_prj));
    assert!(app.ui_state.remove_dialog.is_none());
}

/// Registering the same pending library path twice keeps one entry, so two
/// tree rows can never share a key.
#[test]
fn a_pending_library_path_is_registered_only_once() {
    use signex_app::library::messages::LibraryMessage;
    let (mut app, tmp, prj) = fixture_project_with_companions("Mine");
    let lib = tmp.path().join("Parts.snxlib");
    for _ in 0..2 {
        let _ = app.update(Message::Library(LibraryMessage::CreateLibraryAtPath {
            project_path: prj.clone(),
            lib_path: lib.clone(),
        }));
        let _ = app.update(Message::Library(
            LibraryMessage::LibraryCreateOptionsConfirm,
        ));
    }
    assert_eq!(app.document_state.projects[0].pending_libraries.len(), 1);
}

#[test]
fn new_project_write_failure_reaches_the_user_after_the_task_runs() {
    // The project's parent "directory" is a regular file, so the off-thread
    // create_dir_all fails; the failure must surface, not vanish.
    let tmp = TempDir::new().expect("tempdir");
    let blocker = tmp.path().join("blocker");
    fs::write(&blocker, b"x").expect("write blocker");
    let prj_path = blocker.join("Fresh.snxprj");

    let (mut app, _t) = Signex::new();
    crate::settle_support::settle(
        &mut app,
        Message::File(FileMsg::NewProject(Some(prj_path.clone()))),
    );

    let notice = app
        .document_view
        .error_notice
        .as_ref()
        .expect("a failed create must be reported");
    assert!(
        notice
            .detail
            .render_en_us()
            .contains("Failed to create new project"),
        "{notice:?}"
    );
    assert!(
        app.document_state
            .projects
            .iter()
            .all(|p| p.path != prj_path)
    );
}

#[test]
fn second_new_project_for_the_same_path_while_pending_is_ignored() {
    let tmp = TempDir::new().expect("tempdir");
    let prj_path = tmp.path().join("Twice.snxprj");

    let (mut app, _t) = Signex::new();
    let first = app.update(Message::File(FileMsg::NewProject(Some(prj_path.clone()))));
    let second = app.update(Message::File(FileMsg::NewProject(Some(prj_path.clone()))));
    assert!(first.units() >= 1, "first dispatch spawns the worker");
    assert!(app.document_state.pending_opens.contains(&prj_path));
    assert_eq!(
        second.units(),
        0,
        "second dispatch is ignored while pending"
    );

    crate::settle_support::settle_task(&mut app, first);
    assert!(!app.document_state.pending_opens.contains(&prj_path));
}

#[test]
fn failed_new_project_clears_pending_and_a_retry_starts_a_worker() {
    let tmp = TempDir::new().expect("tempdir");
    let blocker = tmp.path().join("blocker");
    fs::write(&blocker, b"x").expect("write blocker");
    let prj_path = blocker.join("Fresh.snxprj");

    let (mut app, _t) = Signex::new();
    crate::settle_support::settle(
        &mut app,
        Message::File(FileMsg::NewProject(Some(prj_path.clone()))),
    );
    assert!(app.document_view.error_notice.is_some());
    assert!(!app.document_state.pending_opens.contains(&prj_path));

    let retry = app.update(Message::File(FileMsg::NewProject(Some(prj_path))));
    assert!(retry.units() >= 1, "retry must start a worker");
}

#[test]
fn new_project_keeps_an_existing_nonempty_project_byte_identical() {
    let tmp = TempDir::new().expect("tempdir");
    let folder = tmp.path().join("Keep");
    fs::create_dir(&folder).expect("project folder");
    let prj_path = folder.join("Keep.snxprj");
    fs::write(&prj_path, b"precious").expect("write project");

    let (mut app, _t) = Signex::new();
    crate::settle_support::settle(
        &mut app,
        Message::File(FileMsg::NewProject(Some(prj_path.clone()))),
    );

    assert_eq!(fs::read(&prj_path).unwrap(), b"precious");
    let notice = app
        .document_view
        .error_notice
        .as_ref()
        .expect("a refusal must reach the user");
    assert!(
        notice.detail.render_en_us().contains("already exists"),
        "{notice:?}"
    );
}

#[test]
fn new_project_keeps_an_existing_schematic_byte_identical() {
    let tmp = TempDir::new().expect("tempdir");
    let folder = tmp.path().join("Keep");
    fs::create_dir(&folder).expect("project folder");
    let prj_path = tmp.path().join("Keep.snxprj");
    let sch_path = folder.join("Keep.snxsch");
    fs::write(&sch_path, b"my schematic").expect("write schematic");

    let (mut app, _t) = Signex::new();
    crate::settle_support::settle(&mut app, Message::File(FileMsg::NewProject(Some(prj_path))));

    assert_eq!(fs::read(&sch_path).unwrap(), b"my schematic");
}

#[test]
fn project_git_commit_done_reloads_history_of_the_shown_file() {
    // The History panel skipped reloads for an unchanged target, so a
    // save's auto-commit never showed up until a tab switch (#1382).
    let (mut app, _tmp, _prj) = fixture_project_with_companions("Golf");
    let tab_path = _prj.with_extension("snxsch");
    app.document_state.tabs.push(signex_app::app::TabInfo {
        title: "Golf".to_string(),
        path: tab_path.clone(),
        project_id: None,
        kind: signex_app::app::TabKind::Schematic,
    });
    app.document_state.active_tab = 0;
    // Panel already shows the file (as after a settled load).
    app.document_view.history.source_key = Some(tab_path.clone());
    app.document_view.history.active_path = Some(tab_path.clone());
    let before = app.document_view.history.generation;
    let _ = app.update(Message::Project(ProjectMsg::GitCommitDone {
        project_root: tab_path.parent().unwrap().to_path_buf(),
        rel_path: PathBuf::from(tab_path.file_name().unwrap()),
        result: Ok(Some("deadbeef".to_string())),
    }));
    assert_ne!(app.document_view.history.generation, before);
    assert!(app.document_view.history.loading);
}
