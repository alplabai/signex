//! Rename Project with documents held in memory: what is held without a tab
//! follows the folder and is written only there, and a document held at the
//! new folder is never replaced.

use std::path::{Path, PathBuf};

use signex_engine::pcb::BoardEngine;

use super::project_rename_tests::{Fixture, fixture, run_task, submit_rename};
use crate::app::contracts::SaveAllNext;
use crate::app::handlers::document_files::save_async_tests::empty_board;
use crate::app::handlers::menu::export::tests::{add_project, app_workspace};
use crate::app::state::CaseFold;
use crate::app::state::document_kinds::document_kind_at;
use crate::app::{
    FileMsg, Message, ProjectCloseChoice, ProjectMsg, Signex, TabInfo, TabKind, WindowMsg,
};
use crate::autosave::{AutosaveMsg, sidecar};
use crate::task_driver::TaskDriver;

/// How an unsaved document reaches its file.
#[derive(Debug, Clone, Copy)]
enum Route {
    Save,
    SaveAll,
    Quit,
}

/// The project Foo with an unsaved sheet and a new Export Job, neither in a
/// tab, and their file names.
fn foo_with_parked_documents(root: &Path) -> (Fixture, [&'static str; 2]) {
    let mut fx = fixture(root, "Foo", false);
    crate::test_adapter::saves_to_disk(&mut fx.app);
    let _ = fx.app.close_tab_parking_dirty(0);
    let job = fx.folder.join("fab.snxout");
    fx.app.document_state.start_output_job_draft(&job);
    assert!(fx.app.document_state.tabs.is_empty(), "no tab is left");
    (fx, ["main.snxsch", "fab.snxout"])
}

fn rename(fx: &mut Fixture, new_stem: &str) {
    let task = submit_rename(&mut fx.app, &fx.folder.join("Foo.snxprj"), new_stem);
    run_task(&mut fx.app, task);
}

fn write_by(app: &mut Signex, paths: &[PathBuf], route: Route) {
    let next = match route {
        Route::Save => {
            for path in paths {
                let save = app.begin_document_path_save(path).expect("the save");
                run_task(app, save);
            }
            return;
        }
        Route::SaveAll => SaveAllNext::Nothing,
        Route::Quit => SaveAllNext::Quit,
    };
    let task = app.begin_save_all("Save All", paths, &[], next);
    run_task(app, task);
}

#[test]
fn documents_held_without_a_tab_are_written_only_to_the_renamed_folder() {
    for route in [Route::Save, Route::SaveAll, Route::Quit] {
        let root = tempfile::tempdir().expect("tempdir");
        let (mut fx, names) = foo_with_parked_documents(root.path());

        rename(&mut fx, "Bar");
        let paths = names.map(|name| root.path().join("Bar").join(name));
        write_by(&mut fx.app, &paths, route);

        for path in &paths {
            let bytes = std::fs::read(path).expect("the moved document");
            assert_ne!(bytes, b"sheet", "{route:?}: {path:?} was written");
            let is_unsaved = fx.app.document_state.is_document_dirty(path);
            assert!(!is_unsaved, "{route:?}: {path:?}");
        }
        assert!(!fx.folder.exists(), "{route:?} made the old folder again");
    }
}

/// The copy written before the rename follows, and the next one lands beside
/// it: nothing is left under the old path's key.
#[test]
fn the_recovery_copy_of_a_sheet_without_a_tab_is_kept_under_the_new_path_only() {
    let root = tempfile::tempdir().expect("tempdir");
    let recovery = root.path().join("recovery");
    let (mut fx, _) = foo_with_parked_documents(root.path());
    let old_copy = sidecar::sidecar_path(&recovery, &fx.sheet);
    let new_sheet = root.path().join("Bar").join("main.snxsch");
    let new_copy = sidecar::sidecar_path(&recovery, &new_sheet);
    fx.app.ui_state.autosave_enabled = true;
    fx.app.document_state.autosave.set_dir(Some(recovery));
    let tick = |app: &mut Signex| {
        let task = app.update(Message::Autosave(AutosaveMsg::Ticked));
        run_task(app, task);
    };
    tick(&mut fx.app);
    assert!(old_copy.is_file(), "a copy before the rename");

    rename(&mut fx, "Bar");
    tick(&mut fx.app);

    assert!(new_copy.is_file() && !old_copy.exists());
    assert!(!fx.folder.exists(), "the old folder is not made again");
}

fn sheet_engine(path: &Path) -> signex_engine::Engine {
    let sheet = signex_types::schematic::SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".to_string(),
        ..Default::default()
    };
    let mut engine = signex_engine::Engine::new(sheet).expect("engine");
    engine.set_path(Some(path.to_path_buf()));
    engine
}

/// A document of a folder Bar that is gone from the disk: unsaved without a
/// tab, or saved with one.
fn hold_in_bar(app: &mut Signex, path: &Path, kind: &TabKind, has_tab: bool) {
    let docs = &mut app.document_state;
    if matches!(kind, TabKind::Pcb) {
        let board = BoardEngine::new(empty_board(), 1);
        if has_tab {
            let pushed = docs.push_pcb_tab("held".into(), path.to_path_buf(), None, board);
            assert!(pushed.is_ok(), "one tab for the board");
        } else {
            docs.park_pcb_board(path.to_path_buf(), board);
            docs.mark_document_dirty(path);
        }
        return;
    }
    if matches!(kind, TabKind::SymbolEditor(_)) {
        let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("mine"));
        let editor = crate::app::SymbolDocument::new(path.to_path_buf(), file);
        docs.symbol_editors.insert(path.to_path_buf(), editor);
    } else {
        docs.insert_engine(path.to_path_buf(), sheet_engine(path));
    }
    if has_tab {
        docs.tabs.push(TabInfo {
            title: "held".into(),
            path: path.to_path_buf(),
            project_id: None,
            kind: kind.clone(),
        });
    } else {
        docs.mark_document_dirty(path);
    }
}

fn kind_of(path: &Path) -> TabKind {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("snxsym") => TabKind::SymbolEditor(path.to_path_buf()),
        Some("snxpcb") => TabKind::Pcb,
        _ => TabKind::Schematic,
    }
}

/// What the Rename dialog says against the rename.
fn refusal(app: &Signex) -> String {
    let dialog = app.ui_state.rename_dialog.as_ref();
    let reason = dialog.and_then(|dialog| dialog.error.clone());
    reason.expect("the dialog says why")
}

/// Its folder was removed behind the app, so the disk lets the move go on;
/// the project's own document would have taken its place in memory.
#[test]
fn a_document_held_at_the_new_folder_refuses_the_rename_before_anything_moves() {
    for name in ["main.snxsch", "s.snxsym", "b.snxpcb"] {
        for has_tab in [false, true] {
            let root = tempfile::tempdir().expect("tempdir");
            let mut fx = fixture(root.path(), "Foo", false);
            crate::test_adapter::saves_to_disk(&mut fx.app);
            let held = root.path().join("Bar").join(name);
            hold_in_bar(&mut fx.app, &held, &kind_of(&held), has_tab);
            let case = format!("{name}, tab {has_tab}");

            rename(&mut fx, "Bar");

            assert!(fx.folder.join("Foo.snxprj").is_file(), "{case}");
            assert!(!root.path().join("Bar").exists(), "{case}: moved");
            assert!(document_kind_at(&fx.app, &held).is_some(), "{case}: held");
            let docs = &fx.app.document_state;
            assert!(docs.engines.contains_key(&fx.sheet), "{case}");
            assert_eq!(docs.is_document_dirty(&held), !has_tab, "{case}");
            assert!(docs.project_folder_renames.is_empty(), "{case}");
            let reason = refusal(&fx.app);
            assert!(reason.contains(name), "{case}: {reason}");
            assert_eq!(reason.contains("Close it"), has_tab, "{case}: {reason}");
            // A board has no Save As.
            let offers_save_as = has_tab && name != "b.snxpcb";
            assert_eq!(reason.contains("Save As"), offers_save_as, "{case}");
        }
    }
}

/// An unsaved document of the folder Bar, which went from the disk after it
/// was opened.
#[derive(Debug, Clone, Copy)]
struct Held {
    name: &'static str,
    is_project_open: bool,
    has_tab: bool,
}

/// The project Foo with `held`, whose folder now lies under Away.
fn foo_with_bar_gone(root: &Path, held: Held) -> Fixture {
    let mut fx = fixture(root, "Foo", false);
    let bar = root.join("Bar");
    let path = bar.join(held.name);
    std::fs::create_dir(&bar).expect("the document's folder");
    if held.is_project_open {
        add_project(&mut fx.app, &bar.to_string_lossy(), &["main.snxsch"]);
    }
    hold_in_bar(&mut fx.app, &path, &kind_of(&path), true);
    fx.app.document_state.mark_document_dirty(&path);
    crate::test_adapter::saves_to_disk(&mut fx.app);
    if !held.has_tab {
        let _ = fx.app.close_tab_parking_dirty(1);
    }
    std::fs::rename(&bar, root.join("Away")).expect("the folder goes");
    fx
}

/// The document is saved into another folder, from its tab.
fn leave_by_save_as(fx: &mut Fixture, root: &Path, held: Held) {
    let path = root.join("Bar").join(held.name);
    if !held.has_tab {
        let opened = (fx.app).open_project_tree_document(&[1], held.name.to_string());
        run_task(&mut fx.app, opened.expect("its row opens it"));
    }
    assert!(fx.app.activate_tab_for_path(&path), "{held:?}: its tab");
    let elsewhere = root.join("Elsewhere");
    std::fs::create_dir(&elsewhere).expect("another folder");
    let to_path = elsewhere.join(held.name);
    let save = fx.app.update(Message::File(FileMsg::SaveAs {
        from_path: path,
        to_path: to_path.clone(),
    }));
    run_task(&mut fx.app, save);
    assert!(to_path.is_file(), "{held:?}: written");
}

/// Exit with Discard All, and Signex started again with Foo alone.
fn quit_and_start_again(mut fx: Fixture, held: Held) -> Fixture {
    let mut driver = TaskDriver::new();
    let quit = fx.app.update(Message::Window(WindowMsg::QuitRequested));
    driver.settle(&mut fx.app, quit).expect("the quit asks");
    let prompt = fx.app.ui_state.app_quit_confirm.as_ref();
    let listed = &prompt.expect("the Exit prompt").dirty_paths;
    let in_bar = Path::new("Bar").join(held.name);
    assert!(listed.iter().any(|path| path.ends_with(&in_bar)));
    let discard = ProjectMsg::AppQuitConfirm(ProjectCloseChoice::DiscardAll);
    let exit = fx.app.update(Message::Project(discard));
    driver.settle(&mut fx.app, exit).expect("the exit");
    assert!(driver.has_exited(), "{held:?}: Discard All exits");

    let (folder, sheet) = (fx.folder, fx.sheet);
    drop(fx.app);
    let mut app = app_workspace(&folder.to_string_lossy(), &["main.snxsch"]);
    let foo = &mut app.document_state.projects[0];
    foo.path = folder.join("Foo.snxprj");
    foo.data.name = "Foo".to_string();
    crate::test_adapter::saves_to_disk(&mut app);
    Fixture { app, folder, sheet }
}

/// An unsaved sheet goes elsewhere by Save As, from its tab or the project
/// tree. A board has no Save As, and with its project closed nothing opens a
/// sheet: what is left is to put the folder back, or to lose the edits. Each
/// way is gone to its end: the rename goes through.
#[test]
fn the_refusal_for_an_unsaved_document_names_a_way_out_that_works() {
    for name in ["main.snxsch", "b.snxpcb"] {
        for (is_project_open, has_tab) in
            [(false, false), (false, true), (true, false), (true, true)]
        {
            let held = Held {
                name,
                is_project_open,
                has_tab,
            };
            let by_save_as = name == "main.snxsch" && (has_tab || is_project_open);
            if by_save_as {
                save_as_frees_the_folder(held);
            } else {
                putting_the_folder_back_saves_the_edits(held);
                a_quit_with_discard_all_frees_the_folder(held);
            }
        }
    }
}

fn save_as_frees_the_folder(held: Held) {
    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = foo_with_bar_gone(root.path(), held);
    rename(&mut fx, "Bar");
    let reason = refusal(&fx.app);
    assert!(reason.contains("Save As"), "{held:?}: {reason}");
    assert_eq!(reason.contains("Projects panel"), !held.has_tab, "{held:?}");
    assert!(!reason.contains("folder back"), "{held:?}: {reason}");

    leave_by_save_as(&mut fx, root.path(), held);
    rename(&mut fx, "Bar");

    let renamed = root.path().join("Bar").join("Bar.snxprj");
    assert!(renamed.is_file(), "{held:?}: renamed");
}

fn putting_the_folder_back_saves_the_edits(held: Held) {
    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = foo_with_bar_gone(root.path(), held);
    rename(&mut fx, "Bar");
    let reason = refusal(&fx.app);
    assert!(reason.contains("put that folder back"), "{held:?}");
    assert!(!reason.contains("Close it"), "closing keeps it: {reason}");
    assert!(!reason.contains("Save As"), "{held:?}: {reason}");

    let bar = root.path().join("Bar");
    std::fs::rename(root.path().join("Away"), &bar).expect("the folder comes back");
    let path = bar.join(held.name);
    write_by(&mut fx.app, std::slice::from_ref(&path), Route::SaveAll);
    assert!(path.is_file(), "{held:?}: written");
    assert!(!fx.app.document_state.is_document_dirty(&path), "{held:?}");
    rename(&mut fx, "Baz");

    let renamed = root.path().join("Baz").join("Baz.snxprj");
    assert!(renamed.is_file(), "{held:?}: renamed");
}

fn a_quit_with_discard_all_frees_the_folder(held: Held) {
    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = foo_with_bar_gone(root.path(), held);
    rename(&mut fx, "Bar");
    let reason = refusal(&fx.app);
    assert!(reason.contains("quit with Discard All"), "{held:?}");
    assert!(reason.contains("edits are lost"), "{held:?}: {reason}");
    // Close Project keeps a board (#2149), so it is not offered.
    assert!(!reason.contains("lose its project"), "{held:?}: {reason}");

    let mut fx = quit_and_start_again(fx, held);
    rename(&mut fx, "Bar");

    let renamed = root.path().join("Bar").join("Bar.snxprj");
    assert!(renamed.is_file(), "{held:?}: renamed");
}

/// A board that was open there once has left its revision, and nothing that
/// a rename could replace.
#[test]
fn a_board_closed_long_ago_in_the_new_folder_does_not_refuse_the_rename() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = fixture(root.path(), "Foo", false);
    let once = root.path().join("Bar").join("b.snxpcb");
    fx.app.document_state.pcb_revisions.insert(once, 3);

    rename(&mut fx, "Bar");

    assert!(root.path().join("Bar").join("Bar.snxprj").is_file());
}

/// `Foo` and `foo` are one folder there: the project's own documents lie
/// under both names and do not stand in their own way.
#[test]
fn a_rename_of_the_letter_case_alone_is_not_refused_by_the_projects_own_documents() {
    let root = tempfile::tempdir().expect("tempdir");
    let mut fx = fixture(root.path(), "Foo", false);
    fx.app.document_state.projects[0].case_fold = CaseFold::from_probe(true);

    rename(&mut fx, "foo");

    let docs = &fx.app.document_state;
    assert_eq!(docs.projects[0].path, root.path().join("foo/foo.snxprj"));
    assert!(fx.app.ui_state.rename_dialog.is_none(), "the rename ended");
}
