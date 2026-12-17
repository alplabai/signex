//! #3931: `restore_revisions`'s `expect_revisions` refuses the whole call,
//! before anything changes and `allow_dirty` or not, when a document moved
//! past the revision the caller last saw; a document it does not name, or a
//! call without it, is put back as before.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};
use signex_i18n::RenderTranslatable;

use super::agent_edit_cross_sheet_tests::{apply_both, kid, top, two_sheets};
use super::queries::tests::{app_with, app_with_grid, path};
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::handlers::editing_commands::net_color_driver as fixture;
use crate::keymap::AppCommandId;
use crate::library::component_preview::{apply_inline_edit, test_row};
use crate::library::messages::EditorMsg;
use crate::library::state::{ComponentPreviewState, EditorAddress};
use signex_library::LifecycleState;
use signex_types::document_id::DocumentId;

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

/// An agent's junction on `sheet`, applied against its revision now.
fn junction_on(app: &mut Signex, sheet: &Path, at: i32) {
    let revision = revision(app, sheet);
    let edits = json!([{"id": "place_junction", "args": {"at": [at, at]}}]);
    let outcome = run(
        app,
        "apply_edits",
        &[
            format!("document={}", sheet.display()),
            format!("expect_revision={revision}"),
            format!("edits={edits}"),
        ],
    );
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
}

/// A sheet and a revision, as a `revisions` or `expect_revisions` entry.
fn named(sheet: &Path, revision: u64) -> (String, u64) {
    (sheet.display().to_string(), revision)
}

/// `{"<document>": revision, ..}` as operand text.
fn object(entries: &[(String, u64)]) -> String {
    let map: Map<String, Value> = (entries.iter())
        .map(|(document, revision)| (document.clone(), json!(revision)))
        .collect();
    Value::Object(map).to_string()
}

/// `restore_revisions` with `document` the first of `revisions`, and
/// `expect_revisions` when `expected` names any document.
fn restore(
    app: &mut Signex,
    revisions: &[(String, u64)],
    expected: &[(String, u64)],
    allow_dirty: bool,
) -> CommandOutcome {
    let mut operands = vec![
        format!("document={}", revisions[0].0),
        format!("revisions={}", object(revisions)),
    ];
    if !expected.is_empty() {
        operands.push(format!("expect_revisions={}", object(expected)));
    }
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

fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

/// The junctions of a sheet, the fixture's own at 10,0 left out.
fn junctions(app: &Signex, sheet: &Path) -> usize {
    let document = app.document_state.engines[sheet].document();
    (document.junctions.iter())
        .filter(|j| (j.position.x, j.position.y) != (10.0, 0.0))
        .count()
}

/// The stale reason names the document (`name`, its listed name: the file
/// stem), the revision seen and the one now.
fn names_stale(reason: &str, name: &str, seen: u64, now: u64) -> bool {
    reason.starts_with(&format!("{name}: "))
        && reason.contains(&format!(
            "the document changed since revision {seen} (it is at {now})"
        ))
        && reason.contains("Nothing was changed")
}

#[test]
fn a_sheet_that_moved_since_the_expected_revision_is_refused() {
    let mut app = app();
    let sheet = path(SHEET);
    let before = revision(&app, &sheet);
    junction_on(&mut app, &sheet, 20);
    let seen = revision(&app, &sheet);
    junction_on(&mut app, &sheet, 30);
    let now = revision(&app, &sheet);
    let outcome = restore(
        &mut app,
        &[named(&sheet, before)],
        &[named(&sheet, seen)],
        false,
    );
    let reason = refusal(outcome);
    assert!(names_stale(&reason, "a", seen, now), "{reason}");
    assert_eq!(junctions(&app, &sheet), 2, "nothing changed");
    assert_eq!(revision(&app, &sheet), now);
}

#[test]
fn allow_dirty_does_not_lift_the_expected_revision() {
    let mut app = app();
    let sheet = path(SHEET);
    let before = revision(&app, &sheet);
    junction_on(&mut app, &sheet, 20);
    let seen = revision(&app, &sheet);
    junction_on(&mut app, &sheet, 30);
    assert!(app.document_state.is_document_dirty(&sheet));
    let now = revision(&app, &sheet);
    let position = app.document_state.engines[&sheet].undo_position();
    let outcome = restore(
        &mut app,
        &[named(&sheet, before)],
        &[named(&sheet, seen)],
        true,
    );
    let reason = refusal(outcome);
    assert!(names_stale(&reason, "a", seen, now), "{reason}");
    assert_eq!(junctions(&app, &sheet), 2, "nothing changed");
    let engine = &app.document_state.engines[&sheet];
    assert_eq!((engine.revision(), engine.undo_position()), (now, position));
}

/// The person undoes the newest step after the confirm read the sheet: the
/// undo moves the sheet's revision, so the restore is refused as stale and
/// the undone step stays redoable.
#[test]
fn an_undo_after_the_confirm_refuses_the_restore_of_a_sheet() {
    let mut app = app();
    let sheet = path(SHEET);
    let before = revision(&app, &sheet);
    junction_on(&mut app, &sheet, 20);
    junction_on(&mut app, &sheet, 30);
    let seen = revision(&app, &sheet);
    assert!(app.apply_engine_undo(false), "the person undoes");
    let now = revision(&app, &sheet);
    assert_eq!(junctions(&app, &sheet), 1);
    let outcome = restore(
        &mut app,
        &[named(&sheet, before)],
        &[named(&sheet, seen)],
        true,
    );
    let reason = refusal(outcome);
    assert!(names_stale(&reason, "a", seen, now), "{reason}");
    assert_eq!(junctions(&app, &sheet), 1, "nothing changed");
    let engine = &app.document_state.engines[&sheet];
    assert_eq!(engine.revision(), now);
    assert!(engine.can_redo(), "the undone step is still redoable");
}

/// The same on a library document, which has no revision of its own: the
/// undone step is one the person can redo, which refuses the restore.
#[test]
fn an_undo_after_the_confirm_refuses_the_restore_of_a_library_document() {
    let (mut app, address, original, before) = edited_row();
    let seen = signex_engine::latest_revision();
    assert!(app.row_editor_mut(&address).unwrap().step_history(true));
    let state = |app: &Signex| app.document_state.row_drafts[&address].row.state;
    assert_eq!(state(&app), original, "the person undid the edit");
    let id = row_id(&address);
    let outcome = restore(&mut app, &[(id.clone(), before)], &[(id, seen)], true);
    let reason = refusal(outcome);
    assert!(reason.contains("a step the person undid"), "{reason}");
    // A row's undo moves no revision of its own: the stale check passes and
    // the redo check refuses. A reorder of the two would show here.
    assert!(!reason.contains("the document changed since"), "{reason}");
    assert_eq!(state(&app), original, "nothing changed");
    let draft = &app.document_state.row_drafts[&address];
    assert!(
        draft.history.can_redo(),
        "the undone step is still redoable"
    );
}

/// One stale sheet of two refuses the call: neither is put back.
#[test]
fn one_stale_document_among_several_refuses_them_all() {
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
    let seen = (revision(&app, &top), revision(&app, &kid));
    junction_on(&mut app, &kid, 40);
    let count =
        |app: &Signex, sheet: &Path| app.document_state.engines[sheet].document().junctions.len();
    let held = (count(&app, &top), count(&app, &kid));
    let now = (revision(&app, &top), revision(&app, &kid));
    let revisions = [named(&top, before.0), named(&kid, before.1)];
    let expected = [named(&top, seen.0), named(&kid, seen.1)];
    let reason = refusal(restore(&mut app, &revisions, &expected, true));
    assert!(names_stale(&reason, "child", seen.1, now.1), "{reason}");
    assert_eq!((count(&app, &top), count(&app, &kid)), held);
    assert_eq!((revision(&app, &top), revision(&app, &kid)), now);
}

/// A component row open in the editor, with one lifecycle edit made after
/// `before`, the revision source's value before the edit.
fn edited_row() -> (Signex, EditorAddress, LifecycleState, u64) {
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
    assert_ne!(app.document_state.row_drafts[&address].row.state, original);
    (app, address, original, before)
}

fn row_id(address: &EditorAddress) -> String {
    let id = DocumentId::from_uuid(address.row_id.0).expect("a row id");
    id.to_string()
}

/// A library document has no revision of its own: an edit after the revision
/// the caller saw refuses the call.
#[test]
fn a_library_document_edited_since_the_expected_revision_is_refused() {
    let (mut app, address, _, before) = edited_row();
    let id = row_id(&address);
    let outcome = restore(
        &mut app,
        &[(id.clone(), before)],
        &[(id.clone(), before)],
        true,
    );
    let reason = refusal(outcome);
    let stale = format!("the document changed since revision {before} (it is at ");
    assert!(reason.contains(&stale), "{reason}");
    assert!(reason.contains("Nothing was changed"), "{reason}");
    let state = app.document_state.row_drafts[&address].row.state;
    assert_eq!(state, LifecycleState::Released, "nothing changed");
}

/// The revision source moving for other documents does not make a library
/// document stale: only a step it holds does.
#[test]
fn a_library_document_seen_after_its_last_step_is_put_back() {
    let (mut app, address, original, before) = edited_row();
    let seen = signex_engine::latest_revision();
    signex_engine::next_revision();
    let id = row_id(&address);
    let outcome = restore(&mut app, &[(id.clone(), before)], &[(id, seen)], true);
    let answer = answered(outcome);
    assert_eq!(answer["restored"], true, "{answer}");
    let state = app.document_state.row_drafts[&address].row.state;
    assert_eq!(state, original, "back to the revision");
}

/// What `query_provenance` hands back for `sheet`, the read a caller makes
/// before the confirm: the document's id and path, and its revision.
fn provenance(app: &mut Signex, sheet: &Path) -> (String, String, u64) {
    // A query: answered the way the agent's provenance tests ask it.
    let document = format!("document={}", sheet.display());
    let answer = super::queries::tests::answer(app, "query_provenance", &[&document]);
    let entry = &answer["document"];
    let text = |key: &str| entry[key].as_str().expect("an id and a path").to_string();
    let revision = answer["revision"].as_u64().expect("a revision");
    (text("id"), text("path"), revision)
}

/// `restore_revisions` of the document keyed `key` back to `before`, with
/// `expected` (a JSON object) given as `expect_revisions` unchanged.
fn restore_expecting(app: &mut Signex, key: &str, before: u64, expected: &Value) -> CommandOutcome {
    let operands = [
        format!("document={key}"),
        format!("revisions={}", json!({ key: before })),
        format!("expect_revisions={expected}"),
        "allow_dirty=true".to_string(),
    ];
    run(app, "restore_revisions", &operands)
}

/// The id and the path `query_provenance` names a sheet by, and its
/// `revision`, go into `revisions` and `expect_revisions` unchanged: the
/// call goes ahead while the sheet is still at that revision, and is refused
/// once it moved.
#[test]
fn the_keys_query_provenance_hands_back_are_accepted_unchanged() {
    let mut app = app();
    let sheet = path(SHEET);
    for (round, by_id) in [(0, true), (1, false)] {
        let before = revision(&app, &sheet);
        junction_on(&mut app, &sheet, 20 + round);
        let (id, path_key, seen) = provenance(&mut app, &sheet);
        let key = if by_id { id } else { path_key };
        let expected = json!({ key.as_str(): seen });
        let answer = answered(restore_expecting(&mut app, &key, before, &expected));
        assert_eq!(answer["restored"], true, "{answer}");
        assert_eq!(junctions(&app, &sheet), 0, "back to the revision");
        junction_on(&mut app, &sheet, 40 + round);
        let now = revision(&app, &sheet);
        let reason = refusal(restore_expecting(&mut app, &key, before, &expected));
        assert!(names_stale(&reason, "a", seen, now), "{reason}");
        assert_eq!(junctions(&app, &sheet), 1, "nothing changed");
        // Back to no junction of the agent's for the next round.
        junction_on(&mut app, &sheet, 60 + round);
        let at = json!({ key.as_str(): revision(&app, &sheet) });
        answered(restore_expecting(&mut app, &key, before, &at));
    }
}

/// The `revisions` a restore answers, each document's revision now under the
/// name the call gave it, go back into `expect_revisions` unchanged: the next
/// call goes ahead while nothing moved, and is refused once the sheet moved.
#[test]
fn the_revisions_a_restore_answers_are_accepted_unchanged() {
    let mut app = app();
    let sheet = path(SHEET);
    let key = sheet.display().to_string();
    let before = revision(&app, &sheet);
    junction_on(&mut app, &sheet, 20);
    let first = answered(restore(&mut app, &[(key.clone(), before)], &[], true));
    let returned = first["revisions"].clone();
    let seen = returned[key.as_str()].as_u64().expect("a revision");
    assert_eq!(seen, revision(&app, &sheet), "{first}");
    // Nothing moved: the call goes ahead (to the revision it is at, a no-op).
    let second = answered(restore_expecting(&mut app, &key, seen, &returned));
    assert_eq!(second["revisions"], returned, "{second}");
    junction_on(&mut app, &sheet, 30);
    let now = revision(&app, &sheet);
    let reason = refusal(restore_expecting(&mut app, &key, before, &returned));
    assert!(names_stale(&reason, "a", seen, now), "{reason}");
    assert_eq!(junctions(&app, &sheet), 1, "nothing changed");
}

#[test]
fn a_restore_without_expect_revisions_puts_back_as_before() {
    let mut app = app();
    let sheet = path(SHEET);
    let before = revision(&app, &sheet);
    junction_on(&mut app, &sheet, 20);
    let answer = answered(restore(&mut app, &[named(&sheet, before)], &[], true));
    assert_eq!(answer["restored"], true, "{answer}");
    assert_eq!(junctions(&app, &sheet), 0, "back to the revision");
}

/// A sheet of `revisions` that `expect_revisions` leaves out is put back as
/// before; the one it names is checked.
#[test]
fn a_document_without_an_expected_revision_is_put_back_as_before() {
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
    junction_on(&mut app, &kid, 40);
    let count =
        |app: &Signex, sheet: &Path| app.document_state.engines[sheet].document().junctions.len();
    let held = (count(&app, &top), count(&app, &kid));
    let revisions = [named(&top, before.0), named(&kid, before.1)];
    let expected = [named(&top, revision(&app, &top))];
    let answer = answered(restore(&mut app, &revisions, &expected, true));
    assert_eq!(answer["restored"], true, "{answer}");
    assert_eq!(count(&app, &top), held.0 - 1);
    assert_eq!(count(&app, &kid), held.1 - 2);
}

#[test]
fn an_expected_document_not_in_revisions_is_a_usage_error() {
    let mut app = app();
    let (sheet, other) = (path(SHEET), path("b.snxsch"));
    let before = revision(&app, &sheet);
    junction_on(&mut app, &sheet, 20);
    let held = revision(&app, &sheet);
    let other_seen = revision(&app, &other);
    let outcome = restore(
        &mut app,
        &[named(&sheet, before)],
        &[named(&other, other_seen)],
        true,
    );
    let reason = refusal(outcome);
    assert!(
        reason.contains("`expect_revisions` names b, which is not in `revisions`"),
        "{reason}"
    );
    assert_eq!(junctions(&app, &sheet), 1, "nothing changed");
    assert_eq!(revision(&app, &sheet), held);
}

/// A usage error of `expect_revisions` on sheet a: the reason holds `want`,
/// and the sheet keeps its junction and its revision.
fn usage_error(expected: Value, want: &str) {
    let mut app = app();
    let sheet = path(SHEET);
    let before = revision(&app, &sheet);
    junction_on(&mut app, &sheet, 20);
    let held = revision(&app, &sheet);
    let key = sheet.display().to_string();
    let reason = refusal(restore_expecting(&mut app, &key, before, &expected));
    assert!(reason.contains(want), "{reason}");
    assert_eq!(junctions(&app, &sheet), 1, "nothing changed");
    assert_eq!(revision(&app, &sheet), held);
}

/// The same sheet keyed once by its id and once by its path is named twice.
#[test]
fn a_sheet_expected_by_id_and_by_path_is_named_twice() {
    let mut app = app();
    let sheet = path(SHEET);
    let (id, path_key, seen) = provenance(&mut app, &sheet);
    let before = revision(&app, &sheet);
    junction_on(&mut app, &sheet, 20);
    let held = revision(&app, &sheet);
    let expected = json!({ id.as_str(): seen, path_key.as_str(): seen });
    let reason = refusal(restore_expecting(&mut app, &path_key, before, &expected));
    assert!(
        reason.contains("`expect_revisions` names a twice; nothing was changed"),
        "{reason}"
    );
    assert_eq!(junctions(&app, &sheet), 1, "nothing changed");
    assert_eq!(revision(&app, &sheet), held);
}

/// A relative path is no key: a document id or an absolute path only.
#[test]
fn a_relative_expected_key_is_a_usage_error() {
    usage_error(
        json!({ "a.snxsch": 1 }),
        "`expect_revisions` key `a.snxsch`: a document id or an absolute path",
    );
}

#[test]
fn an_unknown_expected_id_is_a_usage_error() {
    let id = DocumentId::new().to_string();
    let want = format!("`expect_revisions` key `{id}`: no document has the id {id}");
    usage_error(json!({ id.as_str(): 1 }), &want);
}

/// A row whose history restarted after the confirm (a primitive bound in
/// the library, `RowDraft::restart_history`) has no step newer than the
/// expected revision, but it moved: the restore is refused as stale.
#[test]
fn a_row_whose_history_restarted_since_the_confirm_is_stale() {
    let (mut app, address, _, before) = edited_row();
    let seen = signex_engine::latest_revision();
    let draft = app.document_state.row_drafts.get_mut(&address).unwrap();
    draft.restart_history();
    library_restore_is_stale(&mut app, &row_id(&address), before, seen);
    let state = app.document_state.row_drafts[&address].row.state;
    assert_eq!(state, LifecycleState::Released, "nothing changed");
}

/// A re-bound symbol, footprint or simulation model drops the row's steps
/// (`RowHistory::drop_steps_stay_dirty`): stale too.
#[test]
fn a_row_whose_steps_were_dropped_since_the_confirm_is_stale() {
    let (mut app, address, _, before) = edited_row();
    let seen = signex_engine::latest_revision();
    let draft = app.document_state.row_drafts.get_mut(&address).unwrap();
    draft.history.drop_steps_stay_dirty();
    library_restore_is_stale(&mut app, &row_id(&address), before, seen);
    let state = app.document_state.row_drafts[&address].row.state;
    assert_eq!(state, LifecycleState::Released, "nothing changed");
}

/// "Reload saved version" opens the row again from the library, with a new
/// history (`apply_editor_reload`): stale.
#[test]
fn a_row_reloaded_since_the_confirm_is_stale() {
    let (mut app, address, original, before) = edited_row();
    let seen = signex_engine::latest_revision();
    let stored = app.document_state.row_drafts[&address].row.clone();
    app.open_row_editor(address.clone(), ComponentPreviewState::from_row(stored));
    library_restore_is_stale(&mut app, &row_id(&address), before, seen);
    let state = app.document_state.row_drafts[&address].row.state;
    assert_ne!(state, original, "nothing changed");
}

/// A block diagram closed and opened again after the confirm has lost its
/// steps: stale.
#[test]
fn a_block_diagram_opened_again_since_the_confirm_is_stale() {
    use crate::app::core::block_diagram_editor::BlockDiagramEditor;
    use signex_types::block_diagram::BlockDiagram;
    let mut app = app_with(&[]);
    let path = PathBuf::from("/work/t.snxblk");
    let editor = BlockDiagramEditor::created(BlockDiagram::new());
    let diagrams = &mut app.document_state.block_diagrams.editors;
    diagrams.insert(path.clone(), editor);
    let before = signex_engine::latest_revision();
    let editor = diagrams.get_mut(&path).unwrap();
    editor.record(editor.diagram.clone(), 10);
    editor.diagram.id = DocumentId::new();
    let id = editor.diagram.id;
    let seen = signex_engine::latest_revision();
    let reopened = BlockDiagramEditor::created(editor.diagram.clone());
    diagrams.insert(path.clone(), reopened);
    library_restore_is_stale(&mut app, &id.to_string(), before, seen);
    let editor = &app.document_state.block_diagrams.editors[&path];
    assert_eq!(editor.diagram.id, id, "nothing changed");
}

/// A symbol file closed and opened again after the confirm: its draft is new,
/// its steps gone, so the restore is refused as stale.
#[test]
fn a_symbol_file_opened_again_since_the_confirm_is_stale() {
    use crate::app::SymbolDocument;
    use signex_library::{Symbol, SymbolFile};
    let mut app = app_with(&[]);
    let path = PathBuf::from("/lib/t.snxsym");
    let file = SymbolFile::from_symbol(Symbol::empty("T"));
    let id = DocumentId::from_uuid(file.file_uuid).expect("a file id");
    let editors = &mut app.document_state.symbol_editors;
    editors.insert(path.clone(), SymbolDocument::new(path.clone(), file));
    let before = signex_engine::latest_revision();
    editors.get_mut(&path).unwrap().record_edit(None, |e| {
        e.draft.file.symbols.push(Symbol::empty("U1"));
        true
    });
    let seen = signex_engine::latest_revision();
    let file = editors[&path].draft.file.clone();
    editors.insert(path.clone(), SymbolDocument::new(path.clone(), file));
    library_restore_is_stale(&mut app, &id.to_string(), before, seen);
    let file = &app.document_state.symbol_editors[&path].draft.file;
    assert_eq!(file.symbols.len(), 2, "nothing changed");
}

/// A symbol file read before the confirm and not changed since is put back:
/// its draft revision is no newer than the revision the caller saw.
#[test]
fn a_symbol_file_seen_after_its_last_change_is_put_back() {
    use crate::app::SymbolDocument;
    use signex_library::{Symbol, SymbolFile};
    let mut app = app_with(&[]);
    let path = PathBuf::from("/lib/t.snxsym");
    let file = SymbolFile::from_symbol(Symbol::empty("T"));
    let id = DocumentId::from_uuid(file.file_uuid).expect("a file id");
    let editors = &mut app.document_state.symbol_editors;
    editors.insert(path.clone(), SymbolDocument::new(path.clone(), file));
    let before = signex_engine::latest_revision();
    editors.get_mut(&path).unwrap().record_edit(None, |e| {
        e.draft.file.symbols.push(Symbol::empty("U1"));
        true
    });
    let seen = signex_engine::latest_revision();
    let id = id.to_string();
    let outcome = restore(&mut app, &[(id.clone(), before)], &[(id, seen)], true);
    let answer = answered(outcome);
    assert_eq!(answer["restored"], true, "{answer}");
    let file = &app.document_state.symbol_editors[&path].draft.file;
    assert_eq!(file.symbols.len(), 1, "back to the revision");
}

/// The restore of the library document `id` back to `before`, expecting
/// `seen`, is refused as stale: the document moved after `seen`.
fn library_restore_is_stale(app: &mut Signex, id: &str, before: u64, seen: u64) {
    let key = id.to_string();
    let outcome = restore(app, &[(key.clone(), before)], &[(key, seen)], true);
    let reason = refusal(outcome);
    let stale = format!("the document changed since revision {seen} (it is at ");
    assert!(reason.contains(&stale), "{reason}");
    assert!(reason.contains("Nothing was changed"), "{reason}");
}
