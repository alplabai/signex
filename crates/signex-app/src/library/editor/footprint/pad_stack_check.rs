//! Pad-stack health of a footprint opened in the editor (#1073).
//!
//! Before #1052, `PadStackOverrides` derived `Default`, which made
//! `paste_top_enabled`, `paste_bottom_enabled` and `thermal_relief` all
//! `false` (their serde defaults are `true`). Every sketch pad minted in
//! that window was saved with paste off on both sides and direct connect,
//! so the bake emits no paste stencil openings for it. An explicit `false`
//! in a saved file cannot be told from a deliberate choice, so nothing here
//! rewrites a pad on its own:
//!
//! - [`legacy_default_pads`] finds a footprint whose every sketch pad still
//!   carries exactly that derived-default stack; the Properties panel offers
//!   to restore it, and [`restore_pad_stack_defaults`] does so as one undo
//!   step the user still has to save.
//! - [`smd_pads_without_paste`] is the standing check: SMD pads whose copper
//!   side has no paste opening.
//! - [`fix_pad_stack`] (#2597) applies the recommended values for both
//!   problems in one undo step.

use signex_sketch::attr::PadStackOverrides;
use signex_sketch::id::SketchEntityId;
use signex_sketch::sketch::SketchData;

use super::layers::FpLayer;
use super::state::EditorPad;

/// True when `stack` is the all-false stack the pre-#1052 derived `Default`
/// produced: paste off on both sides and direct connect, every other
/// override at its default. `corner_radius_pct` is ignored: the Pads-mode
/// mirror may legitimately have written it and it is not part of the defect.
pub fn is_pre_1052_derived_default(stack: &PadStackOverrides) -> bool {
    let affected = PadStackOverrides {
        paste_top_enabled: false,
        paste_bottom_enabled: false,
        thermal_relief: false,
        corner_radius_pct: stack.corner_radius_pct,
        ..PadStackOverrides::default()
    };
    *stack == affected
}

/// Sketch pads of a footprint that carry the pre-#1052 derived-default
/// stack, but only when EVERY sketch pad does. A single pad with any other
/// stack means the user (or a newer build) has set these flags on purpose,
/// so no offer is made. Empty when the sketch has no pads.
pub fn legacy_default_pads(sketch: &SketchData) -> Vec<SketchEntityId> {
    let mut ids = Vec::new();
    for entity in &sketch.entities {
        let Some(attr) = entity.pad.as_ref() else {
            continue;
        };
        if !is_pre_1052_derived_default(&attr.stack) {
            return Vec::new();
        }
        ids.push(entity.id);
    }
    ids
}

/// Numbers of the SMD pads whose copper side has paste disabled, in pad
/// order. A pad on the bottom copper layer is judged by its bottom flag,
/// every other SMD pad by its top flag.
pub fn smd_pads_without_paste(pads: &[EditorPad]) -> Vec<String> {
    pads.iter()
        .filter(|pad| is_smd(pad) && !copper_side_paste(pad))
        .map(|pad| {
            if pad.number.is_empty() {
                "(unnumbered)".to_string()
            } else {
                pad.number.clone()
            }
        })
        .collect()
}

/// Enable paste on both sides and thermal relief on every sketch pad that
/// [`legacy_default_pads`] flags, as one undo step. Returns whether
/// anything changed. The editor is left dirty; nothing is written to disk
/// until the user saves.
pub fn restore_pad_stack_defaults(editor: &mut crate::app::FootprintDocument) -> bool {
    editor.record_edit(None, |editor| {
        let ids = legacy_ids(editor);
        if ids.is_empty() {
            return false;
        }
        editor.with_parts(|_, content, primitive| {
            apply_current_defaults(&mut content.pads, &ids);
            super::state::FootprintContent::sync_pads_to_primitive(content, primitive);
        });
        editor.mark_dirty();
        editor.gui.canvas_cache.clear();
        true
    })
}

/// The card's Fix (#2597): apply the recommended values for every problem
/// the check reports, as ONE undo step. While the legacy offer is showing,
/// each [`legacy_default_pads`] pad gets the current default stack; after
/// Keep as is that stack is no longer reported and stays as kept. Each pad
/// [`smd_pads_without_paste`] names gets paste enabled on its copper side.
/// Returns whether anything changed; the editor is left dirty and unsaved.
/// The offer flag is left as is: the restored pads no longer match, so it
/// hides, and one undo brings it back with the legacy stack.
pub fn fix_pad_stack(editor: &mut crate::app::FootprintDocument) -> bool {
    editor.record_edit(None, |editor| {
        let ids = if editor.gui.state.legacy_pad_stack_offered {
            legacy_ids(editor)
        } else {
            Vec::new()
        };
        if ids.is_empty() && smd_pads_without_paste(&editor.draft.content.pads).is_empty() {
            return false;
        }
        editor.with_parts(|_, content, primitive| {
            apply_current_defaults(&mut content.pads, &ids);
            enable_copper_side_paste(&mut content.pads);
            super::state::FootprintContent::sync_pads_to_primitive(content, primitive);
        });
        editor.mark_dirty();
        editor.gui.canvas_cache.clear();
        true
    })
}

fn legacy_ids(editor: &crate::app::FootprintDocument) -> Vec<SketchEntityId> {
    editor
        .primitive()
        .sketch
        .as_ref()
        .map(legacy_default_pads)
        .unwrap_or_default()
}

/// The flags the pre-#1052 stack got wrong, set to the
/// `PadStackOverrides::default()` values on the pads linked to `ids`.
fn apply_current_defaults(pads: &mut [EditorPad], ids: &[SketchEntityId]) {
    let defaults = PadStackOverrides::default();
    for pad in pads {
        if pad.sketch_entity_id.is_some_and(|id| ids.contains(&id)) {
            pad.stack.paste_enabled_top = defaults.paste_top_enabled;
            pad.stack.paste_enabled_bottom = defaults.paste_bottom_enabled;
            pad.stack.thermal_relief = defaults.thermal_relief;
        }
    }
}

/// Paste on the copper side of every SMD pad, judged the way
/// [`smd_pads_without_paste`] judges it.
fn enable_copper_side_paste(pads: &mut [EditorPad]) {
    for pad in pads.iter_mut().filter(|pad| is_smd(pad)) {
        *copper_side_paste_mut(pad) = true;
    }
}

fn is_smd(pad: &EditorPad) -> bool {
    matches!(pad.kind, signex_library::primitive::footprint::PadKind::Smd)
}

/// The one copper-side rule the check and the Fix share: a pad on the
/// bottom copper layer pastes from the bottom, every other from the top.
fn is_bottom_copper(pad: &EditorPad) -> bool {
    matches!(pad.primary_layer(), FpLayer::BCu)
}

fn copper_side_paste(pad: &EditorPad) -> bool {
    if is_bottom_copper(pad) {
        pad.stack.paste_enabled_bottom
    } else {
        pad.stack.paste_enabled_top
    }
}

fn copper_side_paste_mut(pad: &mut EditorPad) -> &mut bool {
    if is_bottom_copper(pad) {
        &mut pad.stack.paste_enabled_bottom
    } else {
        &mut pad.stack.paste_enabled_top
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_sketch::attr::PadAttr;
    use signex_sketch::entity::{Entity, EntityKind};
    use signex_sketch::plane::PlaneId;

    fn legacy_stack() -> PadStackOverrides {
        PadStackOverrides {
            paste_top_enabled: false,
            paste_bottom_enabled: false,
            thermal_relief: false,
            ..PadStackOverrides::default()
        }
    }

    fn sketch_with(stacks: Vec<PadStackOverrides>) -> SketchData {
        let plane = PlaneId::new();
        let mut sketch = SketchData::default();
        for (i, stack) in stacks.into_iter().enumerate() {
            let mut e = Entity::new(
                SketchEntityId::new(),
                plane,
                EntityKind::Point {
                    x: i as f64,
                    y: 0.0,
                },
            );
            e.pad = Some(PadAttr {
                number: (i + 1).to_string(),
                stack,
                ..PadAttr::default()
            });
            sketch.entities.push(e);
        }
        sketch
    }

    #[test]
    fn every_pad_all_false_is_flagged() {
        let sketch = sketch_with(vec![legacy_stack(), legacy_stack()]);
        assert_eq!(legacy_default_pads(&sketch).len(), 2);
    }

    #[test]
    fn one_deliberate_pad_withdraws_the_offer() {
        let sketch = sketch_with(vec![legacy_stack(), PadStackOverrides::default()]);
        assert!(legacy_default_pads(&sketch).is_empty());
    }

    #[test]
    fn a_pad_with_a_margin_set_is_not_the_derived_default() {
        let custom = PadStackOverrides {
            paste_top_expr: Some("-0.04mm".into()),
            ..legacy_stack()
        };
        assert!(legacy_default_pads(&sketch_with(vec![custom])).is_empty());
    }

    #[test]
    fn a_footprint_without_sketch_pads_is_not_flagged() {
        assert!(legacy_default_pads(&SketchData::default()).is_empty());
    }

    // ---- Fix (#2597) ----

    use signex_library::primitive::footprint::{LayerId, Pad};
    use signex_library::{Footprint, FootprintFile};
    use signex_sketch::plane::{Plane, PlaneKind};

    /// A footprint whose sketch carries one pad per stack, like the
    /// #1073 regression fixture.
    fn legacy_footprint(stacks: &[PadStackOverrides]) -> Footprint {
        let mut fp = Footprint::empty("legacy");
        let plane_id = PlaneId::new();
        let mut sketch = SketchData::default();
        sketch.planes.push(Plane {
            id: plane_id,
            kind: PlaneKind::BoardTop,
        });
        for (i, stack) in stacks.iter().enumerate() {
            let number = (i + 1).to_string();
            fp.pads.push(Pad {
                number: number.clone(),
                position: [i as f64 * 2.0, 0.0],
                ..Pad::default()
            });
            let mut centre = Entity::new(
                SketchEntityId::new(),
                plane_id,
                EntityKind::Point {
                    x: i as f64 * 2.0,
                    y: 0.0,
                },
            );
            centre.pad = Some(PadAttr {
                number,
                stack: stack.clone(),
                ..PadAttr::default()
            });
            sketch.entities.push(centre);
        }
        fp.sketch = Some(sketch);
        fp
    }

    /// Two SMD pads with no sketch: pad 1 on F.Cu without top paste, pad 2
    /// on B.Cu without bottom paste. The other side's flag stays on, so
    /// the Fix must pick the copper side.
    fn no_paste_footprint() -> Footprint {
        let mut fp = Footprint::empty("no_paste");
        fp.pads.push(Pad {
            number: "1".into(),
            layers: vec![LayerId::new("F.Cu")],
            paste_enabled_top: false,
            ..Pad::default()
        });
        fp.pads.push(Pad {
            number: "2".into(),
            position: [2.0, 0.0],
            layers: vec![LayerId::new("B.Cu")],
            paste_enabled_bottom: false,
            ..Pad::default()
        });
        fp
    }

    fn open(fp: Footprint) -> crate::app::FootprintDocument {
        let file = FootprintFile::from_footprint(fp);
        crate::app::FootprintDocument::new(std::path::PathBuf::from("fix.snxfpt"), file)
    }

    fn sketch_stacks(editor: &crate::app::FootprintDocument) -> Vec<PadStackOverrides> {
        editor
            .primitive()
            .sketch
            .as_ref()
            .map(|s| {
                s.entities
                    .iter()
                    .filter_map(|e| e.pad.as_ref().map(|a| a.stack.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    #[test]
    fn fix_gives_every_legacy_sketch_pad_the_default_stack() {
        let mut editor = open(legacy_footprint(&[legacy_stack(), legacy_stack()]));
        assert!(fix_pad_stack(&mut editor));
        let defaults = PadStackOverrides::default();
        for stack in sketch_stacks(&editor) {
            assert_eq!(stack.paste_top_enabled, defaults.paste_top_enabled);
            assert_eq!(stack.paste_bottom_enabled, defaults.paste_bottom_enabled);
            assert_eq!(stack.thermal_relief, defaults.thermal_relief);
            assert!(!is_pre_1052_derived_default(&stack));
        }
        assert!(legacy_default_pads(editor.primitive().sketch.as_ref().unwrap()).is_empty());
        assert!(editor.is_dirty());
    }

    #[test]
    fn fix_enables_paste_on_the_copper_side_of_top_and_bottom_smd_pads() {
        let mut editor = open(no_paste_footprint());
        assert_eq!(
            smd_pads_without_paste(&editor.draft.content.pads),
            ["1", "2"]
        );
        assert!(fix_pad_stack(&mut editor));
        assert!(smd_pads_without_paste(&editor.draft.content.pads).is_empty());
        let pads = &editor.primitive().pads;
        assert!(pads[0].paste_enabled_top, "F.Cu pad: top paste on");
        assert!(pads[1].paste_enabled_bottom, "B.Cu pad: bottom paste on");
    }

    #[test]
    fn fix_is_one_undo_step_and_one_undo_restores_both_problems() {
        // A legacy footprint reports both problems: the restore offer and
        // the no-paste warning on each pad.
        let mut editor = open(legacy_footprint(&[legacy_stack(), legacy_stack()]));
        let before_missing = smd_pads_without_paste(&editor.draft.content.pads);
        assert_eq!(before_missing, ["1", "2"]);
        let before_legacy = legacy_default_pads(editor.primitive().sketch.as_ref().unwrap());
        assert_eq!(before_legacy.len(), 2);
        let undo_before = editor.draft.history.undo_len();

        assert!(fix_pad_stack(&mut editor));
        assert_eq!(
            editor.draft.history.undo_len(),
            undo_before + 1,
            "one undo step"
        );
        assert!(smd_pads_without_paste(&editor.draft.content.pads).is_empty());
        assert!(legacy_default_pads(editor.primitive().sketch.as_ref().unwrap()).is_empty());

        assert!(editor.undo());
        assert_eq!(
            smd_pads_without_paste(&editor.draft.content.pads),
            before_missing
        );
        assert_eq!(
            legacy_default_pads(editor.primitive().sketch.as_ref().unwrap()),
            before_legacy
        );
    }

    #[test]
    fn fix_after_keep_as_is_only_enables_copper_side_paste() {
        let mut editor = open(legacy_footprint(&[legacy_stack(), legacy_stack()]));
        assert!(editor.gui.state.legacy_pad_stack_offered);
        // Keep as is withdraws the offer for this tab.
        editor.gui.state.legacy_pad_stack_offered = false;
        assert!(fix_pad_stack(&mut editor));
        assert!(smd_pads_without_paste(&editor.draft.content.pads).is_empty());
        let stacks = sketch_stacks(&editor);
        assert_eq!(stacks.len(), 2);
        for stack in stacks {
            assert!(stack.paste_top_enabled, "copper-side (top) paste on");
            assert!(!stack.paste_bottom_enabled, "far-side paste stays as kept");
            assert!(!stack.thermal_relief, "thermal relief stays as kept");
        }
    }

    #[test]
    fn fix_on_a_healthy_footprint_records_nothing() {
        let mut editor = open(legacy_footprint(&[PadStackOverrides::default()]));
        let undo_before = editor.draft.history.undo_len();
        assert!(!fix_pad_stack(&mut editor));
        assert_eq!(editor.draft.history.undo_len(), undo_before);
        assert!(!editor.is_dirty());
    }

    #[test]
    fn restore_still_leaves_a_non_legacy_no_paste_pad_alone() {
        let mut editor = open(no_paste_footprint());
        assert!(!restore_pad_stack_defaults(&mut editor));
        assert_eq!(
            smd_pads_without_paste(&editor.draft.content.pads),
            ["1", "2"]
        );
    }
}
