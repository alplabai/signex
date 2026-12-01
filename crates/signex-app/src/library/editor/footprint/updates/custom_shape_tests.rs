//! Mockup row 219: a shape pick on a profile pad asks before the outline is
//! replaced.

use std::path::PathBuf;

use signex_library::{Footprint, FootprintFile, PadShape as LibPadShape};
use signex_sketch::Solver;
use signex_sketch::attr::{CustomPadShape, PadShape};
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;
use signex_sketch::parameter::resolve;
use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
use signex_sketch::sketch::SketchData;

use super::*;
use crate::library::editor::footprint::updates::apply_footprint_primitive_edit;
use crate::library::messages::{FootprintEditorMsg, RoleTag};

/// An editor whose one pad is the L-shaped profile `(0,0) (3,0) (3,1) (1,1)
/// (1,3) (0,3)`, which bakes as a custom pad; the pad's point is returned.
fn l_shaped_profile_pad() -> (FootprintDocument, SketchEntityId) {
    let plane = PlaneId::new();
    let mut sketch = SketchData::default();
    sketch.planes.push(Plane {
        id: plane,
        kind: PlaneKind::BoardTop,
    });
    let mut add = |kind| {
        let id = SketchEntityId::new();
        sketch.entities.push(Entity::new(id, plane, kind));
        id
    };
    let corners = [
        (0.0, 0.0),
        (3.0, 0.0),
        (3.0, 1.0),
        (1.0, 1.0),
        (1.0, 3.0),
        (0.0, 3.0),
    ];
    let points: Vec<_> = corners
        .iter()
        .map(|&(x, y)| add(EntityKind::Point { x, y }))
        .collect();
    let edges: Vec<_> = (0..corners.len())
        .map(|i| {
            add(EntityKind::Line {
                start: points[i],
                end: points[(i + 1) % points.len()],
            })
        })
        .collect();
    let params = resolve(&sketch.parameters).unwrap();
    let solve = Solver::default().solve(&sketch, &params).unwrap();
    let mut fp = Footprint::empty("t");
    fp.sketch = Some(sketch);
    let mut editor =
        FootprintDocument::new(PathBuf::from("t.snxfpt"), FootprintFile::from_footprint(fp));
    editor.draft.content.last_solve = Some(solve);
    apply_footprint_primitive_edit(
        &mut editor,
        FootprintEditorMsg::SketchProfileRolePicked {
            seed: edges[0],
            role: RoleTag::Pad,
        },
    );
    let centre = editor
        .primitive()
        .sketch
        .as_ref()
        .unwrap()
        .entities
        .iter()
        .find(|e| e.pad.is_some())
        .map(|e| e.id)
        .expect("the profile took the pad role");
    editor.draft.content.pads[0].sketch_entity_id = Some(centre);
    (editor, centre)
}

#[test]
fn a_shape_pick_on_a_profile_pad_waits_and_keep_leaves_the_outline() {
    let (mut editor, _) = l_shaped_profile_pad();
    assert!(matches!(
        editor.draft.content.pads[0].shape,
        LibPadShape::Custom(_)
    ));
    let before = editor.primitive().clone();

    let held = hold_custom_shape_change(Some(&mut editor), 0, &LibPadShape::Round);

    assert!(held, "the pick waits for the answer");
    assert!(editor.gui.state.custom_shape_change.is_some());
    assert!(matches!(
        editor.draft.content.pads[0].shape,
        LibPadShape::Custom(_)
    ));

    apply(&mut editor, false);

    assert!(editor.gui.state.custom_shape_change.is_none());
    assert_eq!(*editor.primitive(), before, "Keep changes nothing");
    assert!(matches!(
        editor.draft.content.pads[0].shape,
        LibPadShape::Custom(_)
    ));
}

#[test]
fn replace_gives_the_pad_the_picked_shape_in_one_undo_step() {
    let (mut editor, centre) = l_shaped_profile_pad();
    let before = editor.primitive().sketch.clone();
    let steps = editor.draft.history.undo_len();
    assert!(hold_custom_shape_change(
        Some(&mut editor),
        0,
        &LibPadShape::Round
    ));

    apply(&mut editor, true);

    let sketch = editor.primitive().sketch.as_ref().unwrap();
    let attr = sketch
        .entities
        .iter()
        .find(|e| e.id == centre)
        .and_then(|e| e.pad.as_ref())
        .expect("the pad stays");
    assert_eq!(attr.shape, PadShape::Round);
    assert!(!matches!(
        attr.shape,
        PadShape::Custom(CustomPadShape::SketchProfile { .. })
    ));
    assert_eq!(editor.primitive().pads[0].shape, LibPadShape::Round);
    assert_eq!(editor.draft.history.undo_len(), steps + 1, "one undo step");
    assert!(editor.undo());
    assert_eq!(editor.primitive().sketch, before);
}

/// Mockup row 219 (Caner 2026-11-28): Replace outline never deletes the old
/// profile; its lines stay in the sketch as unassigned geometry.
#[test]
fn replace_keeps_the_old_profile_lines_as_unassigned_geometry() {
    let (mut editor, _) = l_shaped_profile_pad();
    let lines = |editor: &FootprintDocument| {
        editor
            .primitive()
            .sketch
            .as_ref()
            .unwrap()
            .entities
            .iter()
            .filter(|e| matches!(e.kind, EntityKind::Line { .. }))
            .map(|e| e.id)
            .collect::<Vec<_>>()
    };
    let before = lines(&editor);
    assert_eq!(before.len(), 6);
    assert!(hold_custom_shape_change(
        Some(&mut editor),
        0,
        &LibPadShape::Round
    ));

    apply(&mut editor, true);

    assert_eq!(lines(&editor), before, "every line of the profile stays");
    let sketch = editor.primitive().sketch.as_ref().unwrap();
    assert!(
        sketch
            .entities
            .iter()
            .filter(|e| matches!(e.kind, EntityKind::Line { .. }))
            .all(|e| e.pad.is_none() && e.courtyard.is_none() && e.silk.is_none()),
        "and none of them has a role"
    );
}

/// Replace follows the pad, not its place in the list: a pad inserted ahead
/// of it between the pick and the answer does not take the shape.
#[test]
fn replace_gives_the_shape_to_the_picked_pad_after_the_list_reorders() {
    let (mut editor, centre) = l_shaped_profile_pad();
    assert!(hold_custom_shape_change(
        Some(&mut editor),
        0,
        &LibPadShape::Round
    ));
    let mut ahead = editor.draft.content.pads[0].clone();
    ahead.sketch_entity_id = None;
    editor.draft.content.pads.insert(0, ahead);

    apply(&mut editor, true);

    let attr = editor
        .primitive()
        .sketch
        .as_ref()
        .unwrap()
        .entities
        .iter()
        .find(|e| e.id == centre)
        .and_then(|e| e.pad.as_ref())
        .expect("the pad stays");
    assert_eq!(attr.shape, PadShape::Round, "the picked pad got the shape");
}

/// An undo between the pick and Replace takes the pad away: the pick drops
/// and nothing is written or recorded.
#[test]
fn an_undo_between_the_pick_and_replace_drops_the_pick() {
    let (mut editor, _) = l_shaped_profile_pad();
    assert!(hold_custom_shape_change(
        Some(&mut editor),
        0,
        &LibPadShape::Round
    ));
    assert!(editor.undo(), "the role pick is undone: the pad is gone");
    assert!(editor.draft.content.pads.is_empty());
    let sketch = editor.primitive().sketch.clone();
    let steps = editor.draft.history.undo_len();

    apply(&mut editor, true);

    assert!(editor.gui.state.custom_shape_change.is_none());
    assert_eq!(editor.primitive().sketch, sketch, "nothing written");
    assert_eq!(editor.draft.history.undo_len(), steps, "nothing recorded");
}

#[test]
fn a_pad_that_is_no_profile_pad_takes_a_shape_pick_at_once() {
    let mut fp = Footprint::empty("plain");
    fp.pads.push(signex_library::Pad {
        number: "1".into(),
        ..signex_library::Pad::default()
    });
    let mut editor =
        FootprintDocument::new(PathBuf::from("p.snxfpt"), FootprintFile::from_footprint(fp));

    assert!(!hold_custom_shape_change(
        Some(&mut editor),
        0,
        &LibPadShape::Oval
    ));
    assert!(editor.gui.state.custom_shape_change.is_none());
}
