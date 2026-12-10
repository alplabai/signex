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

/// A solve failure that is not a named conflict keeps the role change, so
/// the document must be marked unsaved and the pad row must follow.
#[test]
fn a_role_kept_after_a_non_conflict_solve_failure_marks_the_document_dirty() {
    use signex_sketch::constraint::{Constraint, ConstraintKind, DimTarget};
    use signex_sketch::id::ConstraintId;

    let plane = PlaneId::new();
    let (p1, p2) = (SketchEntityId::new(), SketchEntityId::new());
    let mut fp = Footprint::empty("bridge");
    fp.sketch = Some(SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        entities: vec![
            Entity::new(p1, plane, EntityKind::Point { x: 0.0, y: 0.0 }),
            Entity::new(p2, plane, EntityKind::Point { x: 1.0, y: 0.0 }),
        ],
        constraints: vec![
            Constraint {
                id: ConstraintId::new(),
                kind: ConstraintKind::Fixed { point: p1 },
                suppressed: false,
            },
            Constraint {
                id: ConstraintId::new(),
                kind: ConstraintKind::DistancePtPt {
                    p1,
                    p2,
                    target: DimTarget::Literal(5.0),
                },
                suppressed: false,
            },
        ],
        ..SketchData::default()
    });
    let mut editor = FootprintDocument::new(
        PathBuf::from("bridge.snxfpt"),
        FootprintFile::from_footprint(fp),
    );
    // No iterations allowed: the solve cannot converge, and that is not a
    // conflict, so the sketch is not reverted.
    editor.draft.content.sketch_solver.max_iters = 0;
    editor.set_dirty(false);

    send(
        &mut editor,
        M::SketchSetRole {
            id: p2,
            role: RoleTag::Pad,
        },
    );

    let kept = editor
        .primitive()
        .sketch
        .as_ref()
        .and_then(|s| s.entities.iter().find(|e| e.id == p2))
        .is_some_and(|e| e.pad.is_some());
    assert!(kept, "the failed solve was not reverted");
    assert!(editor.is_dirty(), "a kept edit marks the document unsaved");
    assert!(
        editor
            .draft
            .content
            .pads
            .iter()
            .any(|p| p.sketch_entity_id == Some(p2)),
        "the pad list mirrors the kept role"
    );
}
