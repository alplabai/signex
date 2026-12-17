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
        active_footprint_editor(self)
    }

    pub(crate) fn active_footprint_editor_mut(
        &mut self,
    ) -> Option<&mut crate::app::FootprintDocument> {
        active_footprint_editor_mut(self)
    }

    /// The document a footprint dialog opened now applies to: the board in
    /// sketch mode or the footprint in view, in the window it opens from.
    pub(crate) fn footprint_dialog_target(&self) -> Option<std::path::PathBuf> {
        footprint_dialog_target(self)
    }

    /// [`Self::footprint_editor_at_mut`], to read.
    pub(crate) fn footprint_editor_at(
        &self,
        target: &std::path::Path,
    ) -> Option<&crate::app::FootprintDocument> {
        footprint_editor_at(self, target)
    }

    /// The editor of a dialog's `target`, whatever tab main shows by then.
    /// `None` once it is closed, its board has left sketch mode, or the
    /// Import DXF card holds that sketch.
    pub(crate) fn footprint_editor_at_mut(
        &mut self,
        target: &std::path::Path,
    ) -> Option<&mut crate::app::FootprintDocument> {
        footprint_editor_at_mut(self, target)
    }

    pub(crate) fn fp_editor_set_next_pad_designator(&mut self, value: String) -> bool {
        fp_editor_set_next_pad_designator(self, value)
    }

    /// A size above zero that still makes copper with the shape is taken;
    /// anything else is refused and kept as typed text (`pad_input`).
    pub(crate) fn fp_editor_set_next_pad_size_x(&mut self, value: String) -> bool {
        fp_editor_set_next_pad_size_x(self, value)
    }

    pub(crate) fn fp_editor_set_next_pad_size_y(&mut self, value: String) -> bool {
        fp_editor_set_next_pad_size_y(self, value)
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
        fp_editor_set_next_pad_rotation(self, value)
    }

    pub(crate) fn fp_editor_set_selected_pad_rotation(
        &mut self,
        idx: usize,
        value: String,
    ) -> bool {
        fp_editor_set_selected_pad_rotation(self, idx, value)
    }

    // v0.20 — the Pad Properties / Pad Stack / Pad Features
    // form handlers. Each method mutates a slice of
    // `editor.gui.state.next_pad_defaults` so the next `add_pad_at` mints
    // a pad with the user-selected stack / feature / testpoint
    // configuration. None of these are dirty-marking on their own —
    // they're "pre-placement defaults" — but the panel `refresh` runs
    // so the form re-reads the new value.
    pub(crate) fn fp_editor_set_next_pad_shape(&mut self, shape: signex_library::PadShape) -> bool {
        fp_editor_set_next_pad_shape(self, shape)
    }
    pub(crate) fn fp_editor_set_next_pad_kind(&mut self, kind: signex_library::PadKind) -> bool {
        fp_editor_set_next_pad_kind(self, kind)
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
        fp_editor_set_next_pad_drill_diameter(self, value)
    }
    pub(crate) fn fp_editor_set_next_pad_drill_slot_length(&mut self, value: String) -> bool {
        fp_editor_set_next_pad_drill_slot_length(self, value)
    }
    /// #599, #2792 — empty clears; out of range or unreadable text leaves
    /// the stored default alone and stays in the box. Collapsing them into
    /// one `None` used to erase the value and drop the key from the saved
    /// `.snxfpt`.
    pub(crate) fn fp_editor_set_next_pad_corner_radius_pct(&mut self, value: String) -> bool {
        fp_editor_set_next_pad_corner_radius_pct(self, value)
    }
    pub(crate) fn fp_editor_set_next_pad_template(&mut self, value: String) -> bool {
        fp_editor_set_next_pad_template(self, value)
    }
    pub(crate) fn fp_editor_set_next_pad_paste_margin_top(&mut self, value: String) -> bool {
        fp_editor_set_next_pad_paste_margin_top(self, value)
    }
    pub(crate) fn fp_editor_set_next_pad_paste_margin_bottom(&mut self, value: String) -> bool {
        fp_editor_set_next_pad_paste_margin_bottom(self, value)
    }
    pub(crate) fn fp_editor_toggle_next_pad_paste_enabled_top(&mut self, on: bool) -> bool {
        fp_editor_toggle_next_pad_paste_enabled_top(self, on)
    }
    pub(crate) fn fp_editor_toggle_next_pad_paste_enabled_bottom(&mut self, on: bool) -> bool {
        fp_editor_toggle_next_pad_paste_enabled_bottom(self, on)
    }
    pub(crate) fn fp_editor_set_next_pad_mask_margin_top(&mut self, value: String) -> bool {
        fp_editor_set_next_pad_mask_margin_top(self, value)
    }
    pub(crate) fn fp_editor_set_next_pad_mask_margin_bottom(&mut self, value: String) -> bool {
        fp_editor_set_next_pad_mask_margin_bottom(self, value)
    }
    pub(crate) fn fp_editor_toggle_next_pad_mask_tented_top(&mut self, on: bool) -> bool {
        fp_editor_toggle_next_pad_mask_tented_top(self, on)
    }
    pub(crate) fn fp_editor_toggle_next_pad_mask_tented_bottom(&mut self, on: bool) -> bool {
        fp_editor_toggle_next_pad_mask_tented_bottom(self, on)
    }
    pub(crate) fn fp_editor_toggle_next_pad_thermal_relief(&mut self, on: bool) -> bool {
        fp_editor_toggle_next_pad_thermal_relief(self, on)
    }
    pub(crate) fn fp_editor_set_next_pad_feature_top(
        &mut self,
        f: signex_sketch::attr::PadFeature,
    ) -> bool {
        fp_editor_set_next_pad_feature_top(self, f)
    }
    pub(crate) fn fp_editor_set_next_pad_feature_bottom(
        &mut self,
        f: signex_sketch::attr::PadFeature,
    ) -> bool {
        fp_editor_set_next_pad_feature_bottom(self, f)
    }
    pub(crate) fn fp_editor_toggle_next_pad_testpoint_top_assembly(&mut self, on: bool) -> bool {
        fp_editor_toggle_next_pad_testpoint_top_assembly(self, on)
    }
    pub(crate) fn fp_editor_toggle_next_pad_testpoint_top_fab(&mut self, on: bool) -> bool {
        fp_editor_toggle_next_pad_testpoint_top_fab(self, on)
    }
    pub(crate) fn fp_editor_toggle_next_pad_testpoint_bottom_assembly(&mut self, on: bool) -> bool {
        fp_editor_toggle_next_pad_testpoint_bottom_assembly(self, on)
    }
    pub(crate) fn fp_editor_toggle_next_pad_testpoint_bottom_fab(&mut self, on: bool) -> bool {
        fp_editor_toggle_next_pad_testpoint_bottom_fab(self, on)
    }
}

fn active_footprint_editor(app: &Signex) -> Option<&crate::app::FootprintDocument> {
    // A board in sketch mode edits through the same editor (#2234).
    if let Some(editor) = app.board_sketch_editor() {
        return Some(editor);
    }
    let path = app
        .document_state
        .tabs
        .get(app.document_state.active_tab)
        .and_then(|t| match &t.kind {
            crate::app::TabKind::FootprintEditor(p) => Some(p.clone()),
            _ => None,
        })?;
    app.document_state.footprint_editors.get(&path)
}

fn active_footprint_editor_mut(app: &mut Signex) -> Option<&mut crate::app::FootprintDocument> {
    if app.board_sketch_editor().is_some() {
        return app.board_sketch_editor_mut();
    }
    let path = app
        .document_state
        .tabs
        .get(app.document_state.active_tab)
        .and_then(|t| match &t.kind {
            crate::app::TabKind::FootprintEditor(p) => Some(p.clone()),
            _ => None,
        })?;
    // Refused while the editor's library is being deleted, or while its
    // Import DXF card holds the sketch (#2818).
    if !app.editor_edit_allowed(&path) || app.footprint_dxf_holds(&path) {
        return None;
    }
    app.document_state.footprint_editors.get_mut(&path)
}

fn footprint_dialog_target(app: &Signex) -> Option<std::path::PathBuf> {
    match app.board_sketch_in_view() {
        Some(session) => Some(session.board_path.clone()),
        None => app.active_footprint_editor_path(),
    }
}

fn footprint_editor_at<'app>(
    app: &'app Signex,
    target: &std::path::Path,
) -> Option<&'app crate::app::FootprintDocument> {
    let sketch = app.interaction_state.board_sketch.as_ref();
    match sketch.filter(|session| session.board_path == target) {
        Some(session) => Some(&*session.editor),
        None => app.document_state.footprint_editors.get(target),
    }
}

fn footprint_editor_at_mut<'app>(
    app: &'app mut Signex,
    target: &std::path::Path,
) -> Option<&'app mut crate::app::FootprintDocument> {
    let sketch = &app.interaction_state.board_sketch;
    if sketch.as_ref().is_some_and(|s| s.board_path == target) {
        let session = app.interaction_state.board_sketch.as_mut()?;
        if session.dxf_dialog.is_some() {
            return None;
        }
        return Some(&mut *session.editor);
    }
    if !app.editor_edit_allowed(target) || app.footprint_dxf_holds(target) {
        return None;
    }
    app.document_state.footprint_editors.get_mut(target)
}

fn fp_editor_set_next_pad_designator(app: &mut Signex, value: String) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.designator_override =
            if value.is_empty() { None } else { Some(value) };
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_next_pad_size_x(app: &mut Signex, value: String) -> bool {
    let parsed = crate::numeric_field::parse_field_f64(&value).filter(|v| *v > 0.0);
    let taken = parsed.is_some_and(|parsed| {
        app.active_footprint_editor_mut().is_some_and(|editor| {
            let defaults = &mut editor.gui.state.next_pad_defaults;
            let fits = size_fits_shape(&defaults.shape, (parsed, defaults.size_y_mm));
            if fits {
                defaults.size_x_mm = parsed;
            }
            fits
        })
    });
    app.pad_field_typed(None, pad_field::SIZE_X, (!taken).then_some(value.as_str()));
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_next_pad_size_y(app: &mut Signex, value: String) -> bool {
    let parsed = crate::numeric_field::parse_field_f64(&value).filter(|v| *v > 0.0);
    let taken = parsed.is_some_and(|parsed| {
        app.active_footprint_editor_mut().is_some_and(|editor| {
            let defaults = &mut editor.gui.state.next_pad_defaults;
            let fits = size_fits_shape(&defaults.shape, (defaults.size_x_mm, parsed));
            if fits {
                defaults.size_y_mm = parsed;
            }
            fits
        })
    });
    app.pad_field_typed(None, pad_field::SIZE_Y, (!taken).then_some(value.as_str()));
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_next_pad_rotation(app: &mut Signex, value: String) -> bool {
    let parsed = crate::numeric_field::parse_field_f64(&value);
    if let Some(parsed) = parsed
        && let Some(editor) = app.active_footprint_editor_mut()
    {
        editor.gui.state.next_pad_defaults.rotation_deg = parsed;
    }
    let refused = parsed.is_none().then_some(value.as_str());
    app.pad_field_typed(None, pad_field::ROTATION, refused);
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_selected_pad_rotation(app: &mut Signex, idx: usize, value: String) -> bool {
    let parsed = crate::numeric_field::parse_field_f64(&value);
    let refused = parsed.is_none().then_some(value.as_str());
    app.pad_field_typed(Some(idx), pad_field::ROTATION, refused);
    if let Some(parsed) = parsed
        && let Some(editor) = app.active_footprint_editor_mut()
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
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_next_pad_shape(app: &mut Signex, shape: signex_library::PadShape) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        let defaults = &mut editor.gui.state.next_pad_defaults;
        defaults.shape =
            super::pad_trapezoid::seeded_trapezoid(shape, &defaults.shape, defaults.size_x_mm);
        editor.gui.canvas_cache.clear();
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_next_pad_kind(app: &mut Signex, kind: signex_library::PadKind) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.kind = kind;
        editor.gui.canvas_cache.clear();
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_next_pad_drill_diameter(app: &mut Signex, value: String) -> bool {
    app.set_next_pad_optional_mm(pad_field::DRILL_DIAMETER, &value, |d, v| {
        d.drill_diameter_mm = v
    })
}

fn fp_editor_set_next_pad_drill_slot_length(app: &mut Signex, value: String) -> bool {
    app.set_next_pad_optional_mm(pad_field::DRILL_SLOT_LENGTH, &value, |d, v| {
        d.drill_slot_length_mm = v
    })
}

fn fp_editor_set_next_pad_corner_radius_pct(app: &mut Signex, value: String) -> bool {
    let edit = fp_parse_optional_number_in(
        &value,
        numeric_input::CORNER_RADIUS_PCT_MIN,
        numeric_input::CORNER_RADIUS_PCT_MAX,
    );
    let stored = fp_resolve_optional_number("Corner radius %, new pad default", &value, edit);
    if let Some(stored) = stored
        && let Some(editor) = app.active_footprint_editor_mut()
    {
        editor.gui.state.next_pad_defaults.stack.corner_radius_pct = stored;
    }
    let refused = stored.is_none().then_some(value.as_str());
    app.pad_field_typed(None, pad_field::CORNER_RADIUS, refused);
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_next_pad_template(app: &mut Signex, value: String) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.template = value;
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_next_pad_paste_margin_top(app: &mut Signex, value: String) -> bool {
    app.set_next_pad_optional_mm(pad_field::PASTE_TOP, &value, |d, v| {
        d.stack.paste_margin_top = v
    })
}

fn fp_editor_set_next_pad_paste_margin_bottom(app: &mut Signex, value: String) -> bool {
    app.set_next_pad_optional_mm(pad_field::PASTE_BOTTOM, &value, |d, v| {
        d.stack.paste_margin_bottom = v
    })
}

fn fp_editor_toggle_next_pad_paste_enabled_top(app: &mut Signex, on: bool) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.stack.paste_enabled_top = on;
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_toggle_next_pad_paste_enabled_bottom(app: &mut Signex, on: bool) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor
            .gui
            .state
            .next_pad_defaults
            .stack
            .paste_enabled_bottom = on;
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_next_pad_mask_margin_top(app: &mut Signex, value: String) -> bool {
    app.set_next_pad_optional_mm(pad_field::MASK_TOP, &value, |d, v| {
        d.stack.mask_margin_top = v
    })
}

fn fp_editor_set_next_pad_mask_margin_bottom(app: &mut Signex, value: String) -> bool {
    app.set_next_pad_optional_mm(pad_field::MASK_BOTTOM, &value, |d, v| {
        d.stack.mask_margin_bottom = v
    })
}

fn fp_editor_toggle_next_pad_mask_tented_top(app: &mut Signex, on: bool) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.stack.mask_tented_top = on;
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_toggle_next_pad_mask_tented_bottom(app: &mut Signex, on: bool) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.stack.mask_tented_bottom = on;
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_toggle_next_pad_thermal_relief(app: &mut Signex, on: bool) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.stack.thermal_relief = on;
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_next_pad_feature_top(
    app: &mut Signex,
    f: signex_sketch::attr::PadFeature,
) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.feature_top = f;
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_next_pad_feature_bottom(
    app: &mut Signex,
    f: signex_sketch::attr::PadFeature,
) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.feature_bottom = f;
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_toggle_next_pad_testpoint_top_assembly(app: &mut Signex, on: bool) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.testpoint.top_assembly = on;
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_toggle_next_pad_testpoint_top_fab(app: &mut Signex, on: bool) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.testpoint.top_fab = on;
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_toggle_next_pad_testpoint_bottom_assembly(app: &mut Signex, on: bool) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.testpoint.bottom_assembly = on;
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_toggle_next_pad_testpoint_bottom_fab(app: &mut Signex, on: bool) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.testpoint.bottom_fab = on;
    }
    app.refresh_panel_ctx();
    true
}
