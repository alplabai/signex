//! #3463 (Caner, 2026-12-02): the BOM dialog's Boards quantity is kept per
//! project, so the dialog opened again (a re-export) prices the same build,
//! and another project keeps its own. The writes go to a recorder, never to
//! the user's `prefs.json`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::app::handlers::menu::export::tests as fx;
use crate::app::{BomPreviewMsg, Message, Signex};
use crate::bom_boards::BomBoardsStore;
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

const A_PROJECT: &str = "/w/bom-a/ProjectA.snxprj";

/// Project A in `/w/bom-a` and project B in `/w/bom-b`, one sheet each,
/// open as live engines; the kept quantities go to `recorder`.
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
    app.document_view.bom_boards.store = recorder;
    app
}

fn sheet_of(project: &str) -> PathBuf {
    PathBuf::from(format!("/w/bom-{project}/top.snxsch"))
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

/// Type `text` in the Boards field and run the write it starts.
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
    assert_eq!(
        recorder.writes.lock().unwrap().last(),
        Some(&json!({ A_PROJECT: 4 }))
    );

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
    assert_eq!(
        recorder.writes.lock().unwrap().last(),
        Some(&json!({ A_PROJECT: 4, "/w/bom-b/ProjectB.snxprj": 25 }))
    );
}

/// Text that is not a count, or the same count again, writes nothing.
#[test]
fn only_a_changed_count_is_written() {
    let recorder = Arc::new(Recorder::default());
    let mut app = two_projects(Arc::clone(&recorder));
    open_on(&mut app, &sheet_of("a"));
    for text in ["", "0", "ten", "1"] {
        type_boards(&mut app, text);
    }
    assert!(recorder.writes.lock().unwrap().is_empty());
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
