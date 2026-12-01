//! Suppress and Unsuppress a constraint (mockup row 188, #2687), from the
//! constraint menu or the Properties constraint row's Suppressed check
//! box (`SketchFixMsg::ConstraintSuppressToggled`, sent here). Each is one undo step through `canvas_values::record_sketch_change`,
//! solved and baked like every sketch edit. Unsuppress that over-constrains
//! the sketch is reverted with its conflict named and records nothing, as
//! Make driving is. Footprint sketch only: on a board sketch it changes
//! nothing (`SketchHost::can_suppress_constraints`).

use signex_sketch::id::ConstraintId;

use super::canvas_values::record_sketch_change;
use crate::app::FootprintDocument;
use crate::library::editor::footprint::sketch_conflict::mutate_solve_or_revert;
use crate::library::editor::footprint::state::sketch_overlay::ValueTarget;

/// Suppress constraint `id` (`suppressed`) or switch it on again, as one
/// undo step. Nothing happens on a board sketch, for an unknown id, or for
/// the state the constraint already has.
pub(super) fn set(editor: &mut FootprintDocument, id: ConstraintId, suppressed: bool) {
    editor.gui.state.sketch_overlay.menu = None;
    if !editor.gui.state.sketch_host().can_suppress_constraints() {
        return;
    }
    let would_change = editor.primitive().sketch.as_ref().is_some_and(|s| {
        s.constraints
            .iter()
            .any(|c| c.id == id && c.suppressed != suppressed)
    });
    if !would_change {
        return;
    }
    let overlay = &mut editor.gui.state.sketch_overlay;
    if overlay.is_editing(ValueTarget::Constraint(id)) {
        overlay.value_edit = None;
    }
    record_sketch_change(editor, |state, content, fp| {
        mutate_solve_or_revert(state, content, fp, |fp| {
            if let Some(sketch) = fp.sketch.as_mut() {
                sketch.set_suppressed(id, suppressed);
            }
        })
    });
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use signex_library::FootprintFile;
    use signex_library::primitive::footprint::Footprint;
    use signex_sketch::SketchData;
    use signex_sketch::constraint::{Constraint, ConstraintKind, DimTarget};
    use signex_sketch::entity::{Entity, EntityKind};
    use signex_sketch::id::SketchEntityId;
    use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

    use super::*;
    use crate::library::editor::footprint::BoardBackdrop;
    use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit;
    use crate::library::editor::footprint::sketch_mode::{SketchCanvasMsg, SketchEdit};
    use crate::library::editor::footprint::updates::apply_footprint_primitive_edit;
    use crate::library::messages::FootprintEditorMsg;

    /// P1 fixed, P2 5 mm from it by `first`, the line horizontal; `second`
    /// asks for 7 mm and starts suppressed, so the sketch solves.
    fn fixture() -> (FootprintDocument, ConstraintId, ConstraintId) {
        let plane = PlaneId::new();
        let (p1, p2, line) = (
            SketchEntityId::new(),
            SketchEntityId::new(),
            SketchEntityId::new(),
        );
        let (first, second) = (ConstraintId::new(), ConstraintId::new());
        let distance = |id, mm: f64, suppressed| Constraint {
            id,
            kind: ConstraintKind::DistancePtPt {
                p1,
                p2,
                target: DimTarget::Literal(mm),
            },
            suppressed,
        };
        let mut fp = Footprint::empty("suppress");
        fp.sketch = Some(SketchData {
            planes: vec![Plane {
                id: plane,
                kind: PlaneKind::BoardTop,
            }],
            entities: vec![
                Entity::new(p1, plane, EntityKind::Point { x: 0.0, y: 0.0 }),
                Entity::new(p2, plane, EntityKind::Point { x: 5.0, y: 0.0 }),
                Entity::new(line, plane, EntityKind::Line { start: p1, end: p2 }),
            ],
            constraints: vec![
                Constraint {
                    id: ConstraintId::new(),
                    kind: ConstraintKind::Fixed { point: p1 },
                    suppressed: false,
                },
                Constraint {
                    id: ConstraintId::new(),
                    kind: ConstraintKind::Horizontal { line },
                    suppressed: false,
                },
                distance(first, 5.0, false),
                distance(second, 7.0, true),
            ],
            ..SketchData::default()
        });
        let mut editor = FootprintDocument::new(
            PathBuf::from("suppress.snxfpt"),
            FootprintFile::from_footprint(fp),
        );
        editor.with_parts(|state, content, primitive| {
            apply_sketch_edit(state, content, primitive, SketchEdit::ForceRebuild)
                .expect("solvable");
        });
        editor.set_dirty(false);
        (editor, first, second)
    }

    fn send(editor: &mut FootprintDocument, constraint: ConstraintId, suppressed: bool) {
        apply_footprint_primitive_edit(
            editor,
            FootprintEditorMsg::SketchCanvas(SketchCanvasMsg::SuppressionChanged {
                constraint,
                suppressed,
            }),
        );
    }

    fn suppressed(editor: &FootprintDocument, id: ConstraintId) -> bool {
        editor
            .primitive()
            .sketch
            .as_ref()
            .is_some_and(|s| s.is_suppressed(id))
    }

    #[test]
    fn suppress_and_unsuppress_are_one_undo_step_each() {
        let (mut editor, first, second) = fixture();
        let undo_before = editor.draft.history.undo_len();

        send(&mut editor, first, true);
        assert!(suppressed(&editor, first));
        assert_eq!(editor.draft.history.undo_len(), undo_before + 1);
        assert!(editor.is_dirty());

        assert!(editor.undo(), "the step undoes");
        assert!(!suppressed(&editor, first), "undo switches it on again");
        assert!(suppressed(&editor, second), "the other keeps its state");
        assert!(editor.redo(), "the step redoes");
        assert!(suppressed(&editor, first), "redo suppresses it again");

        send(&mut editor, first, false);
        assert!(!suppressed(&editor, first));
        assert_eq!(editor.draft.history.undo_len(), undo_before + 2);
    }

    /// Switching the 7 mm on clashes with the 5 mm: reverted, its conflict
    /// named, no step and no dirty flag.
    #[test]
    fn an_unsuppress_that_over_constrains_is_reverted() {
        let (mut editor, _, second) = fixture();
        let undo_before = editor.draft.history.undo_len();
        send(&mut editor, second, false);
        assert!(suppressed(&editor, second), "kept suppressed");
        assert_eq!(editor.draft.history.undo_len(), undo_before);
        assert!(!editor.is_dirty());
        assert!(!editor.gui.state.conflict.constraints().is_empty());
    }

    #[test]
    fn a_repeat_or_an_unknown_constraint_records_nothing() {
        let (mut editor, first, second) = fixture();
        let undo_before = editor.draft.history.undo_len();
        send(&mut editor, first, false);
        send(&mut editor, second, true);
        send(&mut editor, ConstraintId::new(), true);
        assert_eq!(editor.draft.history.undo_len(), undo_before);
        assert!(!editor.is_dirty());
    }

    /// Footprint sketch only: a board sketch changes nothing.
    #[test]
    fn a_board_sketch_does_not_suppress() {
        let (mut editor, first, _) = fixture();
        editor.gui.state.board_backdrop = Some(Arc::new(BoardBackdrop::default()));
        let undo_before = editor.draft.history.undo_len();
        send(&mut editor, first, true);
        assert!(!suppressed(&editor, first));
        assert_eq!(editor.draft.history.undo_len(), undo_before);
    }

    /// The flag goes into the saved file and comes back from it.
    #[test]
    fn a_suppressed_constraint_survives_save_and_reload() {
        let (mut editor, first, second) = fixture();
        send(&mut editor, first, true);
        let text = editor.draft.file.to_toml_string().expect("serialise");
        assert!(text.starts_with("format = \"snxfpt/1.8\"\n"), "{text}");
        let reopened = FootprintDocument::new(
            PathBuf::from("suppress.snxfpt"),
            FootprintFile::from_toml_str(&text).expect("reads"),
        );
        assert!(suppressed(&reopened, first));
        assert!(suppressed(&reopened, second));
    }
}
