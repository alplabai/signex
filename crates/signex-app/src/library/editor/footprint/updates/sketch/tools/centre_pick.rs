//! The click that answers an armed centre pick: the Pattern form's Re-pick
//! centre, or its Polar kind segment (#2596). It runs before any tool's own
//! click handling (#3232): a click naming a Point picks that Point, any
//! other click mints the centre at the click. A pick that can no longer
//! apply (the pattern is gone, is already Polar, or for a Re-pick is no
//! longer Polar) mints nothing and says so in the Messages panel. Such a
//! pick is normally dropped before the click, after the edit that made it
//! stale (`pattern_kind::drop_stale_centre_pick`, #3246).

use signex_bake::array::{KindTarget, POLAR_FULL_TURN, PatternKind, kind_switch_refusal};
use signex_sketch::array::ArrayKind;
use signex_sketch::entity::{Entity, EntityKind};
use signex_sketch::id::SketchEntityId;

use crate::app::FootprintDocument;
use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit_with_warnings;
use crate::library::editor::footprint::sketch_mode::SketchEdit;
use crate::library::editor::footprint::state::ToolPending;
use crate::library::editor::footprint::state::sketch_overlay::PatternField;

use super::super::pattern_kind;

/// Answer the armed centre pick with the click at `at` (on Point
/// `snap_id`, when it names one). Returns whether a pick was armed, so the
/// click is taken.
pub(super) fn try_answer(
    editor: &mut FootprintDocument,
    at: (f64, f64),
    snap_id: Option<SketchEntityId>,
) -> bool {
    let ToolPending::RepickPolarCenter {
        array_id,
        is_kind_switch,
    } = editor.gui.state.tool_pending
    else {
        return false;
    };
    editor.gui.state.tool_pending = ToolPending::Idle;
    let Some(sketch) = editor.primitive().sketch.as_ref() else {
        return true;
    };
    if is_kind_switch {
        if let Some(refused) = kind_switch_refusal(sketch, array_id, PatternKind::Polar) {
            pattern_kind::report_refused(PatternKind::Polar, refused);
            return true;
        }
    } else if !pattern_kind::is_polar(sketch, array_id) {
        pattern_kind::report_repick_dropped();
        return true;
    }
    let picked = snap_id.filter(|id| {
        sketch
            .entities
            .iter()
            .any(|e| e.id == *id && matches!(e.kind, EntityKind::Point { .. }))
    });
    let centre = picked.unwrap_or_else(|| mint_centre(editor, at));
    if is_kind_switch {
        // The centre the click minted goes again when the pattern leaves
        // Polar.
        if picked.is_none() {
            editor.draft.content.switch_minted_centres.insert(centre);
        }
        // A full turn reads 360deg: on a board sketch it is stored
        // mirrored, as the Circular Pattern tool stores it (#2727).
        let full_turn = editor
            .gui
            .state
            .stored_pattern_expr(PatternField::Sweep, POLAR_FULL_TURN);
        let target = KindTarget::Polar {
            centre,
            full_turn: &full_turn,
        };
        pattern_kind::switch_kind(editor, array_id, target);
        return true;
    }
    if let Some(sketch) = editor.primitive_mut().sketch.as_mut()
        && let Some(array) = sketch.arrays.iter_mut().find(|a| a.id == array_id)
        && let ArrayKind::Polar { center, .. } = &mut array.kind
    {
        *center = centre;
    }
    editor.with_parts(|state, content, primitive| {
        apply_sketch_edit_with_warnings(state, content, primitive, SketchEdit::ForceRebuild);
    });
    editor.mark_dirty();
    true
}

/// A new Point at `at` for the centre, with the sticky construction and
/// centerline flags as any click Point.
fn mint_centre(editor: &mut FootprintDocument, (x, y): (f64, f64)) -> SketchEntityId {
    let plane = super::resolve_sketch_plane(editor);
    let id = SketchEntityId::new();
    let mut entity = Entity::new(id, plane, EntityKind::Point { x, y });
    entity.construction = editor.gui.state.construction_mode;
    entity.centerline = editor.gui.state.centerline_mode;
    editor.with_parts(|state, content, primitive| {
        apply_sketch_edit_with_warnings(state, content, primitive, SketchEdit::add_entity(entity));
    });
    id
}
