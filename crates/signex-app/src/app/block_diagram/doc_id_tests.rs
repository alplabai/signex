//! A copied `.snxblk` repeats its diagram's document id: the id repair gives
//! the copy a new one, as it does a copied sheet (#3053).

use std::path::Path;

use signex_types::block_diagram::BlockDiagram;
use signex_types::document_id::DocumentId;

use super::state::BlockDiagramEditor;
use super::{BlockDiagramMsg, TabEvent};
use crate::app::command::project_name_tests::project_app;

use crate::app::{Message, Signex, TabInfo, TabKind};
use crate::task_driver::TaskDriver;

fn send(app: &mut Signex, path: &Path, event: TabEvent) {
    let task = app.update(Message::from(BlockDiagramMsg::Tab {
        path: path.to_path_buf(),
        event,
    }));
    TaskDriver::new().settle(app, task).expect("settles");
}

fn id_of(app: &Signex, path: &Path) -> DocumentId {
    app.document_state.block_diagrams.editors[path].diagram.id
}

#[test]
fn opening_a_copied_diagram_gives_the_copy_a_new_id() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    app.document_state.active_project = Some(app.document_state.projects[0].id);
    let _ = app.update(Message::from(BlockDiagramMsg::NewRequested));
    let original = dir.path().join("ProjectA.snxblk");
    send(&mut app, &original, TabEvent::AddBlockPressed);
    send(&mut app, &original, TabEvent::SavePressed);
    let id = id_of(&app, &original);
    let copy = dir.path().join("Copied.snxblk");
    std::fs::copy(&original, &copy).expect("copy");

    let task = app.open_block_diagram_file(copy.clone());
    TaskDriver::new().settle(&mut app, task).expect("settles");

    assert_eq!(
        id_of(&app, &original),
        id,
        "the diagram open first keeps it"
    );
    assert_ne!(id_of(&app, &copy), id, "the copy is repaired on open");
    let editor = &app.document_state.block_diagrams.editors[&copy];
    assert!(!editor.is_dirty(), "the repair is not an edit");
    assert_eq!(
        editor.saved.as_ref().map(|saved| saved.id),
        Some(editor.diagram.id)
    );
    assert!(
        crate::diagnostics::recent_entries()
            .iter()
            .any(|e| e.message.contains("Copied.snxblk") && e.message.contains("same document id"))
    );
    let listed: Vec<_> = (app.document_entries().into_iter())
        .filter(|entry| entry.kind == crate::app::document_ids::DocumentKind::BlockDiagram)
        .filter_map(|entry| entry.id)
        .collect();
    assert_eq!(listed.len(), 2);
    assert_ne!(listed[0], listed[1], "each diagram is listed by its own id");
}

/// The repaired id is in every state the diagram keeps, so an undo after
/// the repair does not bring the copied id back.
#[test]
fn an_undo_after_the_repair_keeps_the_new_id() {
    let (mut app, _task) = Signex::new();
    let dir = tempfile::tempdir().unwrap();
    let id = DocumentId::new();
    let (first, second) = (dir.path().join("a.snxblk"), dir.path().join("b.snxblk"));
    for path in [&first, &second] {
        let mut editor = BlockDiagramEditor::created(BlockDiagram::with_id(id));
        editor.saved = Some(editor.diagram.clone());
        editor.record(editor.diagram.clone(), 10);
        app.document_state
            .block_diagrams
            .editors
            .insert(path.clone(), editor);
        app.document_state.tabs.push(TabInfo {
            title: "diagram".into(),
            path: path.clone(),
            project_id: None,
            kind: TabKind::BlockDiagram(path.clone()),
        });
    }

    let repaired = app.reconcile_document_ids();

    assert!(repaired.is_empty(), "a diagram has no key to list");
    assert_eq!(id_of(&app, &first), id, "the first tab keeps it");
    let new = id_of(&app, &second);
    assert_ne!(new, id);
    assert!(app.step_block_diagram(&second, true), "one undo step");
    assert_eq!(id_of(&app, &second), new);
    assert!(app.reconcile_document_ids().is_empty());
    assert_eq!(id_of(&app, &second), new, "nothing left to repair");
}

const DCDC: &str =
    include_str!("../../../../signex-types/tests/corpus/block_diagram/dcdc-buck.snxblk");

/// A diagram a command opened is held with no tab. A copy opened after it,
/// whose path sorts first, still yields the id: first seen, not path order.
#[test]
fn a_diagram_held_with_no_tab_keeps_its_id_against_a_copy_opened_later() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = project_app(&dir);
    app.document_state.active_project = Some(app.document_state.projects[0].id);
    let original = dir.path().join("zz-original.snxblk");
    let copy = dir.path().join("aa-copy.snxblk");
    for path in [&original, &copy] {
        std::fs::write(path, DCDC).expect("write the diagram");
    }
    let file = super::io::read_diagram_file(&original).expect("reads");
    app.hold_read_diagram(&original, *file);
    let id = id_of(&app, &original);
    assert!(
        app.document_state
            .tabs
            .iter()
            .all(|tab| tab.path != original),
        "held with no tab, as a command holds it"
    );

    let task = app.open_block_diagram_file(copy.clone());
    TaskDriver::new().settle(&mut app, task).expect("settles");

    assert_eq!(
        id_of(&app, &original),
        id,
        "the diagram seen first keeps it"
    );
    assert_ne!(id_of(&app, &copy), id, "the copy is repaired");
}
