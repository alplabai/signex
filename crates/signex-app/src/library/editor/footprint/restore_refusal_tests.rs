//! #3933: `restore_revisions` refuses, before anything changes and
//! `allow_dirty` or not, while an open footprint has work under way that no
//! undo step holds; with nothing under way the restore goes ahead. The
//! symbol and block diagram cases are in
//! `app/command/agent_edit_restore_busy_tests.rs`, whose helpers run the
//! command here too.

use std::path::PathBuf;

use signex_library::{Footprint, FootprintFile};
use signex_sketch::id::{ConstraintId, SketchEntityId};
use signex_types::document_id::DocumentId;

use super::state::pad_scope::CustomShapeChange;
use super::state::sketch_overlay::{ValueEdit, ValueTarget};
use super::state::{
    AlignModal, MoveByModal, PlaceArcPending, PlacementInput, PlacementInputKind, ToolPending,
};
use crate::app::command::agent_edit_restore_busy_tests::{answered, empty_app, refusal, restore};
use crate::app::{FootprintDocument, Signex};

const FOOTPRINT: &str = "/lib/t.snxfpt";

/// A footprint file open in its editor, renamed after `before` as one undo
/// step; its id.
fn renamed_footprint() -> (Signex, String, u64) {
    let mut app = empty_app();
    let path = PathBuf::from(FOOTPRINT);
    let file = FootprintFile::from_footprint(Footprint::empty("T"));
    let id = DocumentId::from_uuid(file.file_uuid).expect("a file id");
    let editor = FootprintDocument::new(path.clone(), file);
    app.document_state.footprint_editors.insert(path, editor);
    let before = signex_engine::latest_revision();
    footprint(&mut app).record_edit(None, |e| {
        e.draft.file.display_name = "Renamed".into();
        true
    });
    (app, id.to_string(), before)
}

fn footprint(app: &mut Signex) -> &mut FootprintDocument {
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
fn footprint_refused(start: impl FnOnce(&mut FootprintDocument), want: &str) {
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
    footprint_refused(
        |editor| {
            let center = SketchEntityId::new();
            editor.gui.state.tool_pending = ToolPending::CircleCenter { center };
        },
        "a sketch tool step under way (press Esc to cancel it)",
    );
}

const PLACING: &str = "a track, arc or polygon being placed (press Esc to end it)";

#[test]
fn a_footprint_with_pending_polygon_vertices_is_not_restored() {
    footprint_refused(
        |editor| editor.gui.state.place_polygon_vertices = vec![(0.0, 0.0), (2.0, 0.0)],
        PLACING,
    );
}

#[test]
fn a_footprint_with_a_track_or_an_arc_under_way_is_not_restored() {
    footprint_refused(
        |editor| editor.gui.state.track_first = Some((1.0, 1.0)),
        PLACING,
    );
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
    let want = "a Move or Align dialog open";
    footprint_refused(
        |editor| editor.gui.state.move_by_modal = Some(MoveByModal::default()),
        want,
    );
    footprint_refused(
        |editor| editor.gui.state.align_modal = Some(AlignModal::default()),
        want,
    );
}

#[test]
fn a_footprint_with_a_placement_dialog_open_is_not_restored() {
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
