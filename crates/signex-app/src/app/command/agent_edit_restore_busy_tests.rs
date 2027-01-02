//! #3933: `restore_revisions` refuses, before anything changes and
//! `allow_dirty` or not, while an open symbol, block diagram or component row
//! has work under way that no undo step holds; with nothing under way the restore
//! goes ahead as before. The footprint cases reach the editor's state, so
//! they live in the footprint slice
//! (`library/editor/footprint/restore_refusal_tests.rs`) and run the command
//! through the helpers here.

use std::path::PathBuf;

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_library::LifecycleState;
use signex_types::document_id::DocumentId;
use signex_types::quantity::SiPrefix;

use super::queries::tests::app_with;
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::keymap::AppCommandId;
use crate::library::component_preview::{apply_inline_edit, test_row};
use crate::library::messages::EditorMsg;
use crate::library::state::{ComponentPreviewState, EditorAddress, PinMapInlineState};

/// An app with no sheet, built as the other restore tests build theirs.
pub(crate) fn empty_app() -> Signex {
    app_with(&[])
}

fn run(app: &mut Signex, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new("restore_revisions").expect("a valid id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

/// `restore_revisions` of the document `id` back to `before`, with
/// `allow_dirty`: only the work under way can refuse it.
pub(crate) fn restore(app: &mut Signex, id: &str, before: u64) -> CommandOutcome {
    run(
        app,
        &[
            format!("document={id}"),
            format!("revisions={}", json!({ id: before })),
            "allow_dirty=true".to_string(),
        ],
    )
}

pub(crate) fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

pub(crate) fn answered(outcome: CommandOutcome) -> Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

const SYMBOL: &str = "/lib/t.snxsym";

/// A symbol file open in its editor with a symbol added after `before` as
/// one undo step; its id.
fn grown_symbol() -> (Signex, String, u64) {
    use signex_library::{Symbol, SymbolFile};
    let mut app = empty_app();
    let path = PathBuf::from(SYMBOL);
    let file = SymbolFile::from_symbol(Symbol::empty("T"));
    let id = DocumentId::from_uuid(file.file_uuid).expect("a file id");
    let editor = crate::app::SymbolDocument::new(path.clone(), file);
    app.document_state.symbol_editors.insert(path, editor);
    let before = signex_engine::latest_revision();
    symbol(&mut app).record_edit(None, |e| {
        e.draft.file.symbols.push(Symbol::empty("U1"));
        true
    });
    (app, id.to_string(), before)
}

fn symbol(app: &mut Signex) -> &mut crate::app::SymbolDocument {
    let path = PathBuf::from(SYMBOL);
    app.document_state.symbol_editors.get_mut(&path).unwrap()
}

/// The symbols of the file and its undo depth.
fn symbol_now(app: &mut Signex) -> (usize, usize) {
    let editor = symbol(app);
    let depth = editor.draft.history.undo_len();
    (editor.draft.file.symbols.len(), depth)
}

fn symbol_refused(start: impl FnOnce(&mut crate::app::SymbolDocument), want: &str) {
    let (mut app, id, before) = grown_symbol();
    start(symbol(&mut app));
    let held = symbol_now(&mut app);
    assert_eq!(held.0, 2);
    let reason = refusal(restore(&mut app, &id, before));
    assert_eq!(reason, format!("t has {want}; nothing was changed"));
    assert_eq!(symbol_now(&mut app), held, "nothing changed");
}

#[test]
fn a_symbol_with_a_drag_under_way_is_not_restored() {
    symbol_refused(|editor| editor.draft.begin_move_run(), "a drag under way");
}

#[test]
fn a_symbol_with_a_polygon_draft_is_not_restored() {
    symbol_refused(
        |editor| editor.gui.polygon_vertices = vec![(0.0, 0.0), (2.54, 0.0)],
        "polygon vertices placed and not finished",
    );
}

#[test]
fn a_symbol_with_a_move_dialog_open_is_not_restored() {
    use crate::library::editor::move_by::MoveByModal;
    symbol_refused(
        |editor| editor.gui.move_by = Some(MoveByModal::default()),
        "a Move dialog open",
    );
}

#[test]
fn a_symbol_with_nothing_under_way_is_restored() {
    let (mut app, id, before) = grown_symbol();
    let answer = answered(restore(&mut app, &id, before));
    assert_eq!(answer["restored"], true, "{answer}");
    assert_eq!(symbol_now(&mut app).0, 1, "back to the revision");
}

const DIAGRAM: &str = "/work/t.snxblk";

/// A block diagram open in its tab with a group added after `before` as one
/// undo step; its id.
fn grown_diagram() -> (Signex, String, u64) {
    use crate::app::core::block_diagram_editor::BlockDiagramEditor;
    use signex_types::block_diagram::{BlockDiagram, BlockGroup};
    let mut app = empty_app();
    let path = PathBuf::from(DIAGRAM);
    let editor = BlockDiagramEditor::created(BlockDiagram::new());
    let id = editor.diagram.id;
    let diagrams = &mut app.document_state.block_diagrams.editors;
    diagrams.insert(path.clone(), editor);
    let before = signex_engine::latest_revision();
    let editor = diagrams.get_mut(&path).unwrap();
    editor.record(editor.diagram.clone(), 10);
    editor.diagram.groups.push(BlockGroup {
        id: uuid::Uuid::now_v7(),
        name: "Power".into(),
        color: None,
    });
    app.diagram_view_mut(&path);
    (app, id.to_string(), before)
}

/// The groups of the diagram and its undo depth.
fn diagram_now(app: &Signex) -> (usize, usize) {
    let editor = &app.document_state.block_diagrams.editors[&PathBuf::from(DIAGRAM)];
    (editor.diagram.groups.len(), editor.undo.len())
}

fn diagram_refused(
    start: impl FnOnce(&mut crate::app::block_diagram::BlockDiagramViewState),
    want: &str,
) {
    let (mut app, id, before) = grown_diagram();
    start(app.diagram_view_mut(&PathBuf::from(DIAGRAM)));
    let held = diagram_now(&app);
    assert_eq!(held.0, 1);
    let reason = refusal(restore(&mut app, &id, before));
    assert_eq!(reason, format!("t has {want}; nothing was changed"));
    assert_eq!(diagram_now(&app), held, "nothing changed");
}

/// Typed Properties text is kept by no step, and the restore's prune drops
/// it once the selection loses an item.
#[test]
fn a_block_diagram_with_typed_text_is_not_restored() {
    use crate::app::block_diagram::PropertyField;
    diagram_refused(
        |view| {
            view.drafts.insert(PropertyField::GroupName, "Typed".into());
        },
        "text typed and not entered",
    );
}

/// What the refusal guards: a restore that took the selected group away
/// would drop the text typed for it. The work check is bypassed here by
/// putting the diagram back and pruning its view as `restore_one` does.
#[test]
fn a_restore_without_the_check_drops_the_typed_block_diagram_text() {
    use crate::app::block_diagram::{DiagramItem, PropertyField};
    use crate::app::document::DocumentKey;
    let (mut app, _, before) = grown_diagram();
    let path = PathBuf::from(DIAGRAM);
    let group = app.document_state.block_diagrams.editors[&path]
        .diagram
        .groups[0]
        .id;
    let view = app.diagram_view_mut(&path);
    view.pick(Some(DiagramItem::Group(group)), false);
    view.drafts.insert(PropertyField::GroupName, "Typed".into());
    let key = DocumentKey::BlockDiagram(path.clone());
    let restored = (app.document_state).restore_library_revision(&key, before);
    assert!(matches!(restored, Some(Ok(true))), "back to the revision");
    let diagram = app.document_state.block_diagrams.editors[&path]
        .diagram
        .clone();
    let view = app.diagram_view_mut(&path);
    view.prune(&diagram);
    assert!(view.selection.is_empty(), "the group is gone");
    assert!(view.drafts.is_empty(), "the typed text is dropped");
}

#[test]
fn a_block_diagram_with_a_connection_half_made_is_not_restored() {
    use signex_types::block_diagram::Endpoint;
    diagram_refused(
        |view| {
            let block = uuid::Uuid::now_v7();
            view.connect_from = Some(Endpoint { block, port: None });
        },
        "a connection half made",
    );
}

#[test]
fn a_block_diagram_with_nothing_under_way_is_restored() {
    let (mut app, id, before) = grown_diagram();
    let answer = answered(restore(&mut app, &id, before));
    assert_eq!(answer["restored"], true, "{answer}");
    assert_eq!(diagram_now(&app).0, 0, "back to the revision");
}

/// A component row open in its editor and released after `before` as one
/// undo step; its address and id.
fn released_row() -> (Signex, EditorAddress, String, u64) {
    let mut app = empty_app();
    let row = test_row();
    let id = DocumentId::from_uuid(row.row_id).expect("a row id");
    let address = EditorAddress::new(
        PathBuf::from("/lib/t.snxlib"),
        "t".into(),
        signex_library::RowId::from_uuid(row.row_id),
    );
    app.open_row_editor(address.clone(), ComponentPreviewState::from_row(row));
    let before = signex_engine::latest_revision();
    edit_row(
        &mut app,
        &address,
        EditorMsg::SetLifecycle(LifecycleState::Released),
    );
    (app, address, id.to_string(), before)
}

fn edit_row(app: &mut Signex, address: &EditorAddress, edit: EditorMsg) {
    let mut editor = app.row_editor_mut(address).expect("open");
    apply_inline_edit(&mut editor, edit);
}

fn row_state(app: &Signex, address: &EditorAddress) -> LifecycleState {
    app.document_state.row_drafts[address].row.state
}

/// Text that does not parse yet is in no step, and the restore drops it.
#[test]
fn a_component_row_with_typed_text_is_not_restored() {
    let (mut app, address, id, before) = released_row();
    let editor = app.row_editor_mut(&address).expect("open");
    let typed = &mut editor.gui.params_edit_buf;
    typed.insert("r".into(), "4.".into());
    let reason = refusal(restore(&mut app, &id, before));
    let want = "has text typed and not entered; nothing was changed";
    assert!(reason.ends_with(want), "{reason}");
    assert_eq!(row_state(&app, &address), LifecycleState::Released);
    let editor = app.row_editor(&address).expect("open");
    assert_eq!(editor.gui.params_edit_buf["r"], "4.", "the text is kept");
}

/// An SI prefix picked with no number typed and an open pin-map override are
/// no typed text, so they do not refuse the restore. They were set against
/// the row before it: kept, they would be applied to the row put back.
#[test]
fn a_restored_component_row_forgets_a_picked_prefix_and_an_open_override() {
    let (mut app, address, id, before) = released_row();
    let pin = "1".to_string();
    edit_row(
        &mut app,
        &address,
        EditorMsg::PinMapOpenOverrideEdit(pin.clone()),
    );
    let value = "7".to_string();
    edit_row(
        &mut app,
        &address,
        EditorMsg::PinMapOverrideBufChanged { pin, value },
    );
    let picked = EditorMsg::ParamPrefixPicked {
        name: "r".into(),
        unit: "ohm".into(),
        prefix: SiPrefix::Kilo,
        slot: None,
    };
    edit_row(&mut app, &address, picked);
    let view = app.row_editor(&address).expect("open").gui;
    assert!(view.params_edit_buf.is_empty(), "nothing typed");
    assert_eq!(view.params_prefix.get("r"), Some(&SiPrefix::Kilo));
    assert_eq!(view.pin_map_state.override_buf, "7");

    let answer = answered(restore(&mut app, &id, before));
    assert_eq!(answer["restored"], true, "{answer}");
    assert_ne!(row_state(&app, &address), LifecycleState::Released);
    let view = app.row_editor(&address).expect("open").gui;
    assert!(view.params_prefix.is_empty(), "the prefix is forgotten");
    assert_eq!(view.pin_map_state, PinMapInlineState::default());
}
