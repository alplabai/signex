//! A refused Set Role, Make Pad from Profile or Unlink Corner Radius
//! records no undo step, keeps redo and leaves the document clean.

use std::path::PathBuf;

use signex_library::FootprintFile;
use signex_library::primitive::footprint::Footprint;
use signex_sketch::SketchData;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

use super::apply_footprint_primitive_edit as send;
use crate::app::FootprintDocument;
use crate::library::editor::footprint::sketch_dispatch::set_entity_role;
use crate::library::messages::{FootprintEditorMsg as M, RoleTag};

/// A footprint whose one Point is already a pad.
fn editor_with_a_pad_point() -> (FootprintDocument, SketchEntityId) {
    let plane = PlaneId::new();
    let id = SketchEntityId::new();
    let mut fp = Footprint::empty("bridge");
    fp.sketch = Some(SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        entities: vec![Entity::new(id, plane, EntityKind::Point { x: 0.0, y: 0.0 })],
        ..SketchData::default()
    });
    set_entity_role(&mut fp, id, RoleTag::Pad);
    let editor = FootprintDocument::new(
        PathBuf::from("bridge.snxfpt"),
        FootprintFile::from_footprint(fp),
    );
    (editor, id)
}

fn assert_left_no_trace(editor: &FootprintDocument) {
    assert_eq!(editor.draft.history.undo_len(), 0, "no undo step");
    assert_eq!(editor.draft.history.redo_len(), 1, "redo kept");
    assert!(!editor.is_dirty(), "document stays clean");
}

fn ready(editor: &mut FootprintDocument) {
    let spare = editor.begin_edit();
    editor.draft.history.redo_steps_mut().push(spare);
    editor.set_dirty(false);
}

#[test]
fn setting_the_role_an_entity_already_has_leaves_no_trace() {
    let (mut editor, id) = editor_with_a_pad_point();
    ready(&mut editor);
    send(
        &mut editor,
        M::SketchSetRole {
            id,
            role: RoleTag::Pad,
        },
    );
    assert_left_no_trace(&editor);
}

#[test]
fn a_refused_make_pad_from_profile_leaves_no_trace() {
    let (mut editor, _) = editor_with_a_pad_point();
    ready(&mut editor);
    send(&mut editor, M::SketchMakePadFromProfile);
    assert!(!editor.gui.state.solve_warnings.is_empty(), "refusal shown");
    assert_left_no_trace(&editor);
}

#[test]
fn unlinking_an_arc_no_pad_owns_leaves_no_trace() {
    let (mut editor, _) = editor_with_a_pad_point();
    ready(&mut editor);
    send(
        &mut editor,
        M::SketchUnlinkCornerRadius {
            arc_entity_id: SketchEntityId::new(),
        },
    );
    assert_left_no_trace(&editor);
}
