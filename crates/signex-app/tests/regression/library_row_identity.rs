//! #731 — a project-tree action on a library row must act on exactly the
//! library that row represents, even when two libraries share a file name.
//!
//! Rows resolve by the library identity they carry, and are refused when the
//! library has left the project.

use signex_app::app::{
    ContextMenuMsg, LibraryRowRef, LoadedProject, Message, ProjectTreeAction, RemoveChoice,
    RemoveMsg, Signex, UiMsg,
};
use signex_types::project::{LibraryEntry, LibraryEntryKind, ProjectData};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// Row paths in the Libraries branch: the project has no sheets, so the
/// branch is the project's only child.
const LOCAL_ROW: [usize; 3] = [0, 0, 0];
const SHARED_ROW: [usize; 3] = [0, 0, 1];
/// Second row of a two-library project (the Shared row in the mixed fixture).
const SECOND_ROW: [usize; 3] = SHARED_ROW;

struct Fixture {
    app: Signex,
    _project_tmp: TempDir,
    _shared_tmp: TempDir,
    local_lib: PathBuf,
    shared_lib: PathBuf,
}

/// An app holding one project whose library list is `libraries`, with the
/// project tree built.
fn app_with_libraries(
    project_path: &Path,
    project_dir: &Path,
    libraries: Vec<LibraryEntry>,
) -> Signex {
    let (mut app, _boot) = Signex::new();
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: project_path.to_path_buf(),
        data: ProjectData {
            document_id: None,
            description: None,
            name: "Board".into(),
            dir: project_dir.to_string_lossy().into_owned(),
            schematic_root: None,
            pcb_file: None,
            sheets: Vec::new(),
            variant_definitions: Vec::new(),
            active_variant: None,
            variant_settings: Default::default(),
            libraries,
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
        pending_libraries: HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);
    // Any message that republishes the panel context builds the tree.
    let _ = app.update(Message::Ui(UiMsg::GridPickerSelect(1.0)));
    app
}

/// A project listing a ProjectLocal and a Shared library that are both named
/// `Power.snxlib`, with the project tree built.
fn two_libraries_one_name() -> Fixture {
    let project_tmp = TempDir::new().expect("project tempdir");
    let shared_tmp = TempDir::new().expect("shared tempdir");
    let local_lib = project_tmp.path().join("Power.snxlib");
    let shared_lib = shared_tmp.path().join("Power.snxlib");
    fs::write(&local_lib, b"local-library").expect("write local library");
    fs::write(&shared_lib, b"shared-library").expect("write shared library");
    let project_path = project_tmp.path().join("Board.snxprj");
    fs::write(&project_path, b"{}").expect("write .snxprj");

    let app = app_with_libraries(
        &project_path,
        project_tmp.path(),
        vec![
            LibraryEntry {
                path: PathBuf::from("Power.snxlib"),
                kind: LibraryEntryKind::ProjectLocal,
                library_id: None,
                unknown: Default::default(),
            },
            LibraryEntry {
                path: shared_lib.clone(),
                kind: LibraryEntryKind::Shared,
                library_id: None,
                unknown: Default::default(),
            },
        ],
    );

    Fixture {
        app,
        _project_tmp: project_tmp,
        _shared_tmp: shared_tmp,
        local_lib,
        shared_lib,
    }
}

fn tree_action(app: &mut Signex, action: ProjectTreeAction) {
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
        action,
    )));
}

/// The key of the tree row at index path `path`.
fn row_key(app: &Signex, path: &[usize]) -> Vec<String> {
    signex_widgets::tree_view::key_of(app.document_view.panel_ctx.project_tree.as_slice(), path)
        .expect("row exists")
}

/// The stable identity a row carries once the context menu is open.
fn row_ref(f: &Fixture, root: &Path) -> LibraryRowRef {
    LibraryRowRef {
        project_id: f.app.document_state.projects[0].id,
        root: root.to_path_buf(),
    }
}

fn library_paths(app: &Signex) -> Vec<PathBuf> {
    let project = &app.document_state.projects[0];
    project
        .data
        .libraries
        .iter()
        .map(|e| project.data.resolve_library_path(e))
        .collect()
}

#[test]
fn remove_dialog_targets_the_clicked_library_row() {
    let mut f = two_libraries_one_name();

    let key = row_key(&f.app, &SHARED_ROW);
    tree_action(&mut f.app, ProjectTreeAction::OpenRemoveDialog(key));

    let dialog = f.app.ui_state.remove_dialog.as_ref().expect("dialog open");
    assert_eq!(dialog.target_path, f.shared_lib);
}

#[test]
fn rename_dialog_targets_the_clicked_library_row() {
    let mut f = two_libraries_one_name();

    let key = row_key(&f.app, &SHARED_ROW);
    tree_action(&mut f.app, ProjectTreeAction::OpenRenameDialog(key));

    let dialog = f.app.ui_state.rename_dialog.as_ref().expect("dialog open");
    assert_eq!(dialog.target_path, f.shared_lib);
}

#[test]
fn delete_on_second_library_row_leaves_the_first_untouched() {
    // Two ProjectLocal libraries with the same file name in different folders.
    let project_tmp = TempDir::new().expect("project tempdir");
    let first_lib = project_tmp.path().join("Power.snxlib");
    let second_lib = project_tmp.path().join("sub").join("Power.snxlib");
    fs::create_dir(project_tmp.path().join("sub")).expect("create sub dir");
    fs::write(&first_lib, b"first-library").expect("write first library");
    fs::write(&second_lib, b"second-library").expect("write second library");
    let project_path = project_tmp.path().join("Board.snxprj");
    fs::write(&project_path, b"{}").expect("write .snxprj");
    let local = |rel: &str| LibraryEntry {
        path: PathBuf::from(rel),
        kind: LibraryEntryKind::ProjectLocal,
        library_id: None,
        unknown: Default::default(),
    };
    let mut app = app_with_libraries(
        &project_path,
        project_tmp.path(),
        vec![local("Power.snxlib"), local("sub/Power.snxlib")],
    );

    let key = row_key(&app, &SECOND_ROW);
    tree_action(&mut app, ProjectTreeAction::OpenRemoveDialog(key));
    // The delete runs on a worker (#859); settle drives its completion.
    crate::settle_support::settle(
        &mut app,
        Message::Remove(RemoveMsg::Confirm(RemoveChoice::DeleteFile)),
    );

    assert_eq!(
        fs::read(&first_lib).expect("the first library must survive"),
        b"first-library"
    );
    assert!(!second_lib.exists(), "the clicked library is deleted");
    assert_eq!(library_paths(&app), vec![first_lib]);
}

#[test]
fn exclude_on_first_library_row_keeps_the_second_entry() {
    let mut f = two_libraries_one_name();

    let key = row_key(&f.app, &LOCAL_ROW);
    tree_action(&mut f.app, ProjectTreeAction::OpenRemoveDialog(key));
    let _ = f.app.update(Message::Remove(RemoveMsg::Confirm(
        RemoveChoice::ExcludeFromProject,
    )));

    assert!(f.local_lib.exists() && f.shared_lib.exists());
    assert_eq!(library_paths(&f.app), vec![f.shared_lib.clone()]);
}

#[test]
fn stale_row_is_refused_and_a_surviving_row_keeps_its_own_library() {
    let mut f = two_libraries_one_name();
    // Entry removed behind the tree's back: the cached rows are now stale.
    f.app.document_state.projects[0].data.libraries.remove(0);

    // The removed library's row no longer resolves: no destructive dialog.
    let key = row_key(&f.app, &LOCAL_ROW);
    tree_action(&mut f.app, ProjectTreeAction::OpenRemoveDialog(key));
    assert!(
        f.app.ui_state.remove_dialog.is_none(),
        "a row whose library left the project must not open a dialog"
    );

    // The surviving row is addressed by identity, so it still targets its
    // own library even though its position shifted.
    let key = row_key(&f.app, &SHARED_ROW);
    tree_action(&mut f.app, ProjectTreeAction::OpenRemoveDialog(key));
    let dialog = f.app.ui_state.remove_dialog.as_ref().expect("dialog open");
    assert_eq!(dialog.target_path, f.shared_lib);
}

fn add_pending_library(f: &mut Fixture) -> PathBuf {
    let pending_path = f._project_tmp.path().join("Pending.snxlib");
    f.app.document_state.projects[0].pending_libraries.insert(
        uuid::Uuid::now_v7(),
        signex_app::library::commands::PendingLibrarySpec {
            lib_path: pending_path.clone(),
            enable_git: false,
            use_lfs: false,
            display_name: "Pending".into(),
        },
    );
    let _ = f.app.update(Message::Ui(UiMsg::GridPickerSelect(1.0)));
    pending_path
}

#[test]
fn version_control_targets_the_clicked_row_with_a_pending_library() {
    let mut f = two_libraries_one_name();
    add_pending_library(&mut f);

    mark_no_git(&mut f.app, f.shared_lib.parent().expect("shared dir"));
    let shared_row = row_ref(&f, &f.shared_lib);
    tree_action(
        &mut f.app,
        ProjectTreeAction::OpenLibraryEnableVersionControl(shared_row),
    );

    let vc = f
        .app
        .ui_state
        .enable_version_control
        .as_ref()
        .expect("dialog open");
    assert_eq!(Some(vc.project_dir.as_path()), f.shared_lib.parent());
}

/// Version control on a library that is only pending (not on disk yet) has
/// nothing to track, so the dialog is refused.
#[test]
fn version_control_refuses_a_pending_library() {
    let mut f = two_libraries_one_name();
    let pending_path = add_pending_library(&mut f);

    mark_no_git(&mut f.app, pending_path.parent().expect("pending dir"));
    let pending_row = row_ref(&f, &pending_path);
    tree_action(
        &mut f.app,
        ProjectTreeAction::OpenLibraryEnableVersionControl(pending_row),
    );
    assert!(f.app.ui_state.enable_version_control.is_none());
}

/// The refusal reads the Model's pending set, not the disk: a pending
/// library whose file happens to exist is still refused.
#[test]
fn version_control_refusal_reads_pending_state_not_the_disk() {
    let mut f = two_libraries_one_name();
    let pending_path = add_pending_library(&mut f);
    fs::write(&pending_path, b"stray").expect("write stray file");
    mark_no_git(&mut f.app, pending_path.parent().expect("pending dir"));

    let pending_row = row_ref(&f, &pending_path);
    tree_action(
        &mut f.app,
        ProjectTreeAction::OpenLibraryEnableVersionControl(pending_row),
    );
    assert!(f.app.ui_state.enable_version_control.is_none());
}

/// Record that a probe saw no `.git` in `dir`, as the off-thread probe would.
fn mark_no_git(app: &mut Signex, dir: &Path) {
    app.document_state
        .project_fs
        .facts
        .set_exists(dir.join(".git"), false);
}

/// The library's top-level entries are listed on a worker (#859): the dialog
/// opens with no rows and fills when the worker reports, so an entry that
/// appeared after `update` returned is still seen.
#[test]
fn version_control_rows_are_read_by_the_worker_not_in_update() {
    let mut f = two_libraries_one_name();
    let dir = f.shared_lib.parent().expect("shared dir").to_path_buf();
    mark_no_git(&mut f.app, &dir);
    fs::write(dir.join("library.toml"), b"x").expect("library.toml");
    let row = row_ref(&f, &f.shared_lib);

    let task = f
        .app
        .update(Message::ContextMenu(ContextMenuMsg::ProjectTreeAction(
            ProjectTreeAction::OpenLibraryEnableVersionControl(row),
        )));

    let opened = f
        .app
        .ui_state
        .enable_version_control
        .as_ref()
        .expect("open");
    assert!(opened.scanning && opened.items.is_empty());
    fs::write(dir.join("components.tsv"), b"x").expect("components.tsv");
    crate::settle_support::settle_task(&mut f.app, task);
    let vc = f
        .app
        .ui_state
        .enable_version_control
        .as_ref()
        .expect("open");
    let names: Vec<&str> = vc.items.iter().map(|i| i.relative.as_str()).collect();
    assert!(!vc.scanning);
    assert_eq!(names, ["library.toml", "components.tsv"]);
}
