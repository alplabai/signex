//! What a project lists, and whether it is then unsaved, after a file it
//! lists was renamed or removed (#2326).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::app::core::pending_library::PendingLibrarySpec;
use crate::app::handlers::menu::export::tests::{app_workspace, open_with, sheet_with_net};
use crate::app::parent_reference_disk::{ParentDisk, ParentDiskOutcomes};
use crate::app::path_ops::{
    DeleteDone, DeleteIo, DeleteRequest, FileRenameDone, FileRenameKind, FileRenameRequest,
    PathOpKind, ReferencePlan, ReferenceRewrite,
};
use crate::app::project_entry_disk::EntryPatch;
use crate::app::{RemoveDialogState, Signex};
use crate::persist::ContentHash;
use crate::test_scope::OwnLines;

/// What the saved project file is said to have become.
fn patched() -> EntryPatch {
    EntryPatch::Patched(Arc::new(b"{}".to_vec()), ContentHash::of(b"before"))
}

/// The project in `dir` listing `top.snxsch` and `power.snxsch`, and its file.
fn project(dir: &Path) -> (Signex, PathBuf) {
    let app = app_workspace(&dir.to_string_lossy(), &["top.snxsch", "power.snxsch"]);
    let file = app.document_state.projects[0].path.clone();
    (app, file)
}

fn listed(app: &Signex) -> Vec<String> {
    let sheets = &app.document_state.projects[0].data.sheets;
    sheets.iter().map(|s| s.filename.clone()).collect()
}

/// The worker renamed `from` to `to` in `dir`, and `patch` says what became
/// of the saved project file.
fn land_rename(app: &mut Signex, dir: &Path, [from, to]: [&str; 2], patch: EntryPatch) {
    let paths = vec![dir.join(from), dir.join(to)];
    let id =
        (app.document_state.pending_path_ops).begin(PathOpKind::Rename, paths, Default::default());
    let _ = app.handle_file_renamed(FileRenameDone {
        request: FileRenameRequest {
            id,
            from: dir.join(from),
            to: dir.join(to),
            new_name: to.to_string(),
            owner: Some(app.document_state.projects[0].id),
            kind: FileRenameKind::Document(ReferencePlan::default()),
            asked_by: app.command_subject(),
        },
        result: Ok(patch),
        parents: Default::default(),
        parent_disk: Default::default(),
    });
}

/// The worker that was to delete `name` in `dir` ended with `io`.
fn land_delete(app: &mut Signex, dir: &Path, name: &str, io: DeleteIo, entry: EntryPatch) {
    let target = dir.join(name);
    let id = (app.document_state.pending_path_ops).begin(
        PathOpKind::Delete,
        vec![target.clone()],
        Default::default(),
    );
    let project = app.document_state.projects[0].id;
    let dialog = RemoveDialogState {
        target_path: target.clone(),
        tree_path: vec![0],
        project_id: Some(project),
        display_name: name.to_string(),
        is_outside_project: false,
        unsaved_prompt: false,
        is_directory_package: false,
        choice: None,
    };
    let request = DeleteRequest {
        id,
        target,
        display_name: name.to_string(),
        fold: Default::default(),
        dialog,
        placing: Vec::new(),
        project,
        asked_by: app.command_subject(),
    };
    let _ = app.handle_path_deleted(DeleteDone { request, io, entry });
}

#[test]
fn a_renamed_sheet_leaves_the_project_unsaved_only_when_its_file_was_not_patched() {
    for (patch, unsaved) in [
        (patched(), false),
        (EntryPatch::NoProjectFile, true),
        (EntryPatch::NotListed, true),
        (EntryPatch::Unreadable("damaged".into()), true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, file) = project(dir.path());

        let names = ["top.snxsch", "main.snxsch"];
        land_rename(&mut app, dir.path(), names, patch.clone());

        assert_eq!(listed(&app), ["main.snxsch", "power.snxsch"], "{patch:?}");
        let root = app.document_state.projects[0].data.schematic_root.clone();
        assert_eq!(root.as_deref(), Some("main.snxsch"), "{patch:?}");
        let dirty = app.document_state.is_document_dirty(&file);
        assert_eq!(dirty, unsaved, "{patch:?}");
    }
}

#[test]
fn a_renamed_file_the_project_does_not_list_leaves_it_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, file) = project(dir.path());

    let names = ["r.snxfpt", "r0402.snxfpt"];
    land_rename(&mut app, dir.path(), names, EntryPatch::NotListed);

    assert_eq!(listed(&app), ["top.snxsch", "power.snxsch"]);
    assert!(!app.document_state.is_document_dirty(&file));
}

/// The sheet's own prefix is not in the patch, so it leaves the project
/// unsaved; the line about the patch tells of earlier edits only.
#[test]
fn a_renamed_sheets_prefix_leaves_a_patched_project_unsaved() {
    const OTHERS: &str = "its other unsaved changes were not written";
    for has_edits in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, file) = project(dir.path());
        let data = &mut app.document_state.projects[0].data;
        data.set_sheet_prefix("power.snxsch", "PWR").unwrap();
        if has_edits {
            app.document_state.mark_document_dirty(&file);
        }
        let lines = OwnLines::begin();

        let names = ["power.snxsch", "supply.snxsch"];
        land_rename(&mut app, dir.path(), names, patched());

        assert_eq!(listed(&app), ["top.snxsch", "supply.snxsch"]);
        let data = &app.document_state.projects[0].data;
        assert_eq!(data.sheet_prefix("supply.snxsch").as_deref(), Some("PWR"));
        assert_eq!(data.sheet_prefix("power.snxsch"), None);
        assert!(app.document_state.is_document_dirty(&file));
        assert!(lines.said("The sheet prefix of"));
        assert_eq!(lines.said(OTHERS), has_edits);
    }
}

#[test]
fn a_deleted_sheet_leaves_the_project_unsaved_only_when_its_file_was_not_patched() {
    for (entry, unsaved) in [
        (patched(), false),
        (EntryPatch::NoProjectFile, true),
        (EntryPatch::NotListed, true),
        (EntryPatch::Unreadable("damaged".into()), true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, file) = project(dir.path());

        let io = DeleteIo::Deleted;
        land_delete(&mut app, dir.path(), "top.snxsch", io, entry.clone());

        assert_eq!(listed(&app), ["power.snxsch"], "{entry:?}");
        assert_eq!(app.document_state.projects[0].data.schematic_root, None);
        let dirty = app.document_state.is_document_dirty(&file);
        assert_eq!(dirty, unsaved, "{entry:?}");
    }
}

#[test]
fn a_deleted_file_the_project_does_not_list_leaves_it_as_it_was() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, file) = project(dir.path());

    let (io, entry) = (DeleteIo::Deleted, EntryPatch::NoProjectFile);
    land_delete(&mut app, dir.path(), "notes.snxsch", io, entry);

    assert_eq!(listed(&app), ["top.snxsch", "power.snxsch"]);
    assert!(!app.document_state.is_document_dirty(&file));
}

#[test]
fn a_removed_library_is_not_created_by_the_next_save() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, file) = project(dir.path());
    let spec = PendingLibrarySpec {
        lib_path: dir.path().join("New.snxlib"),
        enable_git: false,
        use_lfs: false,
        display_name: "New".into(),
    };
    let pending = &mut app.document_state.projects[0].pending_libraries;
    pending.insert(uuid::Uuid::now_v7(), spec);

    let (io, entry) = (DeleteIo::Orphan, EntryPatch::NotListed);
    land_delete(&mut app, dir.path(), "New.snxlib", io, entry);

    let pending = &app.document_state.projects[0].pending_libraries;
    assert!(pending.is_empty());
    assert!(app.document_state.is_document_dirty(&file));
}

/// The file is still there and the project lists it, but its saved file does
/// not any more: a save puts the entry back.
#[test]
fn a_stopped_delete_whose_entry_is_gone_from_disk_leaves_the_project_unsaved() {
    for (io, unsaved) in [
        (DeleteIo::FailedProjectStale("denied".into()), true),
        (DeleteIo::Failed("denied".into()), false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, file) = project(dir.path());

        let entry = EntryPatch::NotListed;
        land_delete(&mut app, dir.path(), "power.snxsch", io, entry);

        assert_eq!(listed(&app), ["top.snxsch", "power.snxsch"]);
        assert_eq!(app.document_state.is_document_dirty(&file), unsaved);
    }
}

fn child_of(app: &Signex, parent: &Path) -> String {
    let sheet = app.document_state.engines[parent].document();
    sheet.child_sheets[0].filename.clone()
}

/// A Save As the saved project follows: an open parent follows in memory, a
/// closed one only when its file was written.
#[test]
fn only_a_closed_parent_that_was_not_written_stays_behind_a_save_as() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = project(dir.path());
    let parent = |name: &str| dir.path().join(name);
    let sheet = sheet_with_net("R1", "N", &["old.snxsch"]);
    open_with(&mut app.document_state, &parent("top.snxsch"), sheet);
    let rewrite = |name: &str| ReferenceRewrite {
        parent: parent(name),
        from: "old.snxsch".to_string(),
        to: "new.snxsch".to_string(),
    };
    let plan = ReferencePlan {
        rewrites: ["top.snxsch", "left.snxsch", "written.snxsch"]
            .map(rewrite)
            .to_vec(),
        unchecked: vec!["b.snxsch".to_string()],
        read_only_parents: Vec::new(),
    };
    let written = ParentDisk::Written(Arc::new(Vec::new()), ContentHash::of(b""));
    let disk = ParentDiskOutcomes::from([(parent("written.snxsch"), written)]);

    let left = app.follow_save_as_parents(&plan, &disk);

    assert_eq!(left.not_rewritten, ["left.snxsch"]);
    assert_eq!(left.unchecked, ["b.snxsch"]);
    assert_eq!(child_of(&app, &parent("top.snxsch")), "new.snxsch");
    assert!(app.document_state.is_document_dirty(&parent("top.snxsch")));
}

/// A Save As the saved project does not follow: only open parents do.
#[test]
fn a_closed_parent_stays_behind_an_unsaved_projects_save_as() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = project(dir.path());
    let (top, old) = (dir.path().join("top.snxsch"), dir.path().join("old.snxsch"));
    let sheet = || sheet_with_net("R1", "N", &["old.snxsch"]);
    let closed = signex_types::format::SnxSchematic::new(sheet());
    let text = closed.write_string().unwrap();
    std::fs::write(dir.path().join("power.snxsch"), text).unwrap();
    open_with(&mut app.document_state, &top, sheet());

    let new = dir.path().join("new.snxsch");
    let left = app.repoint_open_parents_after_save_as(0, &old, &new);

    assert_eq!(left.not_rewritten, ["power.snxsch"]);
    assert_eq!(child_of(&app, &top), "new.snxsch");
    assert!(app.document_state.is_document_dirty(&top));
}

/// The saved copy of a parent the plan did not name was re-pointed: the open
/// sheet still holds what it read, so it differs from its file.
#[test]
fn an_open_parent_re_pointed_only_on_disk_is_unsaved() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = project(dir.path());
    let (open, closed) = (dir.path().join("top.snxsch"), dir.path().join("b.snxsch"));
    open_with(
        &mut app.document_state,
        &open,
        sheet_with_net("R1", "N", &[]),
    );
    let written = ParentDisk::Written(Arc::new(Vec::new()), ContentHash::of(b""));
    let disk =
        ParentDiskOutcomes::from([(open.clone(), written.clone()), (closed.clone(), written)]);

    let plan = ReferencePlan::default();
    let outcome = app.apply_reference_rewrites(&plan, Default::default(), &disk);

    assert!(outcome.is_clean());
    assert!(app.document_state.is_document_dirty(&open));
    assert!(!app.document_state.is_document_dirty(&closed));
}
