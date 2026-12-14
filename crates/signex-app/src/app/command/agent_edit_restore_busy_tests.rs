//! #3933: `restore_revisions` refuses, before anything changes and
//! `allow_dirty` or not, while an open footprint, symbol or block diagram
//! has work under way that no undo step holds; with nothing under way the
//! restore goes ahead as before.

use std::path::PathBuf;

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::document_id::DocumentId;

use super::queries::tests::app_with;
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::keymap::AppCommandId;

fn run(app: &mut Signex, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new("restore_revisions").expect("a valid id");
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &refs).expect("operands parse");
    app.run_operands_settled(&command, &args).0
}

/// `restore_revisions` of the document `id` back to `before`, with
/// `allow_dirty`: only the work under way can refuse it.
fn restore(app: &mut Signex, id: &str, before: u64) -> CommandOutcome {
    run(
        app,
        &[
            format!("document={id}"),
            format!("revisions={}", json!({ id: before })),
            "allow_dirty=true".to_string(),
        ],
    )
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

const FOOTPRINT: &str = "/lib/t.snxfpt";

/// A footprint file open in its editor, renamed after `before` as one undo
/// step; its id.
fn renamed_footprint() -> (Signex, String, u64) {
    use signex_library::{Footprint, FootprintFile};
    let mut app = app_with(&[]);
    let path = PathBuf::from(FOOTPRINT);
    let file = FootprintFile::from_footprint(Footprint::empty("T"));
    let id = DocumentId::from_uuid(file.file_uuid).expect("a file id");
    let editor = crate::app::FootprintDocument::new(path.clone(), file);
    app.document_state.footprint_editors.insert(path, editor);
    let before = signex_engine::latest_revision();
    footprint(&mut app).record_edit(None, |e| {
        e.draft.file.display_name = "Renamed".into();
        true
    });
    (app, id.to_string(), before)
}

fn footprint(app: &mut Signex) -> &mut crate::app::FootprintDocument {
    let path = PathBuf::from(FOOTPRINT);
    app.document_state.footprint_editors.get_mut(&path).unwrap()
}

/// The footprint's name and its undo depth: what a refused restore leaves.
fn footprint_now(app: &mut Signex) -> (String, usize) {
    let editor = footprint(app);
    let depth = editor.draft.history.undo_len();
    (editor.draft.file.display_name.clone(), depth)
}

/// The restore of the renamed footprint is refused with `want` after
/// `start` began work in its editor, and nothing changed.
fn footprint_refused(start: impl FnOnce(&mut crate::app::FootprintDocument), want: &str) {
    let (mut app, id, before) = renamed_footprint();
    start(footprint(&mut app));
    let held = footprint_now(&mut app);
    assert_eq!(held.0, "Renamed");
    let reason = refusal(restore(&mut app, &id, before));
    assert_eq!(reason, format!("t has {want}; nothing was changed"));
    assert_eq!(footprint_now(&mut app), held, "nothing changed");
}

#[test]
fn a_footprint_with_typed_text_is_not_restored() {
    footprint_refused(
        |editor| {
            let buffers = &mut editor.gui.state.numeric_buffers;
            buffers.insert("pad_size_x".into(), "1,5".into());
        },
        "text typed and not entered",
    );
}

#[test]
fn a_footprint_with_a_pending_tool_step_is_not_restored() {
    use crate::library::editor::footprint::ToolPending;
    use signex_sketch::id::SketchEntityId;
    footprint_refused(
        |editor| {
            let center = SketchEntityId::new();
            editor.gui.state.tool_pending = ToolPending::CircleCenter { center };
        },
        "a sketch tool step under way (press Esc to cancel it)",
    );
}

const PLACING: &str = "a track, arc or polygon being placed and not finished";

#[test]
fn a_footprint_with_pending_polygon_vertices_is_not_restored() {
    footprint_refused(
        |editor| editor.gui.state.place_polygon_vertices = vec![(0.0, 0.0), (2.0, 0.0)],
        PLACING,
    );
}

#[test]
fn a_footprint_with_a_track_or_an_arc_under_way_is_not_restored() {
    use crate::library::editor::footprint::state::PlaceArcPending;
    footprint_refused(|editor| editor.gui.state.track_first = Some((1.0, 1.0)), PLACING);
    footprint_refused(
        |editor| {
            let center = (0.0, 0.0);
            editor.gui.state.place_arc_pending = PlaceArcPending::Center { center };
        },
        PLACING,
    );
}

/// A value typed on the drawing closes unwritten when its target is gone.
#[test]
fn a_footprint_with_a_value_typed_on_the_drawing_is_not_restored() {
    use crate::library::editor::footprint::state::sketch_overlay::{ValueEdit, ValueTarget};
    use signex_sketch::id::ConstraintId;
    footprint_refused(
        |editor| {
            editor.gui.state.sketch_overlay.value_edit = Some(ValueEdit {
                target: ValueTarget::Constraint(ConstraintId::new()),
                buffer: "2.5".into(),
                invalid: false,
            });
        },
        "text typed and not entered",
    );
}

#[test]
fn a_footprint_with_a_pad_edit_waiting_for_an_answer_is_not_restored() {
    use crate::library::editor::footprint::state::pad_scope::CustomShapeChange;
    use signex_sketch::id::SketchEntityId;
    footprint_refused(
        |editor| {
            editor.gui.state.custom_shape_change = Some(Box::new(CustomShapeChange {
                pad_entity: SketchEntityId::new(),
                shape: signex_library::PadShape::Rect,
            }));
        },
        "a pad edit waiting for an answer",
    );
}

#[test]
fn a_footprint_with_a_move_or_align_dialog_open_is_not_restored() {
    use crate::library::editor::footprint::state::{AlignModal, MoveByModal};
    let want = "a Move or Align dialog open";
    footprint_refused(|editor| editor.gui.state.move_by_modal = Some(MoveByModal::default()), want);
    footprint_refused(|editor| editor.gui.state.align_modal = Some(AlignModal::default()), want);
}

#[test]
fn a_footprint_with_a_placement_dialog_open_is_not_restored() {
    use crate::library::editor::footprint::state::{PlacementInput, PlacementInputKind};
    footprint_refused(
        |editor| {
            editor.gui.state.placement_input = Some(PlacementInput {
                buffer: "2".into(),
                kind: PlacementInputKind::LineLength,
            });
        },
        "a placement dialog open",
    );
}

#[test]
fn a_footprint_with_nothing_under_way_is_restored() {
    let (mut app, id, before) = renamed_footprint();
    let answer = answered(restore(&mut app, &id, before));
    assert_eq!(answer["restored"], true, "{answer}");
    assert_ne!(footprint_now(&mut app).0, "Renamed", "back to the revision");
}

const SYMBOL: &str = "/lib/t.snxsym";

/// A symbol file open in its editor with a symbol added after `before` as
/// one undo step; its id.
fn grown_symbol() -> (Signex, String, u64) {
    use signex_library::{Symbol, SymbolFile};
    let mut app = app_with(&[]);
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
    let mut app = app_with(&[]);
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
    let group = app.document_state.block_diagrams.editors[&path].diagram.groups[0].id;
    let view = app.diagram_view_mut(&path);
    view.pick(Some(DiagramItem::Group(group)), false);
    view.drafts.insert(PropertyField::GroupName, "Typed".into());
    let key = DocumentKey::BlockDiagram(path.clone());
    let docs = &mut app.document_state;
    let restored = docs.restore_library_revision(&key, &mut app.library.editors, before);
    assert!(matches!(restored, Some(Ok(true))), "back to the revision");
    let diagram = app.document_state.block_diagrams.editors[&path].diagram.clone();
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
