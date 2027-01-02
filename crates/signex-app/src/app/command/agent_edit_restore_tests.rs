//! #3894: `restore_revisions` puts documents back to a revision as one undo
//! step that Undo reverses whole, never over unsaved work without
//! `allow_dirty`; symbol, footprint, block-diagram and row documents are put
//! back by the revisions their steps carry.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use signex_i18n::RenderTranslatable;

use super::agent_edit_cross_sheet_tests::{apply_both, kid, top, two_sheets};
use super::queries::tests::{app_with, app_with_grid, path};
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::document::DocumentKey;
use crate::app::handlers::editing_commands::net_color_driver as fixture;
use crate::keymap::AppCommandId;

const SHEET: &str = "a.snxsch";

fn run(app: &mut Signex, name: &str, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new(name).expect("a valid id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

fn app() -> Signex {
    let mut app = app_with_grid(&[(SHEET, 100), ("b.snxsch", 101)], 1.0);
    app.ui_state.snap_enabled = false;
    fixture::activate(&mut app, &path(SHEET));
    app
}

fn revision(app: &Signex, sheet: &Path) -> u64 {
    app.document_state.engines[sheet].revision()
}

fn agent_junction(app: &mut Signex, at: i32) {
    let revision = revision(app, &path(SHEET));
    let edits = json!([{"id": "place_junction", "args": {"at": [at, at]}}]);
    let outcome = run(
        app,
        "apply_edits",
        &[
            format!("document={}", path(SHEET).display()),
            format!("expect_revision={revision}"),
            format!("edits={edits}"),
        ],
    );
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
}

/// `restore_revisions` with `document` the first of `revisions`.
fn restore(app: &mut Signex, revisions: &[(&Path, u64)], allow_dirty: bool) -> CommandOutcome {
    let map: Map<String, Value> = (revisions.iter())
        .map(|(sheet, revision)| (sheet.display().to_string(), json!(revision)))
        .collect();
    let mut operands = vec![
        format!("document={}", revisions[0].0.display()),
        format!("revisions={}", Value::Object(map)),
    ];
    if allow_dirty {
        operands.push("allow_dirty=true".to_string());
    }
    run(app, "restore_revisions", &operands)
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

/// The junctions of a sheet, the fixture's own at 10,0 left out.
fn junctions(app: &Signex, sheet: &Path) -> usize {
    let document = app.document_state.engines[sheet].document();
    (document.junctions.iter())
        .filter(|j| (j.position.x, j.position.y) != (10.0, 0.0))
        .count()
}

#[test]
fn a_restore_is_one_undo_step_that_undo_reverses_whole() {
    let mut app = app();
    let sheet = path(SHEET);
    let before = revision(&app, &sheet);
    agent_junction(&mut app, 20);
    assert_eq!(
        run(&mut app, "place_junction", &["at=50,50".to_string()]),
        CommandOutcome::Ran
    );
    let position = app.document_state.engines[&sheet].undo_position();
    let CommandOutcome::Answered(answer) = restore(&mut app, &[(&sheet, before)], true) else {
        panic!("the restore is answered");
    };
    assert_eq!(answer["restored"], true, "{answer}");
    assert!(answer["group"].as_u64().is_some(), "{answer}");
    assert_eq!(junctions(&app, &sheet), 0, "back to the revision");
    let engine = &app.document_state.engines[&sheet];
    assert_eq!(engine.undo_position(), position + 1, "one step");
    assert!(app.apply_engine_undo(false));
    assert_eq!(junctions(&app, &sheet), 2, "one undo brings both back");
}

#[test]
fn a_dirty_document_is_never_restored_without_allow_dirty() {
    let mut app = app();
    let sheet = path(SHEET);
    let before = revision(&app, &sheet);
    agent_junction(&mut app, 20);
    assert!(app.document_state.is_document_dirty(&sheet));
    let held = revision(&app, &sheet);
    let reason = refusal(restore(&mut app, &[(&sheet, before)], false));
    assert!(reason.contains("unsaved changes"), "{reason}");
    assert!(reason.contains("allow_dirty"), "{reason}");
    assert_eq!(junctions(&app, &sheet), 1, "nothing changed");
    assert_eq!(revision(&app, &sheet), held);
}

#[test]
fn a_sheet_already_at_the_revision_is_left_alone() {
    let mut app = app();
    let sheet = path(SHEET);
    agent_junction(&mut app, 20);
    let now = revision(&app, &sheet);
    let CommandOutcome::Answered(answer) = restore(&mut app, &[(&sheet, now)], true) else {
        panic!("the restore is answered");
    };
    assert_eq!(answer["restored"], false, "{answer}");
    assert_eq!(junctions(&app, &sheet), 1);
}

#[test]
fn the_document_must_be_one_of_the_revisions() {
    let mut app = app();
    let (sheet, other) = (path(SHEET), path("b.snxsch"));
    let map = json!({ sheet.display().to_string(): 0 });
    let reason = refusal(run(
        &mut app,
        "restore_revisions",
        &[
            format!("document={}", other.display()),
            format!("revisions={map}"),
        ],
    ));
    assert!(reason.contains("one of the documents"), "{reason}");
}

/// Across sheets the restore is one group: one undo on either sheet
/// reverses it on both.
#[test]
fn a_restore_across_sheets_is_one_step_undo_reverses_on_both() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = two_sheets(&dir);
    let (top, kid) = (top(&dir), kid(&dir));
    let before = (revision(&app, &top), revision(&app, &kid));
    let edits = json!([
        {"id": "place_junction", "args": {"at": [20, 20]}},
        {"id": "place_junction", "args": {"at": [20, 20], "document": kid.display().to_string()}},
    ]);
    assert!(matches!(
        apply_both(&mut app, &dir, edits),
        CommandOutcome::Answered(_)
    ));
    let count =
        |app: &Signex, sheet: &Path| app.document_state.engines[sheet].document().junctions.len();
    let after = (count(&app, &top), count(&app, &kid));
    let revisions = [(top.as_path(), before.0), (kid.as_path(), before.1)];
    let CommandOutcome::Answered(answer) = restore(&mut app, &revisions, true) else {
        panic!("the restore is answered");
    };
    assert_eq!(answer["restored"], true, "{answer}");
    assert_eq!(count(&app, &top), after.0 - 1);
    assert_eq!(count(&app, &kid), after.1 - 1);
    assert!(app.apply_engine_undo(false));
    assert_eq!((count(&app, &top), count(&app, &kid)), after);
}

/// A library document is put back through its own history.
fn restored(app: &mut Signex, key: &DocumentKey, revision: u64) -> bool {
    let docs = &mut app.document_state;
    let views = &mut app.library.editors;
    docs.restore_library_revision(key, views, revision)
        .expect("open")
        .expect("kept")
}

#[test]
fn a_symbol_file_is_put_back_to_a_revision_as_one_undo_step() {
    use signex_library::{Symbol, SymbolFile};
    let mut app = app_with(&[]);
    let path = PathBuf::from("/lib/t.snxsym");
    let file = SymbolFile::from_symbol(Symbol::empty("T"));
    let editor = crate::app::SymbolDocument::new(path.clone(), file);
    app.document_state
        .symbol_editors
        .insert(path.clone(), editor);
    let before = signex_engine::latest_revision();
    let editor = app.document_state.symbol_editors.get_mut(&path).unwrap();
    editor.record_edit(None, |e| {
        e.draft.file.symbols.push(Symbol::empty("U1"));
        true
    });
    let key = DocumentKey::Symbol(path.clone());
    assert!(restored(&mut app, &key, before));
    let editor = app.document_state.symbol_editors.get_mut(&path).unwrap();
    assert_eq!(editor.draft.file.symbols.len(), 1, "back to the revision");
    assert!(editor.undo());
    assert_eq!(editor.draft.file.symbols.len(), 2, "undo reverses it");
}

/// A symbol repaired as it opened takes no edit, so it takes no restore
/// either, `allow_dirty` or not.
#[test]
fn a_repaired_symbol_is_not_restored_even_with_allow_dirty() {
    use signex_library::{Symbol, SymbolFile};
    let mut app = app_with(&[]);
    let path = PathBuf::from("/lib/t.snxsym");
    let file = SymbolFile::from_symbol(Symbol::empty("T"));
    let mut editor = crate::app::SymbolDocument::new(path.clone(), file);
    editor
        .draft
        .open_repaired(crate::app::SymbolDocument::HISTORY_DEPTH);
    app.document_state
        .symbol_editors
        .insert(path.clone(), editor);
    app.document_state.mark_document_dirty(&path);
    let held = app.document_state.symbol_editors[&path].draft.clone();

    let now = signex_engine::latest_revision();
    let reason = refusal(restore(&mut app, &[(&path, now)], true));

    assert!(reason.contains("opens read-only"), "{reason}");
    let draft = &app.document_state.symbol_editors[&path].draft;
    assert_eq!(draft.file, held.file, "nothing changed");
    assert_eq!(draft.revision(), held.revision());
    assert_eq!(draft.history.undo_len(), 0, "no step");
    assert!(draft.is_read_only(), "the repair is still not written");
    assert!(app.document_state.is_document_dirty(&path));
}

#[test]
fn a_footprint_file_is_put_back_to_a_revision_as_one_undo_step() {
    use signex_library::FootprintFile;
    let mut app = app_with(&[]);
    let path = PathBuf::from("/lib/t.snxfpt");
    let file = FootprintFile::from_footprint(signex_library::Footprint::empty("T"));
    let editor = crate::app::FootprintDocument::new(path.clone(), file);
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    let name = |app: &Signex| {
        app.document_state.footprint_editors[&path]
            .draft
            .file
            .display_name
            .clone()
    };
    let original = name(&app);
    let before = signex_engine::latest_revision();
    let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
    editor.record_edit(None, |e| {
        e.draft.file.display_name = "Renamed".into();
        true
    });
    let key = DocumentKey::Footprint(path.clone());
    assert!(restored(&mut app, &key, before));
    assert_eq!(name(&app), original);
    let editor = app.document_state.footprint_editors.get_mut(&path).unwrap();
    assert!(editor.undo());
    assert_eq!(name(&app), "Renamed");
}

#[test]
fn a_block_diagram_is_put_back_to_a_revision_as_one_undo_step() {
    use crate::app::core::block_diagram_editor::BlockDiagramEditor;
    use signex_types::block_diagram::BlockDiagram;
    use signex_types::document_id::DocumentId;
    let mut app = app_with(&[]);
    let path = PathBuf::from("/work/t.snxblk");
    let editor = BlockDiagramEditor::created(BlockDiagram::new());
    let original = editor.diagram.id;
    app.document_state
        .block_diagrams
        .editors
        .insert(path.clone(), editor);
    let before = signex_engine::latest_revision();
    let editor = app
        .document_state
        .block_diagrams
        .editors
        .get_mut(&path)
        .unwrap();
    editor.record(editor.diagram.clone(), 10);
    editor.diagram.id = DocumentId::new();
    let key = DocumentKey::BlockDiagram(path.clone());
    assert!(restored(&mut app, &key, before));
    let editor = app
        .document_state
        .block_diagrams
        .editors
        .get_mut(&path)
        .unwrap();
    assert_eq!(editor.diagram.id, original);
    assert!(editor.step(true));
    assert_ne!(editor.diagram.id, original, "undo reverses it");
}

#[test]
fn a_component_row_is_put_back_to_a_revision_as_one_undo_step() {
    use crate::library::component_preview::{apply_inline_edit, test_row};
    use crate::library::messages::EditorMsg;
    use crate::library::state::{ComponentPreviewState, EditorAddress};
    use signex_library::LifecycleState;
    let mut app = app_with(&[]);
    let row = test_row();
    let original = row.state;
    let address = EditorAddress::new(
        PathBuf::from("/lib/t.snxlib"),
        "t".into(),
        signex_library::RowId::from_uuid(row.row_id),
    );
    app.open_row_editor(address.clone(), ComponentPreviewState::from_row(row));
    let before = signex_engine::latest_revision();
    let mut editor = app.row_editor_mut(&address).unwrap();
    apply_inline_edit(
        &mut editor,
        EditorMsg::SetLifecycle(LifecycleState::Released),
    );
    let state = |app: &Signex| app.document_state.row_drafts[&address].row.state;
    assert_ne!(state(&app), original);
    let key = DocumentKey::Row(address.clone());
    assert!(restored(&mut app, &key, before));
    assert_eq!(state(&app), original);
    assert!(app.row_editor_mut(&address).unwrap().step_history(true));
    assert_eq!(state(&app), LifecycleState::Released, "undo reverses it");
}

/// A row lives in its library: a lease on the library refuses the row's
/// restore, even with `allow_dirty`, as it refuses the row's own Undo.
#[test]
fn a_component_row_restore_is_refused_while_its_library_is_leased() {
    use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
    use crate::library::component_preview::{apply_inline_edit, test_row};
    use crate::library::messages::EditorMsg;
    use crate::library::state::{ComponentPreviewState, EditorAddress};
    use signex_library::LifecycleState;
    use signex_types::document_id::DocumentId;
    let (host, book) = holder_host();
    let mut app = app_with(&[]).with_extensions(host);
    let row = test_row();
    let library = PathBuf::from("/lib/t.snxlib");
    let address = EditorAddress::new(
        library.clone(),
        "t".into(),
        signex_library::RowId::from_uuid(row.row_id),
    );
    app.open_row_editor(address.clone(), ComponentPreviewState::from_row(row));
    let before = signex_engine::latest_revision();
    let mut editor = app.row_editor_mut(&address).unwrap();
    apply_inline_edit(
        &mut editor,
        EditorMsg::SetLifecycle(LifecycleState::Released),
    );
    hold(&book, &library);
    let id = DocumentId::from_uuid(address.row_id.0).expect("a row id");
    let mut revisions = Map::new();
    revisions.insert(id.to_string(), json!(before));
    let operands = [
        format!("document={id}"),
        format!("revisions={}", Value::Object(revisions)),
        "allow_dirty=true".to_string(),
    ];
    let why = refusal(run(&mut app, "restore_revisions", &operands));
    assert!(why.contains(HELD_REASON), "{why}");
    let state = app.document_state.row_drafts[&address].row.state;
    assert_eq!(state, LifecycleState::Released, "nothing changed");
}
