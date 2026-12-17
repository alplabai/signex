//! Footprint-editor active-tab accessors and pad-property setters —
//! the helper methods behind the `FpEditor*` pad-defaults / selected-
//! pad / sketch-pad dock-panel messages. They mutate `next_pad_defaults`
//! or the selected pad on the active `.snxfpt` editor and re-bake as
//! needed; the dispatcher in `mod.rs` routes the panel messages here.
//!
//! Text a pad field does not take is kept for the panel (`pad_input`).

use super::super::*;
use super::pad_input::optional_mm_edit;
use super::pad_trapezoid::size_fits_shape;
use crate::library::editor::footprint::pad_field;

mod selected;

impl Signex {
    /// v0.16.3 — sibling of [`Self::active_symbol_editor_mut`] for
    /// `.snxfpt` editor tabs. Drives the Properties-panel pad-defaults
    /// form so it can mutate `next_pad_defaults` without round-
    /// tripping through `LibraryMessage::PrimitiveEditorEvent`.
    /// Read-only sibling of [`active_footprint_editor_mut`].
    /// v0.18.11 — used by the Grid Properties modal open handler
    /// to seed the dialog buffers from the live snap step.
    pub(crate) fn active_footprint_editor(&self) -> Option<&crate::app::FootprintDocument> {
        // A board in sketch mode edits through the same editor (#2234).
        if let Some(editor) = self.board_sketch_editor() {
            return Some(editor);
        }
        let path = self
            .document_state
            .tabs
            .get(self.document_state.active_tab)
            .and_then(|t| match &t.kind {
                crate::app::TabKind::FootprintEditor(p) => Some(p.clone()),
                _ => None,
            })?;
        self.document_state.footprint_editors.get(&path)
    }

    pub(crate) fn active_footprint_editor_mut(
        &mut self,
    ) -> Option<&mut crate::app::FootprintDocument> {
        if self.board_sketch_editor().is_some() {
            return self.board_sketch_editor_mut();
        }
        let path = self
            .document_state
            .tabs
            .get(self.document_state.active_tab)
            .and_then(|t| match &t.kind {
                crate::app::TabKind::FootprintEditor(p) => Some(p.clone()),
                _ => None,
            })?;
        // Refused while the editor's library is being deleted, or while its
        // Import DXF card holds the sketch (#2818).
        if !self.editor_edit_allowed(&path) || self.footprint_dxf_holds(&path) {
            return None;
        }
        self.document_state.footprint_editors.get_mut(&path)
    }

    /// The document a footprint dialog opened now applies to: the board in
    /// sketch mode or the footprint in view, in the window it opens from.
    pub(crate) fn footprint_dialog_target(&self) -> Option<std::path::PathBuf> {
        match self.board_sketch_in_view() {
            Some(session) => Some(session.board_path.clone()),
            None => self.active_footprint_editor_path(),
        }
    }

    /// [`Self::footprint_editor_at_mut`], to read.
    pub(crate) fn footprint_editor_at(
        &self,
        target: &std::path::Path,
    ) -> Option<&crate::app::FootprintDocument> {
        let sketch = self.interaction_state.board_sketch.as_ref();
        match sketch.filter(|session| session.board_path == target) {
            Some(session) => Some(&*session.editor),
            None => self.document_state.footprint_editors.get(target),
        }
    }

    /// The editor of a dialog's `target`, whatever tab main shows by then.
    /// `None` once it is closed, its board has left sketch mode, or the
    /// Import DXF card holds that sketch.
    pub(crate) fn footprint_editor_at_mut(
        &mut self,
        target: &std::path::Path,
    ) -> Option<&mut crate::app::FootprintDocument> {
        let sketch = &self.interaction_state.board_sketch;
        if sketch.as_ref().is_some_and(|s| s.board_path == target) {
            let session = self.interaction_state.board_sketch.as_mut()?;
            if session.dxf_dialog.is_some() {
                return None;
            }
            return Some(&mut *session.editor);
        }
        if !self.editor_edit_allowed(target) || self.footprint_dxf_holds(target) {
            return None;
        }
        self.document_state.footprint_editors.get_mut(target)
    }

    pub(crate) fn fp_editor_set_next_pad_designator(&mut self, value: String) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.designator_override =
                if value.is_empty() { None } else { Some(value) };
        }
        self.refresh_panel_ctx();
        true
    }

    /// A size above zero that still makes copper with the shape is taken;
    /// anything else is refused and kept as typed text (`pad_input`).
    pub(crate) fn fp_editor_set_next_pad_size_x(&mut self, value: String) -> bool {
        let parsed = crate::numeric_field::parse_field_f64(&value).filter(|v| *v > 0.0);
        let taken = parsed.is_some_and(|parsed| {
            self.active_footprint_editor_mut().is_some_and(|editor| {
                let defaults = &mut editor.gui.state.next_pad_defaults;
                let fits = size_fits_shape(&defaults.shape, (parsed, defaults.size_y_mm));
                if fits {
                    defaults.size_x_mm = parsed;
                }
                fits
            })
        });
        self.pad_field_typed(None, pad_field::SIZE_X, (!taken).then_some(value.as_str()));
        self.refresh_panel_ctx();
        true
    }

    pub(crate) fn fp_editor_set_next_pad_size_y(&mut self, value: String) -> bool {
        let parsed = crate::numeric_field::parse_field_f64(&value).filter(|v| *v > 0.0);
        let taken = parsed.is_some_and(|parsed| {
            self.active_footprint_editor_mut().is_some_and(|editor| {
                let defaults = &mut editor.gui.state.next_pad_defaults;
                let fits = size_fits_shape(&defaults.shape, (defaults.size_x_mm, parsed));
                if fits {
                    defaults.size_y_mm = parsed;
                }
                fits
            })
        });
        self.pad_field_typed(None, pad_field::SIZE_Y, (!taken).then_some(value.as_str()));
        self.refresh_panel_ctx();
        true
    }

    pub(crate) fn fp_editor_set_next_pad_side(
        &mut self,
        side: crate::library::editor::footprint::state::PadSide,
    ) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.side = side;
        }
        self.refresh_panel_ctx();
        true
    }

    pub(crate) fn fp_editor_set_next_pad_rotation(&mut self, value: String) -> bool {
        let parsed = crate::numeric_field::parse_field_f64(&value);
        if let Some(parsed) = parsed
            && let Some(editor) = self.active_footprint_editor_mut()
        {
            editor.gui.state.next_pad_defaults.rotation_deg = parsed;
        }
        let refused = parsed.is_none().then_some(value.as_str());
        self.pad_field_typed(None, pad_field::ROTATION, refused);
        self.refresh_panel_ctx();
        true
    }

    pub(crate) fn fp_editor_set_selected_pad_rotation(
        &mut self,
        idx: usize,
        value: String,
    ) -> bool {
        let parsed = crate::numeric_field::parse_field_f64(&value);
        let refused = parsed.is_none().then_some(value.as_str());
        self.pad_field_typed(Some(idx), pad_field::ROTATION, refused);
        if let Some(parsed) = parsed
            && let Some(editor) = self.active_footprint_editor_mut()
        {
            editor.record_edit(Some(("pad_rotation", idx as u128)), |editor| {
                if editor.draft.content.pads.get(idx).is_none() {
                    return false;
                }
                editor.with_parts(|_, content, primitive| {
                    use crate::library::editor::footprint::pad_to_sketch;
                    let Some(pad) = content.pads.get_mut(idx) else {
                        return;
                    };
                    pad.rotation_deg = parsed;
                    // The pad FRAME moved, exactly as it does on
                    // the active-bar Rotate arm — so the sidecar
                    // is regenerated through its one owner, not
                    // re-placed corner by corner. Moving only the
                    // four bbox corners turns them into the new
                    // frame and leaves a parametric shape's
                    // anchors in the old one, which is a
                    // self-crossing outline rather than a stale
                    // one.
                    if !pad_to_sketch::remint_pad_geometry(pad, primitive) {
                        pad_to_sketch::warn_profile_pad_untransformed("Rotate", &pad.number);
                    }
                    crate::app::FootprintContent::sync_pads_to_primitive(content, primitive);
                });
                editor.mark_dirty();
                editor.gui.canvas_cache.clear();
                true
            });
        }
        self.refresh_panel_ctx();
        true
    }

    // v0.20 — the Pad Properties / Pad Stack / Pad Features
    // form handlers. Each method mutates a slice of
    // `editor.gui.state.next_pad_defaults` so the next `add_pad_at` mints
    // a pad with the user-selected stack / feature / testpoint
    // configuration. None of these are dirty-marking on their own —
    // they're "pre-placement defaults" — but the panel `refresh` runs
    // so the form re-reads the new value.
    pub(crate) fn fp_editor_set_next_pad_shape(&mut self, shape: signex_library::PadShape) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            let defaults = &mut editor.gui.state.next_pad_defaults;
            defaults.shape =
                super::pad_trapezoid::seeded_trapezoid(shape, &defaults.shape, defaults.size_x_mm);
            editor.gui.canvas_cache.clear();
        }
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_set_next_pad_kind(&mut self, kind: signex_library::PadKind) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.kind = kind;
            editor.gui.canvas_cache.clear();
        }
        self.refresh_panel_ctx();
        true
    }
    /// An optional-mm next-pad default: empty clears it, a number is
    /// stored through `set`, other text is refused and kept for the panel.
    pub(super) fn set_next_pad_optional_mm(
        &mut self,
        field: &str,
        value: &str,
        set: impl FnOnce(&mut crate::library::editor::footprint::NextPadDefaults, Option<f64>),
    ) -> bool {
        match optional_mm_edit(value) {
            Some(parsed) => {
                if let Some(editor) = self.active_footprint_editor_mut() {
                    set(&mut editor.gui.state.next_pad_defaults, parsed);
                }
                self.pad_field_typed(None, field, None);
            }
            None => self.pad_field_typed(None, field, Some(value)),
        }
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_set_next_pad_drill_diameter(&mut self, value: String) -> bool {
        self.set_next_pad_optional_mm(pad_field::DRILL_DIAMETER, &value, |d, v| {
            d.drill_diameter_mm = v
        })
    }
    pub(crate) fn fp_editor_set_next_pad_drill_slot_length(&mut self, value: String) -> bool {
        self.set_next_pad_optional_mm(pad_field::DRILL_SLOT_LENGTH, &value, |d, v| {
            d.drill_slot_length_mm = v
        })
    }
    /// #599, #2792 — empty clears; out of range or unreadable text leaves
    /// the stored default alone and stays in the box. Collapsing them into
    /// one `None` used to erase the value and drop the key from the saved
    /// `.snxfpt`.
    pub(crate) fn fp_editor_set_next_pad_corner_radius_pct(&mut self, value: String) -> bool {
        let edit = fp_parse_optional_number_in(
            &value,
            numeric_input::CORNER_RADIUS_PCT_MIN,
            numeric_input::CORNER_RADIUS_PCT_MAX,
        );
        let stored = fp_resolve_optional_number("Corner radius %, new pad default", &value, edit);
        if let Some(stored) = stored
            && let Some(editor) = self.active_footprint_editor_mut()
        {
            editor.gui.state.next_pad_defaults.stack.corner_radius_pct = stored;
        }
        let refused = stored.is_none().then_some(value.as_str());
        self.pad_field_typed(None, pad_field::CORNER_RADIUS, refused);
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_set_next_pad_template(&mut self, value: String) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.template = value;
        }
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_set_next_pad_paste_margin_top(&mut self, value: String) -> bool {
        self.set_next_pad_optional_mm(pad_field::PASTE_TOP, &value, |d, v| {
            d.stack.paste_margin_top = v
        })
    }
    pub(crate) fn fp_editor_set_next_pad_paste_margin_bottom(&mut self, value: String) -> bool {
        self.set_next_pad_optional_mm(pad_field::PASTE_BOTTOM, &value, |d, v| {
            d.stack.paste_margin_bottom = v
        })
    }
    pub(crate) fn fp_editor_toggle_next_pad_paste_enabled_top(&mut self, on: bool) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.stack.paste_enabled_top = on;
        }
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_toggle_next_pad_paste_enabled_bottom(&mut self, on: bool) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor
                .gui
                .state
                .next_pad_defaults
                .stack
                .paste_enabled_bottom = on;
        }
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_set_next_pad_mask_margin_top(&mut self, value: String) -> bool {
        self.set_next_pad_optional_mm(pad_field::MASK_TOP, &value, |d, v| {
            d.stack.mask_margin_top = v
        })
    }
    pub(crate) fn fp_editor_set_next_pad_mask_margin_bottom(&mut self, value: String) -> bool {
        self.set_next_pad_optional_mm(pad_field::MASK_BOTTOM, &value, |d, v| {
            d.stack.mask_margin_bottom = v
        })
    }
    pub(crate) fn fp_editor_toggle_next_pad_mask_tented_top(&mut self, on: bool) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.stack.mask_tented_top = on;
        }
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_toggle_next_pad_mask_tented_bottom(&mut self, on: bool) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.stack.mask_tented_bottom = on;
        }
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_toggle_next_pad_thermal_relief(&mut self, on: bool) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.stack.thermal_relief = on;
        }
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_set_next_pad_feature_top(
        &mut self,
        f: signex_sketch::attr::PadFeature,
    ) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.feature_top = f;
        }
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_set_next_pad_feature_bottom(
        &mut self,
        f: signex_sketch::attr::PadFeature,
    ) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.feature_bottom = f;
        }
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_toggle_next_pad_testpoint_top_assembly(&mut self, on: bool) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.testpoint.top_assembly = on;
        }
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_toggle_next_pad_testpoint_top_fab(&mut self, on: bool) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.testpoint.top_fab = on;
        }
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_toggle_next_pad_testpoint_bottom_assembly(&mut self, on: bool) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.testpoint.bottom_assembly = on;
        }
        self.refresh_panel_ctx();
        true
    }
    pub(crate) fn fp_editor_toggle_next_pad_testpoint_bottom_fab(&mut self, on: bool) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.next_pad_defaults.testpoint.bottom_fab = on;
        }
        self.refresh_panel_ctx();
        true
    }
}
