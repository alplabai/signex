//! A project that already has a sheet with another kind's name
//! (`sub.snxsym`) saves it as the sheet it is: the mark, the save point, what
//! waits on the save, the commit, and Save As to a sheet's name.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use iced::Task;
use signex_types::schematic::{Junction, Point};

use super::save_port::PortSaveMsg;
use super::save_port_tests::{Scene, Watch, ctrl_s, encoded, open_sheet, watched_ports, with_tab};
use crate::app::agent::journal::tests_support::bound_project;
use crate::app::contracts::SaveAllNext;
use crate::app::handlers::menu::export::settle;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::handlers::menu::save_as_dialog;
use crate::app::state::document_kinds::names_of_other_kinds;
use crate::app::{EditMsg, FileMsg, Message};

/// A bound project on disk whose one sheet is the file `name`, open in a tab.
fn scene_of(name: &str) -> Scene {
    let dir = tempfile::tempdir().expect("a temp folder");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[name]);
    let watch = Arc::new(Watch::default());
    app.configure_ports(watched_ports(&watch))
        .expect("every required port");
    let project = &app.document_state.projects[0];
    signex_types::project::write_project(&project.path, &project.data).expect("the project file");
    let project = project.id;
    let sheet = dir.path().join(name);
    open_sheet(&mut app, &sheet);
    let engine = app.document_state.engines.get_mut(&sheet);
    engine.expect("held").mark_saved();
    with_tab(&mut app, &sheet);
    bound_project(&mut app, dir.path());
    Scene {
        app,
        dir,
        sheet,
        project,
        watch,
    }
}

/// An edit the way the person's own reach the open sheet.
fn edit_as_person(s: &mut Scene, x: f64) {
    let junction = Junction {
        uuid: uuid::Uuid::now_v7(),
        position: Point::new(x, 10.16),
        ..Default::default()
    };
    let command = signex_engine::Command::PlaceJunction { junction };
    let is_edited = s.app.apply_engine_command(command, true, true);
    assert!(is_edited, "the sheet changes");
}

fn step(s: &mut Scene, message: EditMsg) {
    let task = s.app.update(Message::Edit(message));
    settle(&mut s.app, task);
}

#[test]
fn a_saved_sheet_with_another_kinds_name_is_clean_and_an_undo_makes_it_unsaved() {
    for (name, _) in names_of_other_kinds("sub") {
        let mut s = scene_of(&name);
        edit_as_person(&mut s, 10.16);
        assert!(s.is_dirty(), "{name}: edited");
        let saved = encoded(&s.app, &s.sheet);

        let task = ctrl_s(&mut s.app);
        settle(&mut s.app, task);
        assert_eq!(s.on_disk(), saved, "{name}");
        assert!(!s.is_dirty(), "{name}: saved");

        step(&mut s, EditMsg::Undo);
        assert!(s.is_dirty(), "{name}: the file holds the edit");
        step(&mut s, EditMsg::Redo);
        assert!(!s.is_dirty(), "{name}: back at what the file holds");
    }
}

/// What waits on a Save All goes on: here the close of the project.
#[test]
fn a_save_all_of_a_sheet_with_another_kinds_name_goes_on() {
    for (name, _) in names_of_other_kinds("sub") {
        let mut s = scene_of(&name);
        edit_as_person(&mut s, 10.16);
        let saved = encoded(&s.app, &s.sheet);
        let refs = s.app.resolve_sheet_refs_blocking();
        let next = SaveAllNext::CloseProject {
            project_id: s.project,
            sheet_refs: refs.expect("every sheet reads"),
            kept_paths: Vec::new(),
        };
        let paths = [s.sheet.clone()];
        let task = s.app.begin_save_all("Save All", &paths, &[], next);
        settle(&mut s.app, task);

        assert_eq!(s.on_disk(), saved, "{name}");
        assert_eq!(s.app.document_view.error_notice, None, "{name}: no card");
        let projects = &s.app.document_state.projects;
        assert!(!projects.iter().any(|p| p.id == s.project), "{name}");
    }
}

/// Ctrl+S, an edit, and Ctrl+S again while the first write runs.
#[test]
fn a_waiting_save_of_a_sheet_with_another_kinds_name_lands() {
    for name in ["sub.snxsym", "SUB.SNXFPT", "sub.snxblk", "sub.snxout"] {
        let mut s = scene_of(name);
        edit_as_person(&mut s, 10.16);
        s.watch.held.store(true, Ordering::SeqCst);
        let first = ctrl_s(&mut s.app);
        edit_as_person(&mut s, 12.7);
        let last = encoded(&s.app, &s.sheet);
        let queued = ctrl_s(&mut s.app);
        s.watch.held.store(false, Ordering::SeqCst);
        settle(&mut s.app, Task::batch([first, queued]));

        assert_eq!(s.writes(), 2, "{name}");
        assert_eq!(s.on_disk(), last, "{name}: the second save");
        assert!(!s.is_dirty(), "{name}");
        assert_eq!(s.app.document_view.error_notice, None, "{name}: no card");
    }
}

/// The tab closed while the first write ran, which saved the sheet and let it
/// go: the waiting save has nothing to write and raises no card.
#[test]
fn a_waiting_save_of_a_closed_sheet_with_another_kinds_name_ends_quietly() {
    let mut s = scene_of("sub.snxsym");
    edit_as_person(&mut s, 10.16);
    let last = encoded(&s.app, &s.sheet);
    s.watch.held.store(true, Ordering::SeqCst);
    let first = ctrl_s(&mut s.app);
    let queued = ctrl_s(&mut s.app);
    let closed = s.app.close_tab_parking_dirty(0);
    s.watch.held.store(false, Ordering::SeqCst);
    settle(&mut s.app, Task::batch([first, queued, closed]));

    assert_eq!(s.on_disk(), last, "the first write saved the sheet");
    assert!(!s.is_dirty());
    assert_eq!(s.app.document_view.error_notice, None, "no card");
    let saves = &s.app.document_state.document_saves;
    assert!(!saves.is_any_saving(), "nothing is left waiting");
}

#[test]
fn a_save_of_a_sheet_with_another_kinds_name_is_committed() {
    let mut s = scene_of("sub.snxsym");
    s.app.document_state.projects[0].data.enable_git = true;
    edit_as_person(&mut s, 10.16);
    let task = ctrl_s(&mut s.app);
    // Only the save, so its commit stays queued to be looked at.
    for message in crate::persist::run_task::outputs(task) {
        if let Message::File(FileMsg::PortSave(ended @ PortSaveMsg::Ended { .. })) = message {
            let _ = s.app.dispatch_port_save(ended);
        }
    }
    let commits = &s.app.document_state.version_queue.queued();
    assert!(!commits.is_empty(), "a commit is queued");
}

fn save_as(s: &mut Scene, to: PathBuf) {
    let task = s.app.update(Message::File(FileMsg::SaveAs {
        from_path: s.sheet.clone(),
        to_path: to,
    }));
    settle(&mut s.app, task);
}

/// The way to a right name: Save As to `.snxsch`. As its target another
/// kind's name stays refused.
#[test]
fn save_as_gives_a_sheet_with_another_kinds_name_a_sheets_name() {
    for name in ["sub.snxsym", "SUB.SNXFPT", "sub.snxprj"] {
        let mut s = scene_of(name);
        let old = s.on_disk();
        edit_as_person(&mut s, 10.16);
        let last = encoded(&s.app, &s.sheet);
        let asks = save_as_dialog(&s.app, s.sheet.clone());
        assert!(asks.units() > 0, "{name}: the dialog opens");

        let refused = s.dir.path().join("other.snxsym");
        save_as(&mut s, refused.clone());
        assert!(!refused.exists(), "{name}: refused as a target");
        assert!(s.is_dirty(), "{name}: still held unsaved");

        let kid = s.dir.path().join("kid.snxsch");
        save_as(&mut s, kid.clone());
        let docs = &s.app.document_state;
        assert!(docs.engines.contains_key(&kid), "{name}: follows the copy");
        assert!(!docs.engines.contains_key(&s.sheet), "{name}");
        assert!(!docs.is_document_dirty(&kid), "{name}");
        assert_eq!(s.on_disk(), old, "{name}: the old file stays as it was");
        let copy = std::fs::read_to_string(&kid).expect("the copy");
        let copy = signex_types::format::SnxSchematic::parse(&copy).expect("a sheet");
        let last = String::from_utf8(last).expect("text");
        let last = signex_types::format::SnxSchematic::parse(&last).expect("a sheet");
        assert_eq!(copy.sheet.junctions.len(), last.sheet.junctions.len());
        assert_eq!(copy.sheet.junctions.len(), 1, "{name}: with the edit");
    }
}
