//! Footprint sketch updates — values on the drawing, the constraint and
//! pattern menus, and instance suppression (mockup row 187, mockup row 188, mockup row 191), on both
//! hosts (a board sketch runs the same editor).
//!
//! The overlay messages (open, type, close) are UI state and record no
//! undo step. An edit that changes the sketch (a value written, a
//! constraint or pattern deleted, an instance suppressed) is one undo step
//! through `record_edit`, solved and baked like every sketch edit; one the
//! solver rejects as over-constrained is reverted, its conflict named, and
//! leaves no step and no dirty flag behind.

use crate::library::editor::footprint::state::FootprintContent;
use signex_library::primitive::footprint::Footprint;
use signex_sketch::SketchError;
use signex_sketch::array::ArrayId;
use signex_sketch::constraint::{ConstraintKind, DimTarget};
use signex_sketch::id::{ConstraintId, SketchEntityId};

use crate::app::FootprintDocument;
use crate::library::editor::footprint::sketch_conflict::mutate_solve_or_revert;
use crate::library::editor::footprint::sketch_dispatch::{apply_sketch_edit, report_solve_failure};
use crate::library::editor::footprint::sketch_mode::{SketchCanvasMsg, SketchEdit, value_edit};
use crate::library::editor::footprint::state::sketch_overlay::{
    CanvasMenu, MenuTarget, PatternField, ValueEdit, ValueTarget,
};
use crate::library::editor::footprint::state::{FootprintEditorState, SketchTool};
use crate::library::messages::FootprintEditorMsg;

pub(in crate::library::editor::footprint::updates) fn apply(
    editor: &mut FootprintDocument,
    msg: SketchCanvasMsg,
) {
    match msg {
        SketchCanvasMsg::ValueEditOpened(target) => open_value_edit(editor, target),
        SketchCanvasMsg::ValueTyped(ch) => edit_buffer(editor, |b| value_edit::typed(b, ch)),
        SketchCanvasMsg::ValueErased => edit_buffer(editor, |b| {
            let mut next = b.to_string();
            next.pop().map(|_| next)
        }),
        SketchCanvasMsg::ValueCommitted => commit_value(editor),
        SketchCanvasMsg::ValueEditCancelled => editor.gui.state.sketch_overlay.value_edit = None,
        SketchCanvasMsg::ConstraintMenuOpened { constraint, x, y } => {
            open_menu(editor, MenuTarget::Constraint(constraint), x, y)
        }
        SketchCanvasMsg::PatternMenuOpened { array, x, y } => {
            editor.gui.state.sketch_overlay.selected_pattern = Some(array);
            open_menu(editor, MenuTarget::Pattern(array), x, y)
        }
        SketchCanvasMsg::MenuClosed => editor.gui.state.sketch_overlay.menu = None,
        SketchCanvasMsg::ConstrainedEntitiesSelected(id) => {
            let ids = constrained_entities(editor, id);
            select_entities(editor, ids)
        }
        SketchCanvasMsg::ConflictsShown(_) => show_conflicts(editor),
        SketchCanvasMsg::SuppressionChanged {
            constraint,
            suppressed,
        } => super::suppress::set(editor, constraint, suppressed),
        SketchCanvasMsg::ConstraintDeleted(id) => delete_constraint(editor, id),
        SketchCanvasMsg::ParameterRequested(id) => request_parameter(editor, id),
        SketchCanvasMsg::PatternSelected(array) => select_pattern(editor, array),
        SketchCanvasMsg::PatternDeleted(array) => delete_pattern(editor, array),
        SketchCanvasMsg::InstanceSuppressionToggled { array, i, j } => {
            toggle_instance(editor, array, i, j)
        }
    }
    editor.gui.canvas_cache.clear();
}

/// Run `change` on the sketch as one undo step. Returns whether the
/// sketch changed (a rejected or empty change records nothing).
pub(super) fn record_sketch_change(
    editor: &mut FootprintDocument,
    change: impl FnOnce(
        &mut FootprintEditorState,
        &mut FootprintContent,
        &mut Footprint,
    ) -> Result<(), SketchError>,
) -> bool {
    editor.record_edit(None, |editor| {
        let before = editor.primitive().sketch.clone();
        let result = editor.with_parts(change);
        if let Err(error) = &result {
            report_solve_failure(&mut editor.gui.state, error);
        }
        let changed = editor.primitive().sketch != before;
        if changed {
            editor.mark_dirty();
        }
        changed
    })
}

/// The sketch, if the footprint has one.
fn sketch(editor: &FootprintDocument) -> Option<&signex_sketch::SketchData> {
    editor.primitive().sketch.as_ref()
}

fn open_value_edit(editor: &mut FootprintDocument, target: ValueTarget) {
    let shown = sketch(editor).and_then(|s| match target {
        ValueTarget::Constraint(id) => {
            let constraint = s.constraints.iter().find(|c| c.id == id)?;
            value_edit::constraint_buffer(&editor.gui.state.shown_constraint(&constraint.kind))
        }
        ValueTarget::Pattern(_, field) => value_edit::initial_buffer(target, s).map(|stored| {
            editor
                .gui
                .state
                .shown_pattern_expr(field, &stored)
                .into_owned()
        }),
    });
    let Some(buffer) = shown else {
        return;
    };
    // A reference (driven) dimension measures; its value is not edited.
    if let ValueTarget::Constraint(id) = target
        && sketch(editor).is_some_and(|s| s.is_driven(id))
    {
        return;
    }
    let overlay = &mut editor.gui.state.sketch_overlay;
    overlay.menu = None;
    if let ValueTarget::Pattern(array, _) = target {
        overlay.selected_pattern = Some(array);
    }
    overlay.value_edit = Some(ValueEdit {
        target,
        buffer,
        invalid: false,
    });
}

/// Replace the open edit's text with `next(text)`, when it gives one.
fn edit_buffer(editor: &mut FootprintDocument, next: impl FnOnce(&str) -> Option<String>) {
    if let Some(edit) = editor.gui.state.sketch_overlay.value_edit.as_mut()
        && let Some(buffer) = next(&edit.buffer)
    {
        edit.buffer = buffer;
        edit.invalid = false;
    }
}

/// What a committed edit writes.
enum ValueWrite {
    /// What was entered is what the dimension already shows: no edit.
    Unchanged,
    Constraint(ConstraintId, DimTarget),
    Pattern(ArrayId, PatternField, String),
}

/// Whether the edited value still exists (an undo may have removed it).
fn target_exists(editor: &FootprintDocument, target: ValueTarget) -> bool {
    sketch(editor).is_some_and(|s| match target {
        ValueTarget::Constraint(id) => s.constraints.iter().any(|c| c.id == id),
        ValueTarget::Pattern(array, _) => s.arrays.iter().any(|a| a.id == array),
    })
}

/// The write the edit's text stands for; `None` when the text does not
/// read as a value for its target.
fn prepared_write(editor: &FootprintDocument, edit: &ValueEdit) -> Option<ValueWrite> {
    let sketch = sketch(editor)?;
    match edit.target {
        ValueTarget::Constraint(id) => {
            let constraint = sketch.constraints.iter().find(|c| c.id == id)?;
            let params = value_edit::resolved_params(sketch, &editor.draft.content);
            let typed =
                value_edit::parse_constraint_buffer(&edit.buffer, &constraint.kind, &params)?;
            if editor
                .gui
                .state
                .retypes_shown_angle(&constraint.kind, &typed, &params)
            {
                return Some(ValueWrite::Unchanged);
            }
            let target = editor.gui.state.stored_target(&constraint.kind, typed);
            Some(ValueWrite::Constraint(id, target))
        }
        ValueTarget::Pattern(array, field) => {
            let typed = edit.buffer.trim();
            if !value_edit::pattern_value_ok(sketch, field, typed) {
                return None;
            }
            let state = &editor.gui.state;
            let stored = value_edit::initial_buffer(edit.target, sketch).unwrap_or_default();
            let params = value_edit::resolved_params(sketch, &editor.draft.content);
            if state.retypes_shown_pattern(field, &stored, typed, &params) {
                return Some(ValueWrite::Unchanged);
            }
            let write = state.stored_pattern_expr(field, typed);
            Some(ValueWrite::Pattern(array, field, write))
        }
    }
}

fn write_value(fp: &mut Footprint, write: &ValueWrite) {
    let Some(sketch) = fp.sketch.as_mut() else {
        return;
    };
    match write {
        ValueWrite::Unchanged => {}
        ValueWrite::Constraint(id, new_target) => {
            let Some(constraint) = sketch.constraints.iter_mut().find(|c| c.id == *id) else {
                return;
            };
            if let ConstraintKind::DistancePtPt { target, .. }
            | ConstraintKind::DistancePtLine { target, .. }
            | ConstraintKind::DistancePtCircle { target, .. }
            | ConstraintKind::Angle { target, .. } = &mut constraint.kind
            {
                *target = new_target.clone();
            }
        }
        ValueWrite::Pattern(array, field, expr) => {
            if let Some(a) = sketch.arrays.iter_mut().find(|a| a.id == *array) {
                field.set_expr(&mut a.kind, expr);
            }
        }
    }
}

/// Enter: write the value as one undo step and solve. Unreadable text
/// keeps the edit open, marked; a gone target just closes it.
fn commit_value(editor: &mut FootprintDocument) {
    let Some(edit) = editor.gui.state.sketch_overlay.value_edit.clone() else {
        return;
    };
    if !target_exists(editor, edit.target) {
        editor.gui.state.sketch_overlay.value_edit = None;
        return;
    }
    let Some(write) = prepared_write(editor, &edit) else {
        if let Some(open) = editor.gui.state.sketch_overlay.value_edit.as_mut() {
            open.invalid = true;
        }
        return;
    };
    editor.gui.state.sketch_overlay.value_edit = None;
    if matches!(write, ValueWrite::Unchanged) {
        return;
    }
    record_sketch_change(editor, |state, content, fp| {
        mutate_solve_or_revert(state, content, fp, |fp| write_value(fp, &write))
    });
}

fn open_menu(editor: &mut FootprintDocument, target: MenuTarget, x: f32, y: f32) {
    let overlay = &mut editor.gui.state.sketch_overlay;
    overlay.value_edit = None;
    overlay.menu = Some(CanvasMenu { target, x, y });
}

/// The entities constraint `id` names.
fn constrained_entities(editor: &FootprintDocument, id: ConstraintId) -> Vec<SketchEntityId> {
    sketch(editor)
        .and_then(|s| s.constraints.iter().find(|c| c.id == id))
        .map(|c| c.kind.entity_refs())
        .unwrap_or_default()
}

/// Every entity of the conflict: those the conflicting constraints name,
/// and those a rejected edit's constraint named before it was reverted.
fn conflict_entities(editor: &FootprintDocument) -> Vec<SketchEntityId> {
    let Some(sketch) = sketch(editor) else {
        return Vec::new();
    };
    let conflicts = value_edit::conflicting_constraints(&editor.gui.state, &editor.draft.content);
    let mut ids: Vec<SketchEntityId> = Vec::new();
    let named = sketch
        .constraints
        .iter()
        .filter(|c| conflicts.contains(&c.id))
        .flat_map(|c| c.kind.entity_refs());
    let rejected = editor.gui.state.conflict.entities(sketch);
    for id in named.chain(rejected) {
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    ids
}

/// Room left around what Show conflicts frames, in mm, so a lone point is
/// not zoomed to the limit.
const FRAME_MARGIN_MM: f64 = 1.0;

/// Show conflicts (mockup row 188, #3015): select the entities of every
/// constraint in the conflict and frame them. Nothing in conflict, nothing
/// happens (the menu row is greyed then).
fn show_conflicts(editor: &mut FootprintDocument) {
    let ids = conflict_entities(editor);
    if ids.is_empty() {
        editor.gui.state.sketch_overlay.menu = None;
        return;
    }
    let frame = sketch(editor)
        .and_then(|s| s.extent_mm(&ids))
        .map(|(x0, y0, x1, y1)| {
            let m = FRAME_MARGIN_MM;
            (x0 - m, y0 - m, x1 + m, y1 + m)
        });
    select_entities(editor, ids);
    if let Some(frame) = frame {
        editor.gui.state.sketch_overlay.frame_mm = Some(frame);
        editor.gui.state.fit_pending = true;
    }
}

fn select_entities(editor: &mut FootprintDocument, ids: Vec<SketchEntityId>) {
    editor.gui.state.sketch_overlay.menu = None;
    super::ui::apply(editor, FootprintEditorMsg::SketchSelectMany(ids));
}

fn delete_constraint(editor: &mut FootprintDocument, id: ConstraintId) {
    let overlay = &mut editor.gui.state.sketch_overlay;
    overlay.menu = None;
    if overlay.is_editing(ValueTarget::Constraint(id)) {
        overlay.value_edit = None;
    }
    if !target_exists(editor, ValueTarget::Constraint(id)) {
        return;
    }
    record_sketch_change(editor, |state, content, fp| {
        apply_sketch_edit(state, content, fp, SketchEdit::DeleteConstraint(id))
    });
}

/// Make parameter: handed to the sketch parameters table, which names the
/// parameter and binds the dimension to it.
fn request_parameter(editor: &mut FootprintDocument, id: ConstraintId) {
    editor.gui.state.sketch_overlay.menu = None;
    crate::library::editor::footprint::updates::apply_footprint_primitive_edit(
        editor,
        crate::library::editor::footprint::sketch_mode::constraint_menu::parameter_request(id),
    );
}

/// A click on a pattern glyph (mockup row 179e): the pattern is selected
/// and, with the Select tool, so is its source, which opens the pattern
/// form in Properties. An armed tool keeps its selection (Mirror's line).
/// A mirror has no form; its glyph only selects it. The source is selected
/// first, since selecting an entity drops the selected pattern.
fn select_pattern(editor: &mut FootprintDocument, array: Option<ArrayId>) {
    let source = array.and_then(|id| {
        let sketch = sketch(editor)?;
        sketch
            .arrays
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.kind.source())
    });
    if let Some(source) = source
        && matches!(editor.gui.state.active_tool, SketchTool::Select)
    {
        super::ui::apply(
            editor,
            FootprintEditorMsg::SketchSelect {
                id: Some(source),
                shift: false,
            },
        );
    }
    let overlay = &mut editor.gui.state.sketch_overlay;
    overlay.selected_pattern = array;
    let editing_other_pattern = overlay
        .value_edit
        .as_ref()
        .is_some_and(|e| matches!(e.target, ValueTarget::Pattern(a, _) if Some(a) != array));
    if editing_other_pattern {
        overlay.value_edit = None;
    }
}

fn delete_pattern(editor: &mut FootprintDocument, array: ArrayId) {
    let overlay = &mut editor.gui.state.sketch_overlay;
    overlay.menu = None;
    if overlay.selected_pattern == Some(array) {
        overlay.selected_pattern = None;
        overlay.value_edit = None;
    }
    if !target_exists(editor, ValueTarget::Pattern(array, PatternField::Count)) {
        return;
    }
    // The source entity stays, as the Properties pattern form's Delete
    // leaves it.
    record_sketch_change(editor, |state, content, fp| {
        mutate_solve_or_revert(state, content, fp, |fp| {
            if let Some(sketch) = fp.sketch.as_mut() {
                sketch.arrays.retain(|a| a.id != array);
            }
        })
    });
}

/// A click on an instance slot of the selected pattern suppresses it or
/// brings it back, as one undo step.
fn toggle_instance(editor: &mut FootprintDocument, array: ArrayId, i: u32, j: u32) {
    record_sketch_change(editor, |state, content, fp| {
        mutate_solve_or_revert(state, content, fp, |fp| {
            if let Some(a) = fp
                .sketch
                .as_mut()
                .and_then(|s| s.arrays.iter_mut().find(|a| a.id == array))
            {
                a.kind.toggle_instance_suppressed(i, j);
            }
        })
    });
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use signex_library::FootprintFile;
    use signex_sketch::SketchData;
    use signex_sketch::array::{Array, ArrayKind, NumberingScheme};
    use signex_sketch::constraint::Constraint;
    use signex_sketch::entity::{Entity, EntityKind};
    use signex_sketch::plane::{Plane, PlaneId, PlaneKind};

    use super::*;
    use crate::library::editor::footprint::updates::apply_footprint_primitive_edit;

    struct Fixture {
        editor: FootprintDocument,
        /// The 5 mm distance between the two points.
        first: ConstraintId,
        /// A second 5 mm distance between the same points: redundant, so a
        /// different value for either over-constrains the sketch.
        second: ConstraintId,
        grid: ArrayId,
        linear: ArrayId,
    }

    fn distance(id: ConstraintId, p1: SketchEntityId, p2: SketchEntityId) -> Constraint {
        Constraint {
            id,
            kind: ConstraintKind::DistancePtPt {
                p1,
                p2,
                target: DimTarget::Literal(5.0),
            },
            suppressed: false,
        }
    }

    /// P1 fixed at the origin, P2 5 mm away held by two equal distances,
    /// a 3 x 2 grid and a 4-long linear pattern of P2; solved, clean.
    fn fixture() -> Fixture {
        let plane = PlaneId::new();
        let (p1, p2) = (SketchEntityId::new(), SketchEntityId::new());
        let (first, second) = (ConstraintId::new(), ConstraintId::new());
        let (grid, linear) = (ArrayId::new(), ArrayId::new());
        let mut fp = Footprint::empty("values");
        fp.sketch = Some(SketchData {
            planes: vec![Plane {
                id: plane,
                kind: PlaneKind::BoardTop,
            }],
            entities: vec![
                Entity::new(p1, plane, EntityKind::Point { x: 0.0, y: 0.0 }),
                Entity::new(p2, plane, EntityKind::Point { x: 5.0, y: 0.0 }),
            ],
            constraints: vec![
                Constraint {
                    id: ConstraintId::new(),
                    kind: ConstraintKind::Fixed { point: p1 },
                    suppressed: false,
                },
                distance(first, p1, p2),
                distance(second, p1, p2),
            ],
            arrays: vec![
                Array {
                    id: grid,
                    kind: ArrayKind::Grid {
                        source: p2,
                        nx_expr: "3".into(),
                        ny_expr: "2".into(),
                        dx_expr: "1mm".into(),
                        dy_expr: "1mm".into(),
                        depopulation: None,
                    },
                    numbering: NumberingScheme::default(),
                    suppressed_pads: Default::default(),
                },
                Array {
                    id: linear,
                    kind: ArrayKind::Linear {
                        source: p2,
                        count_expr: "4".into(),
                        dx_expr: "1mm".into(),
                        dy_expr: "0mm".into(),
                        depopulation: None,
                    },
                    numbering: NumberingScheme::default(),
                    suppressed_pads: Default::default(),
                },
            ],
            ..SketchData::default()
        });
        let mut editor = FootprintDocument::new(
            PathBuf::from("values.snxfpt"),
            FootprintFile::from_footprint(fp),
        );
        editor.with_parts(|state, content, primitive| {
            apply_sketch_edit(state, content, primitive, SketchEdit::ForceRebuild)
                .expect("the starting sketch is satisfiable");
        });
        editor.set_dirty(false);
        Fixture {
            editor,
            first,
            second,
            grid,
            linear,
        }
    }

    fn send(editor: &mut FootprintDocument, msg: SketchCanvasMsg) {
        apply_footprint_primitive_edit(editor, FootprintEditorMsg::SketchCanvas(msg));
    }

    fn type_text(editor: &mut FootprintDocument, text: &str) {
        while editor
            .gui
            .state
            .sketch_overlay
            .value_edit
            .as_ref()
            .is_some_and(|e| !e.buffer.is_empty())
        {
            send(editor, SketchCanvasMsg::ValueErased);
        }
        for ch in text.chars() {
            send(editor, SketchCanvasMsg::ValueTyped(ch));
        }
    }

    fn target_of(editor: &FootprintDocument, id: ConstraintId) -> DimTarget {
        let sketch = editor.primitive().sketch.as_ref().expect("sketch");
        let c = sketch
            .constraints
            .iter()
            .find(|c| c.id == id)
            .expect("constraint");
        c.kind.dim_target().expect("a dimension").clone()
    }

    fn array_kind(editor: &FootprintDocument, id: ArrayId) -> ArrayKind {
        let sketch = editor.primitive().sketch.as_ref().expect("sketch");
        sketch
            .arrays
            .iter()
            .find(|a| a.id == id)
            .expect("array")
            .kind
            .clone()
    }

    #[test]
    fn a_value_edit_starts_from_the_value_and_enter_writes_it_as_one_undo_step() {
        let Fixture {
            mut editor,
            first,
            second,
            ..
        } = fixture();
        // Both distances move together, or the sketch over-constrains.
        let undo_before = editor.draft.history.undo_len();

        send(
            &mut editor,
            SketchCanvasMsg::ValueEditOpened(ValueTarget::Constraint(second)),
        );
        let open = editor
            .gui
            .state
            .sketch_overlay
            .value_edit
            .clone()
            .expect("edit open");
        assert_eq!(open.buffer, "5");
        send(&mut editor, SketchCanvasMsg::ConstraintDeleted(first));
        assert_eq!(
            editor.draft.history.undo_len(),
            undo_before + 1,
            "the delete is one step"
        );
        type_text(&mut editor, "7");
        send(&mut editor, SketchCanvasMsg::ValueCommitted);

        assert_eq!(target_of(&editor, second), DimTarget::Literal(7.0));
        assert!(
            editor.gui.state.sketch_overlay.value_edit.is_none(),
            "Enter closes the edit"
        );
        assert_eq!(
            editor.draft.history.undo_len(),
            undo_before + 2,
            "the value is one more step"
        );
        assert!(editor.is_dirty());
    }

    #[test]
    fn esc_drops_the_edit_and_changes_nothing() {
        let Fixture {
            mut editor, second, ..
        } = fixture();
        let undo_before = editor.draft.history.undo_len();

        send(
            &mut editor,
            SketchCanvasMsg::ValueEditOpened(ValueTarget::Constraint(second)),
        );
        type_text(&mut editor, "9");
        send(&mut editor, SketchCanvasMsg::ValueEditCancelled);

        assert!(editor.gui.state.sketch_overlay.value_edit.is_none());
        assert_eq!(target_of(&editor, second), DimTarget::Literal(5.0));
        assert_eq!(editor.draft.history.undo_len(), undo_before);
        assert!(!editor.is_dirty());
    }

    #[test]
    fn an_over_constraining_value_is_reverted_and_its_conflict_named() {
        let Fixture {
            mut editor, second, ..
        } = fixture();
        let undo_before = editor.draft.history.undo_len();

        send(
            &mut editor,
            SketchCanvasMsg::ValueEditOpened(ValueTarget::Constraint(second)),
        );
        type_text(&mut editor, "9");
        send(&mut editor, SketchCanvasMsg::ValueCommitted);

        assert_eq!(
            target_of(&editor, second),
            DimTarget::Literal(5.0),
            "reverted"
        );
        assert!(
            !editor.gui.state.conflict.is_empty(),
            "the conflict is named"
        );
        assert_eq!(
            editor.draft.history.undo_len(),
            undo_before,
            "a rejected edit records no step"
        );
        assert!(!editor.is_dirty());
    }

    /// #3015: Show conflicts selects the entities of the conflict and
    /// frames them; with nothing in conflict it selects and frames nothing.
    #[test]
    fn show_conflicts_selects_and_frames_the_conflict() {
        let Fixture {
            mut editor, second, ..
        } = fixture();
        send(&mut editor, SketchCanvasMsg::ConflictsShown(second));
        assert!(
            editor.gui.state.selected_sketch.is_none(),
            "no conflict yet"
        );
        assert_eq!(editor.gui.state.sketch_overlay.frame_mm, None);

        send(
            &mut editor,
            SketchCanvasMsg::ValueEditOpened(ValueTarget::Constraint(second)),
        );
        type_text(&mut editor, "9");
        send(&mut editor, SketchCanvasMsg::ValueCommitted);
        assert!(!editor.gui.state.conflict.is_empty(), "the 9 mm clashed");
        editor.gui.state.fit_pending = false;

        send(&mut editor, SketchCanvasMsg::ConflictsShown(second));
        let mut selected: Vec<SketchEntityId> = editor
            .gui
            .state
            .selected_sketch
            .into_iter()
            .chain(editor.gui.state.selected_sketch_secondary)
            .chain(editor.gui.state.selected_sketch_extra.iter().copied())
            .collect();
        selected.sort_by_key(|id| id.0);
        let mut both = constrained_entities(&editor, second);
        both.sort_by_key(|id| id.0);
        assert_eq!(selected, both, "the two points of the clash");
        assert!(editor.gui.state.fit_pending, "a fit is asked for");
        let m = FRAME_MARGIN_MM;
        assert_eq!(
            editor.gui.state.sketch_overlay.frame_mm,
            Some((-m, -m, 5.0 + m, m)),
            "framed on the two points"
        );
        assert!(editor.gui.state.sketch_overlay.menu.is_none());
    }

    #[test]
    fn unreadable_text_keeps_the_edit_open_and_marked() {
        let Fixture {
            mut editor, second, ..
        } = fixture();
        send(
            &mut editor,
            SketchCanvasMsg::ValueEditOpened(ValueTarget::Constraint(second)),
        );
        type_text(&mut editor, "no_such_parameter");
        send(&mut editor, SketchCanvasMsg::ValueCommitted);

        let open = editor
            .gui
            .state
            .sketch_overlay
            .value_edit
            .clone()
            .expect("still open");
        assert!(open.invalid);
        assert_eq!(target_of(&editor, second), DimTarget::Literal(5.0));
        send(&mut editor, SketchCanvasMsg::ValueTyped('x'));
        assert!(
            !editor
                .gui
                .state
                .sketch_overlay
                .value_edit
                .as_ref()
                .expect("open")
                .invalid,
            "typing clears the mark"
        );
    }

    #[test]
    fn remove_deletes_one_constraint_in_one_undo_step() {
        let Fixture {
            mut editor, first, ..
        } = fixture();
        let count =
            |e: &FootprintDocument| e.primitive().sketch.as_ref().expect("s").constraints.len();
        let (before, undo_before) = (count(&editor), editor.draft.history.undo_len());

        send(&mut editor, SketchCanvasMsg::ConstraintDeleted(first));

        assert_eq!(count(&editor), before - 1);
        assert_eq!(editor.draft.history.undo_len(), undo_before + 1);
        assert!(editor.undo(), "the step undoes");
        assert_eq!(count(&editor), before);
    }

    #[test]
    fn a_grid_instance_click_suppresses_it_and_a_second_click_brings_it_back() {
        let Fixture {
            mut editor, grid, ..
        } = fixture();
        let undo_before = editor.draft.history.undo_len();
        let toggle = SketchCanvasMsg::InstanceSuppressionToggled {
            array: grid,
            i: 1,
            j: 0,
        };

        send(&mut editor, toggle.clone());
        assert!(array_kind(&editor, grid).is_instance_suppressed(1, 0));
        assert_eq!(editor.draft.history.undo_len(), undo_before + 1);

        send(&mut editor, toggle);
        assert!(!array_kind(&editor, grid).is_instance_suppressed(1, 0));
        assert!(
            matches!(
                array_kind(&editor, grid),
                ArrayKind::Grid {
                    depopulation: None,
                    ..
                }
            ),
            "an emptied list with a blank mask leaves no depopulation behind"
        );
        assert_eq!(editor.draft.history.undo_len(), undo_before + 2);
    }

    /// #2688: a linear pattern's instance toggles as a grid's does, one undo
    /// step each way, and an undo brings it back.
    #[test]
    fn a_linear_instance_click_suppresses_it_and_undo_brings_it_back() {
        let Fixture {
            mut editor, linear, ..
        } = fixture();
        let before = array_kind(&editor, linear);
        let undo_before = editor.draft.history.undo_len();

        send(
            &mut editor,
            SketchCanvasMsg::InstanceSuppressionToggled {
                array: linear,
                i: 1,
                j: 0,
            },
        );

        assert!(array_kind(&editor, linear).is_instance_suppressed(1, 0));
        assert_eq!(editor.draft.history.undo_len(), undo_before + 1);
        assert!(editor.undo(), "the step undoes");
        assert_eq!(array_kind(&editor, linear), before);
    }

    #[test]
    fn a_pattern_count_edits_on_the_drawing() {
        let Fixture {
            mut editor, linear, ..
        } = fixture();
        send(
            &mut editor,
            SketchCanvasMsg::ValueEditOpened(ValueTarget::Pattern(linear, PatternField::Count)),
        );
        assert_eq!(
            editor.gui.state.sketch_overlay.selected_pattern,
            Some(linear)
        );
        type_text(&mut editor, "6");
        send(&mut editor, SketchCanvasMsg::ValueCommitted);

        assert!(matches!(
            array_kind(&editor, linear),
            ArrayKind::Linear { count_expr, .. } if count_expr == "6"
        ));
    }

    /// Mockup row 179e: a glyph click selects the pattern and its source,
    /// and records nothing.
    #[test]
    fn a_pattern_glyph_click_selects_its_source() {
        let Fixture {
            mut editor, linear, ..
        } = fixture();
        let undo_before = editor.draft.history.undo_len();
        send(&mut editor, SketchCanvasMsg::PatternSelected(Some(linear)));
        let source = array_kind(&editor, linear).source();
        assert_eq!(
            editor.gui.state.sketch_overlay.selected_pattern,
            Some(linear)
        );
        assert_eq!(editor.gui.state.selected_sketch, Some(source));
        assert_eq!(editor.draft.history.undo_len(), undo_before);
        assert!(!editor.is_dirty());
    }

    /// An armed tool keeps its selection: the glyph only picks the pattern.
    #[test]
    fn a_pattern_glyph_click_with_a_tool_armed_keeps_the_selection() {
        let Fixture {
            mut editor, linear, ..
        } = fixture();
        editor.gui.state.active_tool = SketchTool::Mirror;
        send(&mut editor, SketchCanvasMsg::PatternSelected(Some(linear)));
        assert_eq!(
            editor.gui.state.sketch_overlay.selected_pattern,
            Some(linear)
        );
        assert_eq!(editor.gui.state.selected_sketch, None);
    }

    /// #2859 (decision 16): selecting an entity, by click or by box, drops
    /// the selected pattern, so a tool armed next cannot take it stale.
    #[test]
    fn selecting_an_entity_drops_the_selected_pattern() {
        let Fixture {
            mut editor, linear, ..
        } = fixture();
        let p1 = sketch(&editor).expect("sketch").entities[0].id;
        let select_p1 = [
            FootprintEditorMsg::SketchSelect {
                id: Some(p1),
                shift: false,
            },
            FootprintEditorMsg::SketchSelect {
                id: Some(p1),
                shift: true,
            },
            FootprintEditorMsg::SketchSelectMany(vec![p1]),
        ];
        for select in select_p1 {
            send(&mut editor, SketchCanvasMsg::PatternSelected(Some(linear)));
            assert_eq!(
                editor.gui.state.sketch_overlay.selected_pattern,
                Some(linear)
            );
            apply_footprint_primitive_edit(&mut editor, select.clone());
            assert_eq!(
                editor.gui.state.sketch_overlay.selected_pattern, None,
                "{select:?}"
            );
            let state = &editor.gui.state;
            let selected = [state.selected_sketch, state.selected_sketch_secondary];
            assert!(selected.contains(&Some(p1)), "{select:?}");
        }
    }

    /// Mockup row 179e: a glyph click opens that pattern's form in
    /// Properties, even when its source also sources another pattern.
    #[test]
    fn a_pattern_glyph_click_opens_the_pattern_form() {
        use crate::app::{Message, Signex, TabInfo, TabKind};
        use crate::library::editor::footprint::EditorMode;
        use crate::library::messages::{LibraryMessage, PrimitiveEdit};

        let Fixture {
            mut editor,
            grid,
            linear,
            ..
        } = fixture();
        editor.gui.state.mode = EditorMode::Sketch;
        let path = editor.path.clone();
        let (mut app, _task) = Signex::new();
        app.document_state
            .footprint_editors
            .insert(path.clone(), editor);
        app.document_state.tabs.push(TabInfo {
            title: "values".into(),
            path: path.clone(),
            project_id: None,
            kind: TabKind::FootprintEditor(path.clone()),
        });
        app.document_state.active_tab = 0;
        let form = |app: &mut Signex, array: ArrayId| {
            drop(
                app.update(Message::Library(LibraryMessage::PrimitiveEditorEvent {
                    path: path.clone(),
                    msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SketchCanvas(
                        SketchCanvasMsg::PatternSelected(Some(array)),
                    )),
                })),
            );
            app.document_view
                .panel_ctx
                .footprint_editor
                .as_deref()
                .and_then(|ctx| ctx.selected_array.as_ref())
                .map(|pattern| pattern.array_id)
        };
        // Both patterns repeat P2: each glyph opens its own form.
        assert_eq!(form(&mut app, linear), Some(linear));
        assert_eq!(form(&mut app, grid), Some(grid));
    }

    #[test]
    fn the_menu_and_the_edit_are_ui_state_and_record_nothing() {
        let Fixture {
            mut editor, first, ..
        } = fixture();
        let undo_before = editor.draft.history.undo_len();
        send(
            &mut editor,
            SketchCanvasMsg::ConstraintMenuOpened {
                constraint: first,
                x: 10.0,
                y: 20.0,
            },
        );
        assert!(editor.gui.state.sketch_overlay.menu.is_some());
        send(&mut editor, SketchCanvasMsg::MenuClosed);
        assert!(editor.gui.state.sketch_overlay.menu.is_none());
        assert_eq!(editor.draft.history.undo_len(), undo_before);
        assert!(!editor.is_dirty());
    }
}
