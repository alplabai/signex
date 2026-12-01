//! The ↺ of an overridden pad attribute and Reset all (mockup row 221): an
//! instance gives one attribute, or every one, back to its pattern's value.
//! One undo step, solved and baked, through the same override store "This
//! pad" writes (`pad_scope`); no second path.

use signex_sketch::attr::{PadAttr, PadStackOverrides};
use signex_sketch::sketch::PadAttrOverride;

use super::pad_scope::{patterned_instance, record_sketch_step};
use crate::app::FootprintDocument;
use crate::library::editor::footprint::PadAttribute;

/// Take `attr` out of `held`, so the instance follows `base`, the pattern
/// source's stack, again. The stack is stored whole, so its parts for the
/// attribute go back to `base`'s and the stack goes once it equals `base`'s.
pub(crate) fn reset_attribute(
    held: &mut PadAttrOverride,
    attr: PadAttribute,
    base: &PadStackOverrides,
) {
    match attr {
        PadAttribute::Designator => held.number = None,
        PadAttribute::Locked => held.locked = None,
        PadAttribute::ElectricalType => held.electrical_type = None,
        PadAttribute::Template => {
            held.template = None;
            held.library = None;
        }
        PadAttribute::Features => {
            held.feature_top = None;
            held.feature_bottom = None;
        }
        PadAttribute::Testpoint => held.testpoint = None,
        PadAttribute::CopperOffset => {
            held.copper_offset_x_mm = None;
            held.copper_offset_y_mm = None;
        }
        PadAttribute::Rotation => held.rotation_expr = None,
        PadAttribute::Hole => {
            held.drill = None;
            held.hole_tolerance_plus_mm = None;
            held.hole_tolerance_minus_mm = None;
            held.hole_rotation_deg = None;
        }
        PadAttribute::Paste => {
            held.paste_margin_expr = None;
            with_stack(held, |s| {
                s.paste_top_expr = base.paste_top_expr.clone();
                s.paste_top_pct = base.paste_top_pct;
                s.paste_bottom_expr = base.paste_bottom_expr.clone();
                s.paste_bottom_pct = base.paste_bottom_pct;
                s.paste_top_enabled = base.paste_top_enabled;
                s.paste_bottom_enabled = base.paste_bottom_enabled;
            });
        }
        PadAttribute::SolderMask => {
            held.mask_margin_expr = None;
            with_stack(held, |s| {
                s.mask_top_expr = base.mask_top_expr.clone();
                s.mask_bottom_expr = base.mask_bottom_expr.clone();
                s.mask_top_tented = base.mask_top_tented;
                s.mask_bottom_tented = base.mask_bottom_tented;
            });
        }
        PadAttribute::Shape => {
            held.shape = None;
            with_stack(held, |s| s.corner_radius_pct = base.corner_radius_pct);
        }
        PadAttribute::ThermalRelief => with_stack(held, |s| {
            s.thermal_relief = base.thermal_relief;
            s.thermal = base.thermal;
        }),
    }
    if held.stack.as_ref() == Some(base) {
        held.stack = None;
    }
}

/// Change the held stack, when the override has one.
fn with_stack(held: &mut PadAttrOverride, change: impl FnOnce(&mut PadStackOverrides)) {
    if let Some(stack) = held.stack.as_mut() {
        change(stack);
    }
}

/// Give pad `pad_idx` (a pattern instance) back `attr`, or every attribute
/// when `attr` is `None`. Nothing happens for a pad no pattern places or an
/// instance with no override.
pub(crate) fn reset_overrides(
    editor: &mut FootprintDocument,
    pad_idx: usize,
    attr: Option<PadAttribute>,
) {
    let Some(pad) = editor.draft.content.pads.get(pad_idx).cloned() else {
        return;
    };
    let Some((array, i, j)) = patterned_instance(editor, &pad) else {
        return;
    };
    record_sketch_step(editor, |sketch| {
        let Some(mut held) = sketch.override_for(array, i, j).cloned() else {
            return;
        };
        match attr {
            None => held = PadAttrOverride::default(),
            Some(attr) => {
                let source = sketch.innermost_source(array);
                let base = sketch
                    .entities
                    .iter()
                    .find(|e| Some(e.id) == source)
                    .and_then(|e| e.pad.as_ref())
                    .map_or_else(|| PadAttr::default().stack, |pad| pad.stack.clone());
                reset_attribute(&mut held, attr, &base);
            }
        }
        sketch.set_override(array, i, j, held);
    });
    editor.gui.canvas_cache.clear();
}

#[cfg(test)]
mod tests {
    use signex_sketch::attr::{ElectricalType, PadAttr};

    use super::*;

    fn base() -> PadStackOverrides {
        PadAttr::default().stack
    }

    /// An override that holds two attributes gives one back and keeps the
    /// other.
    #[test]
    fn one_attribute_goes_back_and_the_others_stay() {
        let mut held = PadAttrOverride {
            number: Some("9".into()),
            electrical_type: Some(ElectricalType::Source),
            ..PadAttrOverride::default()
        };
        reset_attribute(&mut held, PadAttribute::Designator, &base());
        assert_eq!(held.number, None);
        assert_eq!(held.electrical_type, Some(ElectricalType::Source));
        assert!(!held.is_empty());
        reset_attribute(&mut held, PadAttribute::ElectricalType, &base());
        assert!(held.is_empty());
    }

    /// The stack is stored whole: resetting Paste puts only the paste parts
    /// back, and the stack goes once nothing else of it differs.
    #[test]
    fn the_stack_goes_once_it_equals_the_sources() {
        let mut stack = base();
        stack.paste_top_enabled = !stack.paste_top_enabled;
        stack.thermal_relief = !stack.thermal_relief;
        let mut held = PadAttrOverride {
            stack: Some(stack),
            ..PadAttrOverride::default()
        };
        reset_attribute(&mut held, PadAttribute::Paste, &base());
        let kept = held
            .stack
            .as_ref()
            .expect("the thermal relief still differs");
        assert_eq!(kept.paste_top_enabled, base().paste_top_enabled);
        assert_ne!(kept.thermal_relief, base().thermal_relief);
        reset_attribute(&mut held, PadAttribute::ThermalRelief, &base());
        assert_eq!(held.stack, None);
        assert!(held.is_empty());
    }
}
