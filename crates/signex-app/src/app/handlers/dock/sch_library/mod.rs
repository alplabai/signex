//! Dock library/editor panel message dispatcher. Routes the
//! `DockMessage::Panel(PanelMsg::…)` variants that mutate the active
//! `.snxsym` / `.snxfpt` container — SCH Library, Symbol editor,
//! Footprint Library, and Footprint editor panels.
//!
//! `handle_dock_sch_library_message` is a thin router; every arm with
//! real logic delegates to a `handle_*` method living in the matching
//! concern module:
//!   - [`symbol`] — `SchLibrary*` / `SymEditor*` mutators.
//!   - [`footprint::pad`] — active-editor accessors + pad-defaults setters.
//!   - [`footprint::shape`] — pour / keepout / cutout / snap / array.
//!   - [`footprint::library`] — Footprint Library panel (envelope CRUD).
//!   - [`footprint::props`] — footprint component-level properties.
//!   - [`footprint::grid`] — grid / guide managers + snap sub-tab / mode.
//!   - [`footprint::silk`] — selected silk-graphic edits.
//!   - [`footprint::sketch`] — sketch-entity jumps + parameter forwards.
//!   - [`sketch_fixes`] — conflict Remove / Convert and Close gap.
//!
//! Mutations mark the tab dirty and clear the canvas cache; the actual
//! save to disk happens through the existing Save flow
//! (`save_primitive_tab_at`) so the panel never writes the file
//! directly — keeps the dirty / save semantics consistent with every
//! other in-tab mutation.
//!
//! Split out of the former `sch_library.rs` god-file (ADR-0001 #163);
//! pure code motion, zero behaviour change.

use iced::Task;

use super::super::super::*;
use crate::panels::PanelMsg;

mod curve_fields;
mod footprint;
#[cfg(test)]
mod no_fill_tests;
mod numeric_input;
mod sketch_fixes;
mod symbol;
mod symbol_delete;
mod symbol_props;

use footprint::{PadMm, SilkLineEndpoint, SilkTextField};
use numeric_input::{
    CORNER_RADIUS_PCT_MAX, CORNER_RADIUS_PCT_MIN, fp_parse_optional_number,
    fp_parse_optional_number_in, fp_resolve_optional_number,
};

impl Signex {
    /// v0.18.8 — convenience: resolve the active tab's `.snxfpt`
    /// path, if any. The Footprint Library panel handlers below all
    /// need this; centralising it keeps the dispatch arms tight.
    pub(crate) fn active_footprint_editor_path(&self) -> Option<std::path::PathBuf> {
        let active_tab = self
            .document_state
            .tabs
            .get(self.document_state.active_tab)?;
        active_tab.kind.as_footprint_editor().cloned()
    }

    /// Returns `None` when the message isn't an SCH-library message (so
    /// the caller falls through to the next dock handler), or `Some(task)`
    /// when handled — the task carries any follow-up work from a
    /// re-entrant `self.update(...)` so it isn't dropped.
    pub(super) fn handle_dock_sch_library_message(
        &mut self,
        panel_msg: &PanelMsg,
    ) -> Option<Task<Message>> {
        if let Some(task) = self.handle_sketch_fix_message(panel_msg) {
            return Some(task);
        }
        if let PanelMsg::FpModel(press) = panel_msg {
            return Some(self.handle_fp_model_press(*press));
        }
        if let PanelMsg::FpSubform(crate::panels::FpSubformMsg::Renumber(press)) = panel_msg {
            return Some(self.handle_fp_renumber_press(press.clone()));
        }
        let mut follow = Task::none();
        let handled = match panel_msg {
            PanelMsg::FpLibraryOpenSibling(sibling_path) => {
                follow = self.handle_fp_library_open_sibling(sibling_path);
                true
            }
            PanelMsg::FpLibrarySelectInternal(idx) => self.handle_fp_library_select_internal(idx),
            PanelMsg::FpLibraryAddInternal => {
                follow = self.handle_fp_library_add_internal();
                true
            }
            PanelMsg::FpLibraryDeleteInternal(idx) => self.handle_fp_library_delete_internal(idx),
            PanelMsg::FpLibraryEditInternal(idx) => {
                follow = self.handle_fp_library_edit_internal(idx);
                true
            }
            PanelMsg::FpLibraryPlaceInternal(idx) => {
                follow = self.place_library_footprint(*idx);
                true
            }
            PanelMsg::FpEditorToggleAutoFitCourtyard => {
                follow = self.handle_fp_editor_toggle_auto_fit_courtyard();
                true
            }
            PanelMsg::FpEditorLayerEyeClicked(name) => {
                follow = self.handle_fp_editor_layer_msg(
                    crate::library::messages::FootprintEditorMsg::ToggleLayer(name.clone()),
                );
                true
            }
            PanelMsg::FpEditorLayersShowAllClicked => {
                follow = self.handle_fp_editor_layer_msg(
                    crate::library::messages::FootprintEditorMsg::LayersShowAllClicked,
                );
                true
            }
            PanelMsg::FpEditorLayersTopSideOnlyClicked => {
                follow = self.handle_fp_editor_layer_msg(
                    crate::library::messages::FootprintEditorMsg::LayersTopSideOnlyClicked,
                );
                true
            }
            PanelMsg::FpEditorDrawLayerPicked(layer) => {
                follow = self.handle_fp_editor_layer_msg(
                    crate::library::messages::FootprintEditorMsg::DrawLayerPicked(*layer),
                );
                true
            }
            PanelMsg::FpEditorSetRole { id, role } => {
                follow = self.handle_fp_editor_set_role(id, role);
                true
            }
            PanelMsg::FpEditorSetNextPadDesignator(value) => {
                self.fp_editor_set_next_pad_designator(value.clone())
            }
            PanelMsg::FpEditorSetNextPadSizeX(value) => {
                self.fp_editor_set_next_pad_size_x(value.clone())
            }
            PanelMsg::FpEditorSetNextPadSizeY(value) => {
                self.fp_editor_set_next_pad_size_y(value.clone())
            }
            PanelMsg::FpEditorSetNextPadSide(side) => self.fp_editor_set_next_pad_side(*side),
            PanelMsg::FpEditorSetNextPadRotation(value) => {
                self.fp_editor_set_next_pad_rotation(value.clone())
            }
            PanelMsg::FpEditorSetSelectedPadRotation { idx, value } => {
                self.fp_editor_set_selected_pad_rotation(*idx, value.clone())
            }
            // v0.20 — Altium-parity Pad Properties / Pad Stack / Pad
            // Features form for the next placed pad. Each handler
            // mutates the matching slice of `editor.gui.state.next_pad_defaults`
            // (and its `stack` sub-struct) so the next placement
            // click picks up the new value.
            PanelMsg::FpEditorSetNextPadShape(shape) => {
                self.fp_editor_set_next_pad_shape(shape.clone())
            }
            PanelMsg::FpEditorSetNextPadKind(kind) => self.fp_editor_set_next_pad_kind(*kind),
            PanelMsg::FpEditorSetNextPadDrillDiameter(v) => {
                self.fp_editor_set_next_pad_drill_diameter(v.clone())
            }
            PanelMsg::FpEditorSetNextPadDrillSlotLength(v) => {
                self.fp_editor_set_next_pad_drill_slot_length(v.clone())
            }
            PanelMsg::FpEditorSetNextPadCornerRadiusPct(v) => {
                self.fp_editor_set_next_pad_corner_radius_pct(v.clone())
            }
            PanelMsg::FpEditorSetNextPadTrapezoidDeltaX(v) => {
                self.fp_editor_set_next_pad_trapezoid_delta(0, v.clone())
            }
            PanelMsg::FpEditorSetNextPadTrapezoidDeltaY(v) => {
                self.fp_editor_set_next_pad_trapezoid_delta(1, v.clone())
            }
            PanelMsg::FpEditorSetNextPadTemplate(v) => {
                self.fp_editor_set_next_pad_template(v.clone())
            }
            PanelMsg::FpEditorSetNextPadPasteMarginTop(v) => {
                self.fp_editor_set_next_pad_paste_margin_top(v.clone())
            }
            PanelMsg::FpEditorSetNextPadPasteMarginBottom(v) => {
                self.fp_editor_set_next_pad_paste_margin_bottom(v.clone())
            }
            PanelMsg::FpEditorToggleNextPadPasteEnabledTop(on) => {
                self.fp_editor_toggle_next_pad_paste_enabled_top(*on)
            }
            PanelMsg::FpEditorToggleNextPadPasteEnabledBottom(on) => {
                self.fp_editor_toggle_next_pad_paste_enabled_bottom(*on)
            }
            PanelMsg::FpEditorSetNextPadMaskMarginTop(v) => {
                self.fp_editor_set_next_pad_mask_margin_top(v.clone())
            }
            PanelMsg::FpEditorSetNextPadMaskMarginBottom(v) => {
                self.fp_editor_set_next_pad_mask_margin_bottom(v.clone())
            }
            PanelMsg::FpEditorToggleNextPadMaskTentedTop(on) => {
                self.fp_editor_toggle_next_pad_mask_tented_top(*on)
            }
            PanelMsg::FpEditorToggleNextPadMaskTentedBottom(on) => {
                self.fp_editor_toggle_next_pad_mask_tented_bottom(*on)
            }
            PanelMsg::FpEditorToggleNextPadThermalRelief(on) => {
                self.fp_editor_toggle_next_pad_thermal_relief(*on)
            }
            PanelMsg::FpEditorSetNextPadFeatureTop(f) => {
                self.fp_editor_set_next_pad_feature_top(*f)
            }
            PanelMsg::FpEditorSetNextPadFeatureBottom(f) => {
                self.fp_editor_set_next_pad_feature_bottom(*f)
            }
            PanelMsg::FpEditorToggleNextPadTestpointTopAssembly(on) => {
                self.fp_editor_toggle_next_pad_testpoint_top_assembly(*on)
            }
            PanelMsg::FpEditorToggleNextPadTestpointTopFab(on) => {
                self.fp_editor_toggle_next_pad_testpoint_top_fab(*on)
            }
            PanelMsg::FpEditorToggleNextPadTestpointBottomAssembly(on) => {
                self.fp_editor_toggle_next_pad_testpoint_bottom_assembly(*on)
            }
            PanelMsg::FpEditorToggleNextPadTestpointBottomFab(on) => {
                self.fp_editor_toggle_next_pad_testpoint_bottom_fab(*on)
            }
            // v0.20 — selected-pad editing routes. Each handler mutates
            // `content.pads[idx]` and triggers a dirty + canvas-cache
            // invalidate so the panel re-renders with the new value.
            PanelMsg::FpEditorSetSelectedPadDesignator { idx, value } => {
                self.fp_editor_set_selected_pad_designator(*idx, value.clone())
            }
            PanelMsg::FpEditorSetSelectedPadSide { idx, side } => {
                self.fp_editor_set_selected_pad_side(*idx, *side)
            }
            PanelMsg::FpEditorSetSelectedPadShape { idx, shape } => {
                self.fp_editor_set_selected_pad_shape(*idx, shape.clone())
            }
            PanelMsg::FpEditorSetSelectedPadKind { idx, kind } => {
                self.fp_editor_set_selected_pad_kind(*idx, *kind)
            }
            PanelMsg::FpEditorSetSelectedPadSizeX { idx, value } => {
                self.fp_editor_set_selected_pad_size_x(*idx, value.clone())
            }
            PanelMsg::FpEditorSetSelectedPadSizeY { idx, value } => {
                self.fp_editor_set_selected_pad_size_y(*idx, value.clone())
            }
            PanelMsg::FpEditorSetSelectedPadDrillDiameter { idx, value } => {
                self.fp_editor_set_selected_pad_drill_diameter(*idx, value.clone())
            }
            PanelMsg::FpEditorSetSelectedPadDrillSlotLength { idx, value } => {
                self.fp_editor_set_selected_pad_drill_slot_length(*idx, value.clone())
            }
            PanelMsg::FpEditorSetSelectedPadCornerRadiusPct { idx, value } => {
                self.fp_editor_set_selected_pad_corner_radius_pct(*idx, value.clone())
            }
            PanelMsg::FpEditorSetSelectedPadTrapezoidDeltaX { idx, value } => {
                self.fp_editor_set_selected_pad_trapezoid_delta(*idx, 0, value.clone())
            }
            PanelMsg::FpEditorSetSelectedPadTrapezoidDeltaY { idx, value } => {
                self.fp_editor_set_selected_pad_trapezoid_delta(*idx, 1, value.clone())
            }
            PanelMsg::FpEditorSetSelectedPadTemplate { idx, value } => {
                self.fp_editor_set_selected_pad_template(*idx, value.clone())
            }
            PanelMsg::FpEditorSetSelectedPadPasteMarginTop { idx, value } => {
                self.fp_editor_set_selected_pad_paste_margin_top(*idx, value.clone())
            }
            PanelMsg::FpEditorSetSelectedPadPasteMarginBottom { idx, value } => {
                self.fp_editor_set_selected_pad_paste_margin_bottom(*idx, value.clone())
            }
            PanelMsg::FpEditorToggleSelectedPadPasteEnabledTop { idx, value } => {
                self.fp_editor_toggle_selected_pad_paste_enabled_top(*idx, *value)
            }
            PanelMsg::FpEditorToggleSelectedPadPasteEnabledBottom { idx, value } => {
                self.fp_editor_toggle_selected_pad_paste_enabled_bottom(*idx, *value)
            }
            PanelMsg::FpEditorSetSelectedPadMaskMarginTop { idx, value } => {
                self.fp_editor_set_selected_pad_mask_margin_top(*idx, value.clone())
            }
            PanelMsg::FpEditorSetSelectedPadMaskMarginBottom { idx, value } => {
                self.fp_editor_set_selected_pad_mask_margin_bottom(*idx, value.clone())
            }
            PanelMsg::FpEditorToggleSelectedPadMaskTentedTop { idx, value } => {
                self.fp_editor_toggle_selected_pad_mask_tented_top(*idx, *value)
            }
            PanelMsg::FpEditorToggleSelectedPadMaskTentedBottom { idx, value } => {
                self.fp_editor_toggle_selected_pad_mask_tented_bottom(*idx, *value)
            }
            PanelMsg::FpEditorToggleSelectedPadThermalRelief { idx, value } => {
                self.fp_editor_toggle_selected_pad_thermal_relief(*idx, *value)
            }
            PanelMsg::FpEditorPadThermalTyped { idx, field, value } => {
                self.fp_pad_thermal_typed(*idx, *field, value)
            }
            PanelMsg::FpEditorSetSelectedPadFeatureTop { idx, value } => {
                self.fp_editor_set_selected_pad_feature_top(*idx, *value)
            }
            PanelMsg::FpEditorSetSelectedPadFeatureBottom { idx, value } => {
                self.fp_editor_set_selected_pad_feature_bottom(*idx, *value)
            }
            PanelMsg::FpEditorToggleSelectedPadTestpointTopAssembly { idx, value } => {
                self.fp_editor_toggle_selected_pad_testpoint_top_assembly(*idx, *value)
            }
            PanelMsg::FpEditorToggleSelectedPadTestpointTopFab { idx, value } => {
                self.fp_editor_toggle_selected_pad_testpoint_top_fab(*idx, *value)
            }
            PanelMsg::FpEditorToggleSelectedPadTestpointBottomAssembly { idx, value } => {
                self.fp_editor_toggle_selected_pad_testpoint_bottom_assembly(*idx, *value)
            }
            PanelMsg::FpEditorToggleSelectedPadTestpointBottomFab { idx, value } => {
                self.fp_editor_toggle_selected_pad_testpoint_bottom_fab(*idx, *value)
            }
            PanelMsg::FpEditorSetPadStackTab(tab) => self.handle_fp_editor_set_pad_stack_tab(tab),
            PanelMsg::FpEditorSetNextPadElectricalType(v) => {
                self.handle_fp_editor_set_next_pad_electrical_type(v)
            }
            PanelMsg::FpEditorSetNextPadNet(v) => self.handle_fp_editor_set_next_pad_net(v),
            PanelMsg::FpEditorToggleNextPadLocked(on) => {
                self.handle_fp_editor_toggle_next_pad_locked(on)
            }
            PanelMsg::FpEditorSetSelectedPadElectricalType { idx, value } => {
                self.with_selected_pad(*idx, |pad| pad.electrical_type = *value)
            }
            PanelMsg::FpEditorSetSelectedPadNet { idx, value } => {
                self.with_selected_pad_field(*idx, Some("pad_net"), |pad| pad.net = value.clone())
            }
            PanelMsg::FpEditorToggleSelectedPadLocked { idx, value } => {
                self.with_selected_pad(*idx, |pad| pad.locked = *value)
            }
            PanelMsg::FpEditorSetFootprintDescription(v) => {
                self.handle_fp_editor_set_footprint_description(v)
            }
            PanelMsg::FpEditorSetFootprintDefaultDesignator(v) => {
                self.handle_fp_editor_set_footprint_default_designator(v)
            }
            PanelMsg::FpEditorSetFootprintComponentType(t) => {
                self.handle_fp_editor_set_footprint_component_type(t)
            }
            PanelMsg::FpEditorSetFootprintHeight(v) => {
                self.handle_fp_editor_set_footprint_height(v)
            }
            PanelMsg::FpEditorGeneratedFeature(edit) => {
                self.handle_fp_editor_generated_feature(edit)
            }
            PanelMsg::FpEditorSetSilkLineFromX(v) => {
                self.fp_editor_set_silk_line_endpoint(SilkLineEndpoint::FromX, v.clone())
            }
            PanelMsg::FpEditorSetSilkLineFromY(v) => {
                self.fp_editor_set_silk_line_endpoint(SilkLineEndpoint::FromY, v.clone())
            }
            PanelMsg::FpEditorSetSilkLineToX(v) => {
                self.fp_editor_set_silk_line_endpoint(SilkLineEndpoint::ToX, v.clone())
            }
            PanelMsg::FpEditorSetSilkLineToY(v) => {
                self.fp_editor_set_silk_line_endpoint(SilkLineEndpoint::ToY, v.clone())
            }
            PanelMsg::FpEditorSetSilkTextPositionX(v) => {
                self.fp_editor_set_silk_text_field(SilkTextField::PositionX, v.clone())
            }
            PanelMsg::FpEditorSetSilkTextPositionY(v) => {
                self.fp_editor_set_silk_text_field(SilkTextField::PositionY, v.clone())
            }
            PanelMsg::FpEditorSetSilkTextSize(v) => {
                self.fp_editor_set_silk_text_field(SilkTextField::Size, v.clone())
            }
            PanelMsg::FpEditorSetSilkStrokeWidth(v) => {
                self.handle_fp_editor_set_silk_stroke_width(v)
            }
            PanelMsg::FpEditorSetNextPadHoleTolerancePlus(v) => {
                self.fp_pad_mm_edited(None, PadMm::TolerancePlus, v)
            }
            PanelMsg::FpEditorSetNextPadHoleToleranceMinus(v) => {
                self.fp_pad_mm_edited(None, PadMm::ToleranceMinus, v)
            }
            PanelMsg::FpEditorSetNextPadHoleRotation(v) => {
                self.handle_fp_editor_set_next_pad_hole_rotation(v)
            }
            PanelMsg::FpEditorSetNextPadCopperOffsetX(v) => {
                self.fp_pad_mm_edited(None, PadMm::OffsetX, v)
            }
            PanelMsg::FpEditorSetNextPadCopperOffsetY(v) => {
                self.fp_pad_mm_edited(None, PadMm::OffsetY, v)
            }
            PanelMsg::FpEditorToggleNextPadPlated(plated) => {
                self.handle_fp_editor_toggle_next_pad_plated(plated)
            }
            PanelMsg::FpEditorSetSelectedPadHoleTolerancePlus { idx, value } => {
                self.fp_pad_mm_edited(Some(*idx), PadMm::TolerancePlus, value)
            }
            PanelMsg::FpEditorSetSelectedPadHoleToleranceMinus { idx, value } => {
                self.fp_pad_mm_edited(Some(*idx), PadMm::ToleranceMinus, value)
            }
            // #599 — an unreadable rotation must not overwrite the
            // stored one; `Some(stored)` is the only path that writes.
            PanelMsg::FpEditorSetSelectedPadHoleRotation { idx, value } => {
                match fp_resolve_optional_number(
                    "Hole rotation (°), selected pad",
                    value,
                    fp_parse_optional_number(value),
                ) {
                    Some(stored) => {
                        self.with_selected_pad(*idx, |pad| pad.hole_rotation_deg = stored)
                    }
                    None => {
                        self.refresh_panel_ctx();
                        true
                    }
                }
            }
            PanelMsg::FpEditorSetSelectedPadCopperOffsetX { idx, value } => {
                self.fp_pad_mm_edited(Some(*idx), PadMm::OffsetX, value)
            }
            PanelMsg::FpEditorSetSelectedPadCopperOffsetY { idx, value } => {
                self.fp_pad_mm_edited(Some(*idx), PadMm::OffsetY, value)
            }
            PanelMsg::FpEditorToggleSelectedPadPlated { idx, value } => {
                self.with_selected_pad(*idx, |pad| {
                    pad.kind = if *value {
                        signex_library::PadKind::Tht
                    } else {
                        signex_library::PadKind::NptHole
                    }
                })
            }
            // v0.21 — sketch-pad attribute mutations. Each routes
            // through `with_selected_sketch_pad` which mutates the
            // entity's `PadAttr` then triggers solve+bake so geometry
            // re-derives if the change affected dependent expressions.
            PanelMsg::FpEditorSetSketchPadElectricalType { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.electrical_type = *value)
            }
            PanelMsg::FpEditorSetSketchPadNet { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.net = value.clone())
            }
            PanelMsg::FpEditorToggleSketchPadLocked { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.locked = *value)
            }
            PanelMsg::FpEditorSetSketchPadTemplate { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.template = value.clone())
            }
            PanelMsg::FpEditorSetSketchPadTemplateLibrary { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.library = value.clone())
            }
            PanelMsg::FpEditorSetSketchPadFeatureTop { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.feature_top = *value)
            }
            PanelMsg::FpEditorSetSketchPadFeatureBottom { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.feature_bottom = *value)
            }
            PanelMsg::FpEditorToggleSketchPadTestpointTopAssembly { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.testpoint.top_assembly = *value)
            }
            PanelMsg::FpEditorToggleSketchPadTestpointTopFab { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.testpoint.top_fab = *value)
            }
            PanelMsg::FpEditorToggleSketchPadTestpointBottomAssembly { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.testpoint.bottom_assembly = *value)
            }
            PanelMsg::FpEditorToggleSketchPadTestpointBottomFab { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.testpoint.bottom_fab = *value)
            }
            PanelMsg::FpEditorToggleSketchPadThermalRelief { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.stack.thermal_relief = *value)
            }
            PanelMsg::FpEditorToggleSketchPadMaskTentedTop { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.stack.mask_top_tented = *value)
            }
            PanelMsg::FpEditorToggleSketchPadMaskTentedBottom { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.stack.mask_bottom_tented = *value)
            }
            PanelMsg::FpEditorToggleSketchPadPasteEnabledTop { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.stack.paste_top_enabled = *value)
            }
            PanelMsg::FpEditorToggleSketchPadPasteEnabledBottom { id, value } => {
                self.with_selected_sketch_pad(*id, |attr| attr.stack.paste_bottom_enabled = *value)
            }
            PanelMsg::FpEditorSetSketchPadHoleTolerancePlus { id, value } => {
                self.fp_sketch_pad_mm_edited(*id, PadMm::TolerancePlus, value)
            }
            PanelMsg::FpEditorSetSketchPadHoleToleranceMinus { id, value } => {
                self.fp_sketch_pad_mm_edited(*id, PadMm::ToleranceMinus, value)
            }
            // #599 — same refusal for the sketch-mode pad attribute.
            PanelMsg::FpEditorSetSketchPadHoleRotation { id, value } => {
                match fp_resolve_optional_number(
                    "Hole rotation (°), sketch pad",
                    value,
                    fp_parse_optional_number(value),
                ) {
                    Some(stored) => {
                        self.with_selected_sketch_pad(*id, |attr| attr.hole_rotation_deg = stored)
                    }
                    None => {
                        self.refresh_panel_ctx();
                        true
                    }
                }
            }
            PanelMsg::FpEditorSetSketchPadCopperOffsetX { id, value } => {
                self.fp_sketch_pad_mm_edited(*id, PadMm::OffsetX, value)
            }
            PanelMsg::FpEditorSetSketchPadCopperOffsetY { id, value } => {
                self.fp_sketch_pad_mm_edited(*id, PadMm::OffsetY, value)
            }
            // #599, #2792 — out of range or unreadable text is refused and
            // stays in the box; neither clears the value.
            PanelMsg::FpEditorSetSketchPadCornerRadiusPct { id, value } => {
                let stored = fp_resolve_optional_number(
                    "Corner radius %, sketch pad",
                    value,
                    fp_parse_optional_number_in(
                        value,
                        CORNER_RADIUS_PCT_MIN,
                        CORNER_RADIUS_PCT_MAX,
                    ),
                );
                self.sketch_pad_field_typed(
                    *id,
                    crate::library::editor::footprint::pad_field::CORNER_RADIUS,
                    stored.is_none().then_some(value.as_str()),
                );
                match stored {
                    Some(stored) => self.with_selected_sketch_pad(*id, |attr| {
                        attr.stack.corner_radius_pct = stored
                    }),
                    None => {
                        self.refresh_panel_ctx();
                        true
                    }
                }
            }
            PanelMsg::FpEditorEditPadInSketch { pad_idx } => {
                self.handle_fp_editor_edit_pad_in_sketch(pad_idx)
            }
            PanelMsg::FpEditorEditPadShapeParam {
                pad_idx,
                key,
                value,
            } => {
                follow = self.handle_fp_editor_edit_pad_shape_param(pad_idx, key, value);
                true
            }
            PanelMsg::FpEditorUnlinkCornerRadius { arc_entity_id } => {
                follow = self.handle_fp_editor_unlink_corner_radius(arc_entity_id);
                true
            }
            PanelMsg::FpEditorEditSketchPadInPads { id } => {
                self.handle_fp_editor_edit_sketch_pad_in_pads(id)
            }
            PanelMsg::FpEditorSelectSketchEntity { id } => {
                self.handle_fp_editor_select_sketch_entity(id)
            }
            PanelMsg::HistoryRestoreClicked { sha } => {
                // v0.22 Phase 8.5 — History panel "Restore this
                // version" button. Resolve the active tab's owning
                // project, open `LocalGitProjectAdapter`, and run
                // `restore_at(rel_path, oid)` to overwrite the
                // working-tree file with the historical blob. Mark
                // the file dirty so the next save commits the
                // restored content.
                follow = self.handle_history_restore_clicked(sha);
                true
            }
            PanelMsg::HistoryRestoreCancelled => {
                self.document_view.history.pending_restore = None;
                self.document_view.panel_ctx.history = self.document_view.history.clone();
                true
            }
            PanelMsg::FpEditorRestorePadStackDefaults => {
                self.fp_editor_restore_pad_stack_defaults()
            }
            PanelMsg::FpEditorFixPadStack => self.fp_editor_fix_pad_stack(),
            PanelMsg::FpEditorDismissPadStackOffer => self.fp_editor_dismiss_pad_stack_offer(),
            PanelMsg::FpEditorHoverOverConstraint { constraint } => {
                self.handle_fp_editor_hover_over_constraint(constraint)
            }
            PanelMsg::FpEditorToggleSilkFilled(on) => self.handle_fp_editor_toggle_silk_filled(on),
            PanelMsg::FpEditorSetPourNet { id, value } => {
                self.fp_editor_set_pour_net(*id, value.clone())
            }
            PanelMsg::FpEditorSetPourFillType { id, value } => {
                self.fp_editor_set_pour_fill_type(*id, *value)
            }
            PanelMsg::FpEditorSetPourPriority { id, value } => {
                self.fp_editor_set_pour_priority(*id, value.clone())
            }
            PanelMsg::FpEditorSetKeepoutKind { id, kind, value } => {
                self.fp_editor_set_keepout_kind(*id, *kind, *value)
            }
            PanelMsg::FpEditorSetCutoutEdgeRadius { id, value } => {
                self.fp_editor_set_cutout_edge_radius(*id, value.clone())
            }
            PanelMsg::FpEditorSetCutoutThrough { id, value } => {
                self.fp_editor_set_cutout_through(*id, *value)
            }
            PanelMsg::FpEditorSetCutoutDepth { id, value } => {
                self.fp_editor_set_cutout_depth(*id, value)
            }
            PanelMsg::FpEditorSetCutoutSide { id, value } => {
                self.fp_editor_set_cutout_side(*id, *value)
            }
            PanelMsg::FpSubform(msg) => self.fp_subform_edited(msg),
            PanelMsg::BoardSketch(edit) => self.board_sketch_attr_edited(edit),
            PanelMsg::FpEditorEditArrayParam {
                array_id,
                field,
                value,
            } => self.fp_editor_edit_array_param(*array_id, *field, value.clone()),
            PanelMsg::FpEditorSetArrayNumberingScheme { array_id, scheme } => {
                self.fp_editor_set_array_numbering_scheme(*array_id, *scheme)
            }
            PanelMsg::FpEditorSetArraySweep { array_id, sweep } => {
                self.fp_editor_set_array_sweep(*array_id, *sweep)
            }
            PanelMsg::FpEditorResetPadOverride(attr) => self.fp_editor_reset_pad_overrides(*attr),
            PanelMsg::FpEditorSetPadScopeSwitch(scope) => {
                self.fp_editor_set_pad_scope_switch(*scope)
            }
            PanelMsg::FpEditorSetArraySuppressedPads { array_id, mode } => {
                self.fp_editor_set_array_suppressed_pads(*array_id, *mode)
            }
            PanelMsg::FpEditorSetNextPadTemplateLibrary(v) => {
                self.fp_editor_set_next_pad_template_library(v.clone())
            }
            PanelMsg::FpEditorSetSelectedPadTemplateLibrary { idx, value } => {
                self.fp_editor_set_selected_pad_template_library(*idx, value.clone())
            }
            PanelMsg::FpEditorPickNextPadTemplate { template, library } => {
                self.fp_editor_pick_next_pad_template(template.clone(), library.clone())
            }
            PanelMsg::FpEditorPickSelectedPadTemplate {
                idx,
                template,
                library,
            } => self.fp_editor_pick_selected_pad_template(*idx, template.clone(), library.clone()),
            PanelMsg::FpEditorSetBgaSkipLetters { array_id, value } => {
                self.fp_editor_set_bga_skip_letters(*array_id, *value)
            }
            PanelMsg::FpEditorSetBgaStartRow { array_id, value } => {
                self.fp_editor_set_bga_start_row(*array_id, value.clone())
            }
            PanelMsg::FpEditorSetBgaStartCol { array_id, value } => {
                self.fp_editor_set_bga_start_col(*array_id, value.clone())
            }
            PanelMsg::FpEditorDeleteArray { array_id } => self.fp_editor_delete_array(*array_id),
            PanelMsg::FpEditorBeginRepickPolarCenter { array_id } => {
                self.fp_editor_begin_repick_polar_center(*array_id)
            }
            PanelMsg::FpEditorPatternKindPicked(array_id, kind) => {
                self.fp_editor_pattern_kind_picked(*array_id, *kind)
            }
            PanelMsg::FpEditorToggleArrayInstance {
                array_id,
                i,
                j,
                value,
            } => self.fp_editor_toggle_array_instance(*array_id, *i, *j, *value),
            PanelMsg::FpEditorToggleSnapOption(flag) => self.fp_editor_toggle_snap_option(*flag),
            PanelMsg::FpEditorSetSnapGridStep(value) => self.fp_editor_set_snap_grid_step(value),
            PanelMsg::FpEditorSetSnapDistance(value) => {
                self.handle_fp_set_snap_distance(value.clone())
            }
            PanelMsg::FpEditorSetAxisSnapRange(value) => {
                self.handle_fp_set_axis_snap_range(value.clone())
            }
            PanelMsg::FpEditorSetFootprintName(name) => {
                self.handle_fp_editor_set_footprint_name(name)
            }
            PanelMsg::FpEditorToggleSelectionFilter(kind) => {
                self.handle_fp_editor_toggle_selection_filter(kind)
            }
            PanelMsg::FpEditorOpenSelectionFilterCustom => {
                follow = self.update(Message::SelectionFilter(SelectionFilterMsg::OpenCustom));
                true
            }
            PanelMsg::FpEditorSetSnapSubTab(tab) => self.handle_fp_editor_set_snap_subtab(tab),
            PanelMsg::FpEditorSetPropsPage(page) => self.handle_fp_editor_set_props_page(page),
            PanelMsg::FpEditorSetSnappingMode(mode) => {
                self.handle_fp_editor_set_snapping_mode(mode)
            }
            PanelMsg::FpEditorGrid(grid) => {
                follow = self.handle_fp_editor_grid_msg(grid);
                true
            }
            PanelMsg::FpEditorGuideManagerAdd => self.handle_fp_editor_guide_manager_add(),
            PanelMsg::FpEditorGuideAddVertical => self.handle_fp_editor_guide_add_vertical(),
            PanelMsg::FpEditorGuideAddHorizontal => self.handle_fp_editor_guide_add_horizontal(),
            PanelMsg::FpEditorGuideDelete(idx) => self.handle_fp_editor_guide_delete(idx),
            PanelMsg::FpEditorGuideToggle(idx) => self.handle_fp_editor_guide_toggle(idx),
            PanelMsg::FpEditorGuideSetPosition(idx, raw) => {
                self.handle_fp_editor_guide_set_position(idx, raw)
            }
            PanelMsg::FpEditorSetSilkText(value) => self.handle_fp_editor_set_silk_text(value),
            PanelMsg::FpEditorDeleteSelectedSilk => self.handle_fp_editor_delete_selected_silk(),
            PanelMsg::FpEditorEditParameter { name, expr } => {
                follow = self.handle_fp_editor_edit_parameter(name, expr);
                true
            }
            PanelMsg::SchLibrarySelectSymbol(idx) => self.sch_library_select_symbol(*idx),
            PanelMsg::SchLibraryAddSymbol => self.sch_library_add_symbol(),
            PanelMsg::SchLibraryDeleteSymbol(idx) => {
                follow = self.sch_library_delete_symbol(*idx);
                true
            }
            PanelMsg::SchLibraryDeleteConfirmed(idx) => {
                self.sch_library_confirm_delete_symbol(*idx)
            }
            PanelMsg::SchLibraryDeleteCancelled => self.sch_library_cancel_delete_symbol(),
            PanelMsg::SchLibraryDeleteRebind(scope) => {
                follow = self.sch_library_rebind_delete_rows(*scope);
                true
            }
            PanelMsg::SchLibraryDeleteShowAllRows => self.sch_library_show_all_delete_rows(),
            PanelMsg::SymEditorSetPinNumber { pin_idx, value } => {
                self.sym_editor_set_pin_number(*pin_idx, value.clone())
            }
            PanelMsg::SymEditorSetPinName { pin_idx, value } => {
                self.sym_editor_set_pin_name(*pin_idx, value.clone())
            }
            PanelMsg::SymEditorSetPinLength { pin_idx, value } => {
                self.sym_editor_set_pin_length(*pin_idx, *value)
            }
            PanelMsg::SymEditorSetSymbolName(value) => {
                self.sym_editor_set_symbol_name(value.clone())
            }
            PanelMsg::SymEditorSetPinElectrical { pin_idx, value } => {
                self.sym_editor_set_pin_electrical(*pin_idx, *value)
            }
            PanelMsg::SymEditorSetPinOrientation { pin_idx, value } => {
                self.sym_editor_set_pin_orientation(*pin_idx, *value)
            }
            PanelMsg::SymEditorSetPinX { pin_idx, value } => {
                self.sym_editor_set_pin_x(*pin_idx, *value)
            }
            PanelMsg::SymEditorSetPinY { pin_idx, value } => {
                self.sym_editor_set_pin_y(*pin_idx, *value)
            }
            PanelMsg::SymEditorSelectPin(idx) => self.sym_editor_select_pin(*idx),
            PanelMsg::SymEditorSetPinDescription { pin_idx, value } => {
                self.sym_editor_mutate_pin(*pin_idx, Some("pin_description"), |pin| {
                    pin.description = value.clone()
                })
            }
            PanelMsg::SymEditorSetPinFunctionCsv { pin_idx, value } => {
                let parsed: Vec<String> = value
                    .split(',')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect();
                self.sym_editor_mutate_pin(*pin_idx, Some("pin_function"), move |pin| {
                    pin.function = parsed.clone();
                })
            }
            PanelMsg::SymEditorTogglePinDesignatorVisible(pin_idx) => {
                self.sym_editor_mutate_pin(*pin_idx, None, |pin| {
                    pin.designator_visible = !pin.designator_visible;
                })
            }
            PanelMsg::SymEditorTogglePinNameVisible(pin_idx) => {
                self.sym_editor_mutate_pin(*pin_idx, None, |pin| {
                    pin.name_visible = !pin.name_visible;
                })
            }
            PanelMsg::SymEditorTogglePinHidden(pin_idx) => {
                self.sym_editor_mutate_pin(*pin_idx, None, |pin| pin.hidden = !pin.hidden)
            }
            PanelMsg::SymEditorTogglePinLocked(pin_idx) => {
                self.sym_editor_mutate_pin(*pin_idx, None, |pin| pin.locked = !pin.locked)
            }
            PanelMsg::SymEditorSetPinSymbol {
                pin_idx,
                slot,
                value,
            } => {
                let slot = *slot;
                let value = *value;
                self.sym_editor_mutate_pin(*pin_idx, None, move |pin| match slot {
                    0 => pin.inside_symbol = value,
                    1 => pin.inside_edge_symbol = value,
                    2 => pin.outside_edge_symbol = value,
                    3 => pin.outside_symbol = value,
                    _ => {}
                })
            }
            PanelMsg::SymEditorSetPinPartNumber { pin_idx, value } => {
                self.sym_editor_mutate_pin(*pin_idx, None, |pin| pin.part_number = *value)
            }
            PanelMsg::SymEditorSelectGraphic(idx) => self.sym_editor_select_graphic(*idx),
            PanelMsg::SymEditorSelectPart(part) => self.sym_editor_select_part(*part),
            PanelMsg::SymbolProps(msg) => {
                follow = self.handle_symbol_props(msg);
                true
            }
            PanelMsg::SymEditorSetGraphicField { idx, field, value } => {
                self.sym_editor_set_graphic_field(*idx, *field, *value)
            }
            PanelMsg::SymEditorSetGraphicText { idx, value } => {
                self.sym_editor_mutate_graphic(*idx, Some(("graphic_text", 0)), |g| {
                    if let signex_library::SymbolGraphicKind::Text { content, .. } = &mut g.kind {
                        *content = value.clone();
                    }
                })
            }
            PanelMsg::SymEditorToggleGraphicFillPicker { idx } => {
                self.sym_editor_toggle_graphic_fill_picker(*idx)
            }
            PanelMsg::SymEditorOpenGraphicFillAdvanced { idx } => {
                self.sym_editor_open_graphic_fill_advanced(*idx)
            }
            PanelMsg::SymEditorCancelGraphicFillPicker => {
                self.sym_editor_cancel_graphic_fill_picker()
            }
            PanelMsg::SymEditorSetGraphicFill { idx, color } => {
                self.sym_editor_set_graphic_fill(*idx, Some(*color))
            }
            PanelMsg::SymEditorClearGraphicFill { idx } => {
                self.sym_editor_set_graphic_fill(*idx, None)
            }
            PanelMsg::SymEditorSetGraphicNoFill { idx, no_fill } => {
                self.sym_editor_set_graphic_no_fill(*idx, *no_fill)
            }
            PanelMsg::SymEditorSetSymbolDesignator(value) => {
                self.sym_editor_mutate_symbol(Some("designator"), |s| s.designator = value.clone())
            }
            PanelMsg::SymEditorSetSymbolComment(value) => {
                self.sym_editor_mutate_symbol(Some("comment"), |s| s.comment = value.clone())
            }
            PanelMsg::SymEditorSetSymbolDescription(value) => self
                .sym_editor_mutate_symbol(Some("description"), |s| s.description = value.clone()),
            PanelMsg::SymEditorSetSymbolType(value) => {
                self.sym_editor_mutate_symbol(None, |s| s.component_type = *value)
            }
            PanelMsg::SymEditorToggleSymbolMirrored => {
                self.sym_editor_mutate_symbol(None, |s| s.mirrored = !s.mirrored)
            }
            PanelMsg::SymEditorToggleLocalColorPicker(slot) => {
                self.sym_editor_toggle_local_color_picker(*slot)
            }
            PanelMsg::SymEditorOpenLocalColorAdvanced(slot) => {
                self.sym_editor_open_local_color_advanced(*slot)
            }
            PanelMsg::SymEditorCancelLocalColorPicker => {
                self.sym_editor_cancel_local_color_picker()
            }
            PanelMsg::SymEditorSetLocalColor { slot, color } => {
                self.sym_editor_set_local_color(*slot, Some(*color))
            }
            PanelMsg::SymEditorClearLocalColor(slot) => {
                self.sym_editor_set_local_color(*slot, None)
            }
            PanelMsg::SymEditorSetDisplaySheetColor(color) => {
                self.sym_editor_mutate_display(|d| d.sheet_color = *color)
            }
            PanelMsg::SymEditorToggleDisplayGrid => {
                self.sym_editor_mutate_display(|d| d.grid_visible = !d.grid_visible)
            }
            PanelMsg::SymEditorCycleDisplayGridSize => self.sym_editor_mutate_display(|d| {
                let sizes = crate::canvas::grid::GRID_SIZES_MM;
                let i = sizes
                    .iter()
                    .position(|s| (s - d.grid_size_mm).abs() < f32::EPSILON)
                    .unwrap_or(2);
                d.grid_size_mm = sizes[(i + 1) % sizes.len()];
            }),
            PanelMsg::SymEditorCycleDisplayUnit => self.sym_editor_mutate_display(|d| {
                use signex_types::coord::Unit;
                d.unit = match d.unit {
                    Unit::Mm => Unit::Mil,
                    Unit::Mil => Unit::Inch,
                    Unit::Inch => Unit::Micrometer,
                    Unit::Micrometer => Unit::Mm,
                };
            }),
            PanelMsg::FpProperties(msg) => self.fp_properties_view_changed(msg),
            _ => false,
        };
        if handled { Some(follow) } else { None }
    }
}

fn apply_graphic_field(
    g: &mut signex_library::SymbolGraphic,
    field: crate::panels::GraphicFieldId,
    value: f64,
) {
    use crate::library::editor::symbol::rect_end_for_extent;
    use crate::panels::GraphicFieldId;
    use signex_library::SymbolGraphicKind;
    if matches!(field, GraphicFieldId::StrokeWidth) {
        g.stroke_width = value;
        return;
    }
    if curve_fields::apply(&mut g.kind, field, value) {
        return;
    }
    match (&mut g.kind, field) {
        (
            SymbolGraphicKind::Rectangle { from, .. } | SymbolGraphicKind::Line { from, .. },
            GraphicFieldId::FromX,
        ) => from[0] = value,
        (
            SymbolGraphicKind::Rectangle { from, .. } | SymbolGraphicKind::Line { from, .. },
            GraphicFieldId::FromY,
        ) => from[1] = value,
        (
            SymbolGraphicKind::Rectangle { to, .. } | SymbolGraphicKind::Line { to, .. },
            GraphicFieldId::ToX,
        ) => to[0] = value,
        (
            SymbolGraphicKind::Rectangle { to, .. } | SymbolGraphicKind::Line { to, .. },
            GraphicFieldId::ToY,
        ) => to[1] = value,
        (SymbolGraphicKind::Rectangle { from, to }, GraphicFieldId::Width) => {
            to[0] = rect_end_for_extent(from[0], to[0], value)
        }
        (SymbolGraphicKind::Rectangle { from, to }, GraphicFieldId::Height) => {
            to[1] = rect_end_for_extent(from[1], to[1], value)
        }
        (
            SymbolGraphicKind::Circle { center, .. }
            | SymbolGraphicKind::Arc { center, .. }
            | SymbolGraphicKind::Pie { center, .. },
            GraphicFieldId::CenterX,
        ) => center[0] = value,
        (
            SymbolGraphicKind::Circle { center, .. }
            | SymbolGraphicKind::Arc { center, .. }
            | SymbolGraphicKind::Pie { center, .. },
            GraphicFieldId::CenterY,
        ) => center[1] = value,
        (
            SymbolGraphicKind::Circle { radius, .. }
            | SymbolGraphicKind::Arc { radius, .. }
            | SymbolGraphicKind::Pie { radius, .. },
            GraphicFieldId::Radius,
        ) => *radius = value,
        (SymbolGraphicKind::Bezier { points }, GraphicFieldId::BezierX(i)) => {
            if let Some(p) = points.get_mut(usize::from(i)) {
                p[0] = value;
            }
        }
        (SymbolGraphicKind::Bezier { points }, GraphicFieldId::BezierY(i)) => {
            if let Some(p) = points.get_mut(usize::from(i)) {
                p[1] = value;
            }
        }
        // Reduce each endpoint into `[0, 360)` on write. The Properties
        // `text_input` accepts any `f64` including negatives, and the CCW-
        // wraparound render/hit-test `rem_euclid` both endpoints anyway, so
        // this is transparent to what the user sees (reducing an endpoint by
        // a whole turn can't change the CCW sweep). But it is NOT transparent
        // to persistence: a raw negative like `end_deg = -60` survives to disk
        // and, on reload, trips `migrate_legacy_arc` (which fires on
        // `end_deg < 0.0`) into swapping the pair to its complement — a 270°
        // arc silently reloads as 90°. Normalising here keeps every persisted
        // endpoint in `[0, 360)` so the migration never sees a raw drag pair
        // it can't tell apart from a Properties edit. NOT
        // `normalize_arc_endpoints_deg`: its swap would collapse the visible
        // 270° to the 90° complement, the same round-trip loss in reverse.
        (
            SymbolGraphicKind::Arc { start_deg, .. } | SymbolGraphicKind::Pie { start_deg, .. },
            GraphicFieldId::StartDeg,
        ) => *start_deg = value.rem_euclid(360.0),
        (
            SymbolGraphicKind::Arc { end_deg, .. } | SymbolGraphicKind::Pie { end_deg, .. },
            GraphicFieldId::EndDeg,
        ) => *end_deg = value.rem_euclid(360.0),
        (SymbolGraphicKind::Text { position, .. }, GraphicFieldId::PositionX) => {
            position[0] = value
        }
        (SymbolGraphicKind::Text { position, .. }, GraphicFieldId::PositionY) => {
            position[1] = value
        }
        (SymbolGraphicKind::Text { size, .. }, GraphicFieldId::TextSize) => *size = value,
        _ => {}
    }
}

#[cfg(test)]
mod arc_field_edit_tests {
    use super::apply_graphic_field;
    use crate::panels::GraphicFieldId;
    use signex_library::{SymbolGraphic, SymbolGraphicKind};

    fn curve(kind: SymbolGraphicKind) -> SymbolGraphic {
        SymbolGraphic {
            kind,
            stroke_width: 0.15,
            fill: None,
            part_number: 1,
            body_style: 1,
            unfilled: false,
        }
    }

    /// #2838: a pie's Properties angles persist in `[0, 360)`, like an arc's.
    #[test]
    fn a_pie_angle_field_is_reduced_into_one_turn() {
        let mut g = curve(SymbolGraphicKind::Pie {
            center: [0.0, 0.0],
            radius: 2.54,
            start_deg: 0.0,
            end_deg: 90.0,
        });
        apply_graphic_field(&mut g, GraphicFieldId::EndDeg, -60.0);
        apply_graphic_field(&mut g, GraphicFieldId::Radius, 5.08);
        let SymbolGraphicKind::Pie {
            radius, end_deg, ..
        } = g.kind
        else {
            panic!("expected a Pie");
        };
        assert_eq!(end_deg, 300.0);
        assert_eq!(radius, 5.08);
    }

    /// #2838: each Bezier point row writes only its own point.
    #[test]
    fn a_bezier_point_field_writes_its_own_point() {
        let mut g = curve(SymbolGraphicKind::Bezier {
            points: [[0.0, 0.0], [1.0, 1.0], [2.0, 1.0], [3.0, 0.0]],
        });
        apply_graphic_field(&mut g, GraphicFieldId::BezierX(2), 9.0);
        apply_graphic_field(&mut g, GraphicFieldId::BezierY(2), 8.0);
        assert_eq!(
            g.kind,
            SymbolGraphicKind::Bezier {
                points: [[0.0, 0.0], [1.0, 1.0], [9.0, 8.0], [3.0, 0.0]],
            }
        );
    }

    // Regression: a Properties-panel arc-degree edit must persist endpoints
    // already reduced into [0, 360). A raw negative endpoint reaching disk
    // trips `migrate_legacy_arc` on reload (it fires on `end_deg < 0.0`) into
    // swapping the pair to its complement — a 270° arc silently reloads as
    // 90°, and the migration is idempotent so the loss is unrecoverable.
    #[test]
    fn arc_degree_edits_stay_in_range_and_preserve_sweep() {
        let mut g = SymbolGraphic {
            body_style: 1,
            kind: SymbolGraphicKind::Arc {
                center: [0.0, 0.0],
                radius: 5.0,
                start_deg: 0.0,
                end_deg: 0.0,
            },
            stroke_width: 0.0,
            fill: None,
            part_number: 0,
            unfilled: false,
        };
        apply_graphic_field(&mut g, GraphicFieldId::StartDeg, 30.0);
        apply_graphic_field(&mut g, GraphicFieldId::EndDeg, -60.0);
        let SymbolGraphicKind::Arc {
            start_deg, end_deg, ..
        } = g.kind
        else {
            panic!("expected Arc");
        };
        // Nothing < 0.0 or >= 360.0 reaches disk, so the raw-drag
        // discriminator in `migrate_legacy_arc` never fires on this edit.
        assert!((0.0..360.0).contains(&start_deg), "start {start_deg}");
        assert!((0.0..360.0).contains(&end_deg), "end {end_deg}");
        // (30, -60) is a 270° CCW arc in-session; it must persist as the same
        // 270° (30, 300), not collapse to the 90° complement (300, 30).
        assert_eq!((start_deg, end_deg), (30.0, 300.0));
    }

    /// Mockup row 123: a rectangle's Width and Height are written as its End corner,
    /// on the side the corner is on, so End X / Y follow.
    #[test]
    fn rectangle_width_and_height_move_the_end_corner() {
        let mut g = SymbolGraphic {
            body_style: 1,
            kind: SymbolGraphicKind::Rectangle {
                from: [2.0, 1.0],
                to: [-3.0, 4.0],
            },
            stroke_width: 0.0,
            fill: None,
            part_number: 0,
            unfilled: false,
        };
        apply_graphic_field(&mut g, GraphicFieldId::Width, 10.0);
        apply_graphic_field(&mut g, GraphicFieldId::Height, 6.0);
        let SymbolGraphicKind::Rectangle { from, to } = g.kind else {
            panic!("expected Rectangle");
        };
        assert_eq!(from, [2.0, 1.0], "the Start corner stays");
        assert_eq!(to, [-8.0, 7.0]);
    }

    #[test]
    fn width_and_height_leave_a_line_alone() {
        let mut g = SymbolGraphic {
            body_style: 1,
            kind: SymbolGraphicKind::Line {
                from: [0.0, 0.0],
                to: [1.0, 1.0],
            },
            stroke_width: 0.0,
            fill: None,
            part_number: 0,
            unfilled: false,
        };
        apply_graphic_field(&mut g, GraphicFieldId::Width, 10.0);
        let SymbolGraphicKind::Line { to, .. } = g.kind else {
            panic!("expected Line");
        };
        assert_eq!(to, [1.0, 1.0]);
    }
}
