//! #3463 (Caner, 2026-12-02): the BOM dialog's Boards quantity is kept per
//! project, so the dialog opened again (a re-export) prices the same build,
//! and another project keeps its own. Since #3715 (Caner, 2026-12-09) it is
//! the project's Build quantity, saved in its file: a new quantity is one
//! undo step and leaves the project unsaved, and one a build before kept in
//! `prefs.json` moves into the project when the dialog opens. The
//! preferences go to a recorder, never to the user's `prefs.json`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::app::handlers::menu::export::tests as fx;
use crate::app::state::ProjectId;
use crate::app::{BomPreviewMsg, Message, Signex};
use crate::bom_boards::{BomBoardsState, BomBoardsStore};
use crate::bom_overage::{BomOverageState, BomOverageStore};
use crate::persist::run_task::outputs;

#[derive(Default)]
struct Recorder {
    writes: Mutex<Vec<Value>>,
}

impl BomBoardsStore for Recorder {
    fn write(&self, value: &Value) -> Result<(), String> {
        self.writes.lock().unwrap().push(value.clone());
        Ok(())
    }
}

impl BomOverageStore for Recorder {
    fn write(&self, value: &Value) -> Result<(), String> {
        self.writes.lock().unwrap().push(value.clone());
        Ok(())
    }
}

const A_PROJECT: &str = "/w/bom-a/ProjectA.snxprj";

/// Project A in `/w/bom-a` and project B in `/w/bom-b`, one sheet each,
/// open as live engines; the preferences go to `recorder`.
fn two_projects(recorder: Arc<Recorder>) -> Signex {
    let mut app = fx::app_workspace("/w/bom-a", &["top.snxsch"]);
    let mut b = app.document_state.projects[0].clone();
    b.id = app.document_state.mint_project_id();
    b.path = PathBuf::from("/w/bom-b/ProjectB.snxprj");
    b.data.dir = "/w/bom-b".to_string();
    b.data.name = "ProjectB".to_string();
    app.document_state.projects.push(b);
    for sheet in [sheet_of("a"), sheet_of("b")] {
        fx::open_with(
            &mut app.document_state,
            &sheet,
            fx::sheet_with_net("R1", "N1", &[]),
        );
    }
    with_prefs(&mut app, &json!({}), recorder);
    app
}

/// Boot the kept preferences from `prefs`, rewritten through `recorder`.
fn with_prefs(app: &mut Signex, prefs: &Value, recorder: Arc<Recorder>) {
    app.document_view.bom_boards = BomBoardsState::boot(Some(prefs), recorder.clone());
    app.document_view.bom_overage = BomOverageState::boot(Some(prefs), recorder);
}

fn sheet_of(project: &str) -> PathBuf {
    PathBuf::from(format!("/w/bom-{project}/top.snxsch"))
}

fn id_of(app: &Signex, at: usize) -> ProjectId {
    app.document_state.projects[at].id
}

/// The Build quantity project `at` keeps, and whether it is unsaved.
fn kept(app: &Signex, at: usize) -> (u32, bool) {
    let project = &app.document_state.projects[at];
    (
        project.data.bom_build_quantity(),
        app.document_state.is_document_dirty(&project.path),
    )
}

/// Open the BOM dialog on `sheet`.
fn open_on(app: &mut Signex, sheet: &Path) {
    let _ = app.update(Message::BomPreview(BomPreviewMsg::Close));
    app.document_state.active_path = Some(sheet.to_path_buf());
    let _ = app.handle_bom_preview_open();
    assert!(app.document_view.bom_preview.is_some(), "the dialog opened");
}

/// The dialog's boards and its field's text.
fn boards(app: &Signex) -> (u32, String) {
    let preview = app.document_view.bom_preview.as_ref().unwrap();
    (preview.options.boards, preview.boards_text.clone())
}

/// Type `text` in the Boards field and run what it starts.
fn type_boards(app: &mut Signex, text: &str) {
    let task = app.handle_bom_preview_boards_changed(text.into());
    for message in outputs(task) {
        let _ = app.update(message);
    }
}

#[test]
fn the_boards_quantity_comes_back_for_its_project_only() {
    let recorder = Arc::new(Recorder::default());
    let mut app = two_projects(Arc::clone(&recorder));
    open_on(&mut app, &sheet_of("a"));
    assert_eq!(boards(&app), (1, "1".to_string()));
    type_boards(&mut app, "4");
    assert_eq!(kept(&app, 0), (4, true), "the project's, unsaved");

    // Closed and opened again: the re-export prices 4 boards.
    open_on(&mut app, &sheet_of("a"));
    assert_eq!(boards(&app), (4, "4".to_string()));

    // Project B keeps its own quantity.
    open_on(&mut app, &sheet_of("b"));
    assert_eq!(boards(&app), (1, "1".to_string()));
    type_boards(&mut app, "25");
    open_on(&mut app, &sheet_of("a"));
    assert_eq!(boards(&app).0, 4);
    open_on(&mut app, &sheet_of("b"));
    assert_eq!(boards(&app).0, 25);
    assert_eq!(kept(&app, 0).0, 4);
    assert_eq!(kept(&app, 1).0, 25);
    assert!(
        recorder.writes.lock().unwrap().is_empty(),
        "the preferences are not written"
    );
}

/// Text that is not a count, or the same count again, changes nothing.
#[test]
fn only_a_changed_count_is_written() {
    let recorder = Arc::new(Recorder::default());
    let mut app = two_projects(Arc::clone(&recorder));
    open_on(&mut app, &sheet_of("a"));
    for text in ["", "0", "ten", "1"] {
        type_boards(&mut app, text);
    }
    assert_eq!(kept(&app, 0), (1, false));
    assert_eq!(
        app.project_tab_history_available(id_of(&app, 0)),
        (false, false)
    );
    assert!(recorder.writes.lock().unwrap().is_empty());
}

/// #3715: a new quantity in the dialog is one undo step of the project.
#[test]
fn a_new_quantity_is_one_undo_step_of_the_project() {
    let recorder = Arc::new(Recorder::default());
    let mut app = two_projects(recorder);
    open_on(&mut app, &sheet_of("a"));
    type_boards(&mut app, "12");
    let a = id_of(&app, 0);
    assert!(app.step_project_tab_history(a, true));
    assert_eq!(kept(&app, 0).0, 1);
    assert!(!app.step_project_tab_history(a, true), "one step");
    assert!(app.step_project_tab_history(a, false));
    assert_eq!(kept(&app, 0).0, 12);
}

/// #3715 (the Laptop's ruling): "250" typed key by key is one undo step
/// back to the quantity before, and leaves the project unsaved; a quantity
/// typed after the dialog opens again is a second step.
#[test]
fn a_quantity_typed_in_the_dialog_is_one_undo_step() {
    let recorder = Arc::new(Recorder::default());
    let mut app = two_projects(recorder);
    open_on(&mut app, &sheet_of("a"));
    for text in ["2", "25", "250"] {
        type_boards(&mut app, text);
    }
    assert_eq!(kept(&app, 0), (250, true));
    open_on(&mut app, &sheet_of("a"));
    type_boards(&mut app, "3");
    let a = id_of(&app, 0);
    assert!(app.step_project_tab_history(a, true));
    assert_eq!(kept(&app, 0).0, 250, "the later edit is its own step");
    assert!(app.step_project_tab_history(a, true));
    assert_eq!(kept(&app, 0).0, 1, "the typing is one step");
    assert!(!app.step_project_tab_history(a, true), "nothing more");
}

/// #3715: a quantity a build before kept in `prefs.json` moves into the
/// project when the dialog opens; the preferences are left alone until a
/// save, and the overage the dialog does not show stays there.
#[test]
fn the_dialog_moves_a_kept_quantity_into_its_project() {
    let recorder = Arc::new(Recorder::default());
    let mut app = two_projects(Arc::clone(&recorder));
    let prefs = json!({
        "bom_boards": { A_PROJECT: 6, "/w/other/O.snxprj": 9 },
        "bom_overage": { A_PROJECT: 500 },
    });
    with_prefs(&mut app, &prefs, Arc::clone(&recorder));
    open_on(&mut app, &sheet_of("a"));
    assert_eq!(boards(&app), (6, "6".to_string()));
    assert_eq!(kept(&app, 0), (6, true), "moved, unsaved");
    assert!(!app.document_state.projects[0].data.holds_bom_overage());
    assert!(recorder.writes.lock().unwrap().is_empty());
    assert!(app.document_view.bom_boards.kept.contains_key(A_PROJECT));
    // One step, and opening again moves nothing more.
    open_on(&mut app, &sheet_of("a"));
    let a = id_of(&app, 0);
    assert!(app.step_project_tab_history(a, true));
    assert!(!app.step_project_tab_history(a, true), "one step");
    // Project B had none kept.
    open_on(&mut app, &sheet_of("b"));
    assert_eq!(kept(&app, 1), (1, false));
}

/// A launch reads the kept quantities from `prefs.json`.
#[test]
fn a_launch_reads_the_kept_quantity() {
    let prefs = json!({ "bom_boards": { A_PROJECT: 4 } });
    let (app, _boot) = Signex::new_boxed_from(Some(&prefs));
    let kept = &app.document_view.bom_boards;
    assert_eq!(kept.boards_for(Path::new(A_PROJECT)), 4);
    assert_eq!(kept.boards_for(Path::new("/w/bom-b/ProjectB.snxprj")), 1);
}
