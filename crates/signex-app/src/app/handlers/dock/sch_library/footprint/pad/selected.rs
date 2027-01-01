//! Selected-pad and sketch-pad property setters on the active footprint editor.

use super::*;

impl Signex {
    // v0.20 — Selected-pad editing handlers. Each one mutates a slice
    // of `content.pads[idx]` and dirty-marks the editor + clears the
    // canvas cache so the new value renders. The `with_parts` block
    // syncs the pad list back onto the underlying primitive so the
    // saved file picks up the change.
    pub(in crate::app::handlers::dock::sch_library) fn with_selected_pad<F>(
        &mut self,
        idx: usize,
        f: F,
    ) -> bool
    where
        F: FnOnce(&mut crate::library::editor::footprint::state::EditorPad),
    {
        self.with_selected_pad_field(idx, None, f)
    }

    /// [`Self::with_selected_pad`] for a text-input field: `field`
    /// names it, so keystrokes into the same pad's same field share
    /// one undo step instead of one per character.
    pub(in crate::app::handlers::dock::sch_library) fn with_selected_pad_field<F>(
        &mut self,
        idx: usize,
        field: Option<&'static str>,
        f: F,
    ) -> bool
    where
        F: FnOnce(&mut crate::library::editor::footprint::state::EditorPad),
    {
        // A patterned pad's edit waits for "This pad / All pads" (mockup row 192, item D1).
        let Some(f) = crate::app::FootprintDocument::hold_patterned_pad_edit(
            self.active_footprint_editor_mut(),
            idx,
            f,
        ) else {
            self.refresh_panel_ctx();
            return true;
        };
        if let Some(editor) = self.active_footprint_editor_mut() {
            let key = field.map(|name| (name, idx as u128));
            editor.record_edit(key, |editor| {
                if editor.draft.content.pads.get(idx).is_none() {
                    return false;
                }
                editor.with_parts(|_, content, primitive| {
                    use crate::library::editor::footprint::pad_to_sketch;
                    let Some(pad) = content.pads.get_mut(idx) else {
                        return;
                    };
                    // This funnel carries `size_mm` and `shape` edits.
                    // A size change moves the outline extents; a shape
                    // change replaces the outline outright — a Rect
                    // that becomes a RoundRect owns arcs and anchors
                    // that were never minted, and the corner mover
                    // cannot mint them. Both are re-mints.
                    //
                    // But only when the geometry ACTUALLY changed. A
                    // re-mint drops the constraints the user authored
                    // against the outline, and most of what comes
                    // through this funnel is an ordinary field edit —
                    // designator, layers, testpoint flags. Wiping
                    // their constraints on every keystroke would be
                    // far worse than the bug being fixed.
                    let before = (pad.shape.clone(), pad.size_mm);
                    f(pad);
                    let changed = (pad.shape.clone(), pad.size_mm) != before;
                    if changed {
                        if !pad_to_sketch::remint_pad_geometry(pad, primitive) {
                            pad_to_sketch::warn_profile_pad_untransformed("Edit", &pad.number);
                        }
                    } else {
                        // Pure non-geometry edit: the outline is still
                        // correct, so leave the entities — and the
                        // constraints on them — exactly where they are.
                        pad_to_sketch::mirror_move_pad_in_sketch(pad, primitive);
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

    /// v0.21 — sketch-mode counterpart of `with_selected_pad`. Looks
    /// up the sketch entity by id, runs the closure on its `PadAttr`
    /// (creating one only if it already exists; non-pad entities are
    /// silently skipped), then dirty-marks the editor + clears the
    /// canvas cache. Solve+bake is queued on the next mutation cycle.
    pub(in crate::app::handlers::dock::sch_library) fn with_selected_sketch_pad<F>(
        &mut self,
        id: signex_sketch::id::SketchEntityId,
        f: F,
    ) -> bool
    where
        F: FnOnce(&mut signex_sketch::attr::PadAttr),
    {
        with_selected_sketch_pad(self, id, f)
    }

    /// [`Self::with_selected_sketch_pad`] for a text-input field: keystrokes
    /// into the same pad's `field` share one undo step.
    pub(in crate::app::handlers::dock::sch_library::footprint) fn with_selected_sketch_pad_field<
        F,
    >(
        &mut self,
        id: signex_sketch::id::SketchEntityId,
        field: Option<&'static str>,
        f: F,
    ) -> bool
    where
        F: FnOnce(&mut signex_sketch::attr::PadAttr),
    {
        with_selected_sketch_pad_field(self, id, field, f)
    }
    pub(crate) fn fp_editor_set_selected_pad_designator(
        &mut self,
        idx: usize,
        value: String,
    ) -> bool {
        fp_editor_set_selected_pad_designator(self, idx, value)
    }
    pub(crate) fn fp_editor_set_selected_pad_side(
        &mut self,
        idx: usize,
        side: crate::library::editor::footprint::state::PadSide,
    ) -> bool {
        use crate::library::editor::footprint::state::PadSide;
        use signex_library::LayerId;
        let layers = match side {
            PadSide::Top => vec![
                LayerId::new("F.Cu"),
                LayerId::new("F.Mask"),
                LayerId::new("F.Paste"),
            ],
            PadSide::Bottom => vec![
                LayerId::new("B.Cu"),
                LayerId::new("B.Mask"),
                LayerId::new("B.Paste"),
            ],
            PadSide::All => vec![
                LayerId::new("*.Cu"),
                LayerId::new("F.Mask"),
                LayerId::new("B.Mask"),
            ],
        };
        let default_drill = self
            .active_footprint_editor_mut()
            .and_then(|editor| editor.gui.state.next_pad_defaults.drill_diameter_mm)
            .unwrap_or(crate::library::editor::footprint::state::DEFAULT_THROUGH_HOLE_DRILL_MM);
        self.with_selected_pad(idx, |pad| {
            pad.layers = layers;
            pad.apply_side_drill(side, default_drill);
        });
        true
    }
    pub(crate) fn fp_editor_set_selected_pad_shape(
        &mut self,
        idx: usize,
        shape: signex_library::PadShape,
    ) -> bool {
        fp_editor_set_selected_pad_shape(self, idx, shape)
    }
    pub(crate) fn fp_editor_set_selected_pad_kind(
        &mut self,
        idx: usize,
        kind: signex_library::PadKind,
    ) -> bool {
        fp_editor_set_selected_pad_kind(self, idx, kind)
    }
    pub(crate) fn fp_editor_set_selected_pad_size_x(&mut self, idx: usize, value: String) -> bool {
        fp_editor_set_selected_pad_size_x(self, idx, value)
    }
    pub(crate) fn fp_editor_set_selected_pad_size_y(&mut self, idx: usize, value: String) -> bool {
        fp_editor_set_selected_pad_size_y(self, idx, value)
    }
    /// A size of the selected pad (`axis` 0 is X, 1 is Y): taken when it
    /// is above zero and the shape still makes copper, else refused and
    /// kept as typed text for the panel.
    fn set_selected_pad_size(&mut self, idx: usize, axis: usize, value: &str) -> bool {
        set_selected_pad_size(self, idx, axis, value)
    }
    /// An optional-mm field of the selected pad: empty clears it, a number
    /// is stored through `set` (one undo step per field while typing), and
    /// other text is refused and kept for the panel.
    pub(in crate::app::handlers::dock::sch_library::footprint) fn set_selected_pad_optional_mm(
        &mut self,
        idx: usize,
        (field, undo_key): (&'static str, &'static str),
        value: &str,
        set: impl FnOnce(&mut crate::library::editor::footprint::EditorPad, Option<f64>),
    ) -> bool {
        match optional_mm_edit(value) {
            Some(parsed) => {
                self.pad_field_typed(Some(idx), field, None);
                self.with_selected_pad_field(idx, Some(undo_key), |pad| set(pad, parsed));
            }
            None => self.pad_field_refused(Some(idx), field, value),
        }
        true
    }
    pub(crate) fn fp_editor_set_selected_pad_drill_diameter(
        &mut self,
        idx: usize,
        value: String,
    ) -> bool {
        fp_editor_set_selected_pad_drill_diameter(self, idx, value)
    }
    /// Slot length of the selected pad's drill; empty clears it back to
    /// a round hole. Without a drill there is nothing to slot, so the
    /// value is not stored on a drill-less pad.
    pub(crate) fn fp_editor_set_selected_pad_drill_slot_length(
        &mut self,
        idx: usize,
        value: String,
    ) -> bool {
        fp_editor_set_selected_pad_drill_slot_length(self, idx, value)
    }
    /// #599 — sibling of [`Self::fp_editor_set_next_pad_corner_radius_pct`];
    /// an unreadable buffer is refused rather than written as `None`.
    pub(crate) fn fp_editor_set_selected_pad_corner_radius_pct(
        &mut self,
        idx: usize,
        value: String,
    ) -> bool {
        fp_editor_set_selected_pad_corner_radius_pct(self, idx, value)
    }
    pub(crate) fn fp_editor_set_selected_pad_template(
        &mut self,
        idx: usize,
        value: String,
    ) -> bool {
        fp_editor_set_selected_pad_template(self, idx, value)
    }
    /// A Template row for the next pad: the name and its library together.
    pub(crate) fn fp_editor_pick_next_pad_template(
        &mut self,
        template: String,
        library: String,
    ) -> bool {
        fp_editor_pick_next_pad_template(self, template, library)
    }
    /// A Template row for the selected pad, as one undo step.
    pub(crate) fn fp_editor_pick_selected_pad_template(
        &mut self,
        idx: usize,
        template: String,
        library: String,
    ) -> bool {
        fp_editor_pick_selected_pad_template(self, idx, template, library)
    }
    pub(crate) fn fp_editor_set_selected_pad_paste_margin_top(
        &mut self,
        idx: usize,
        value: String,
    ) -> bool {
        fp_editor_set_selected_pad_paste_margin_top(self, idx, value)
    }
    pub(crate) fn fp_editor_set_selected_pad_paste_margin_bottom(
        &mut self,
        idx: usize,
        value: String,
    ) -> bool {
        fp_editor_set_selected_pad_paste_margin_bottom(self, idx, value)
    }
    pub(crate) fn fp_editor_toggle_selected_pad_paste_enabled_top(
        &mut self,
        idx: usize,
        on: bool,
    ) -> bool {
        fp_editor_toggle_selected_pad_paste_enabled_top(self, idx, on)
    }
    pub(crate) fn fp_editor_toggle_selected_pad_paste_enabled_bottom(
        &mut self,
        idx: usize,
        on: bool,
    ) -> bool {
        fp_editor_toggle_selected_pad_paste_enabled_bottom(self, idx, on)
    }
    pub(crate) fn fp_editor_set_selected_pad_mask_margin_top(
        &mut self,
        idx: usize,
        value: String,
    ) -> bool {
        fp_editor_set_selected_pad_mask_margin_top(self, idx, value)
    }
    pub(crate) fn fp_editor_set_selected_pad_mask_margin_bottom(
        &mut self,
        idx: usize,
        value: String,
    ) -> bool {
        fp_editor_set_selected_pad_mask_margin_bottom(self, idx, value)
    }
    pub(crate) fn fp_editor_toggle_selected_pad_mask_tented_top(
        &mut self,
        idx: usize,
        on: bool,
    ) -> bool {
        fp_editor_toggle_selected_pad_mask_tented_top(self, idx, on)
    }
    pub(crate) fn fp_editor_toggle_selected_pad_mask_tented_bottom(
        &mut self,
        idx: usize,
        on: bool,
    ) -> bool {
        fp_editor_toggle_selected_pad_mask_tented_bottom(self, idx, on)
    }
    pub(crate) fn fp_editor_toggle_selected_pad_thermal_relief(
        &mut self,
        idx: usize,
        on: bool,
    ) -> bool {
        fp_editor_toggle_selected_pad_thermal_relief(self, idx, on)
    }
    pub(crate) fn fp_editor_set_selected_pad_feature_top(
        &mut self,
        idx: usize,
        value: signex_sketch::attr::PadFeature,
    ) -> bool {
        fp_editor_set_selected_pad_feature_top(self, idx, value)
    }
    pub(crate) fn fp_editor_set_selected_pad_feature_bottom(
        &mut self,
        idx: usize,
        value: signex_sketch::attr::PadFeature,
    ) -> bool {
        fp_editor_set_selected_pad_feature_bottom(self, idx, value)
    }
    pub(crate) fn fp_editor_toggle_selected_pad_testpoint_top_assembly(
        &mut self,
        idx: usize,
        on: bool,
    ) -> bool {
        fp_editor_toggle_selected_pad_testpoint_top_assembly(self, idx, on)
    }
    pub(crate) fn fp_editor_toggle_selected_pad_testpoint_top_fab(
        &mut self,
        idx: usize,
        on: bool,
    ) -> bool {
        fp_editor_toggle_selected_pad_testpoint_top_fab(self, idx, on)
    }
    pub(crate) fn fp_editor_toggle_selected_pad_testpoint_bottom_assembly(
        &mut self,
        idx: usize,
        on: bool,
    ) -> bool {
        fp_editor_toggle_selected_pad_testpoint_bottom_assembly(self, idx, on)
    }
    pub(crate) fn fp_editor_toggle_selected_pad_testpoint_bottom_fab(
        &mut self,
        idx: usize,
        on: bool,
    ) -> bool {
        fp_editor_toggle_selected_pad_testpoint_bottom_fab(self, idx, on)
    }

    // v0.20/v0.21 — Pad Stack tab + placement-default Net / Locked /
    // Electrical Type / Hole detail / Plated toggles. Each mutates a
    // slice of `editor.gui.state.next_pad_defaults` (or `pad_stack_tab`)
    // so the next placement click picks up the new value; the panel
    // refresh re-reads the form.
    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_set_pad_stack_tab(
        &mut self,
        tab: &crate::library::editor::footprint::state::PadStackTab,
    ) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.pad_stack_tab = *tab;
        }
        self.refresh_panel_ctx();
        true
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_set_next_pad_electrical_type(
        &mut self,
        v: &signex_sketch::attr::ElectricalType,
    ) -> bool {
        handle_fp_editor_set_next_pad_electrical_type(self, v)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_set_next_pad_net(
        &mut self,
        v: &str,
    ) -> bool {
        handle_fp_editor_set_next_pad_net(self, v)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_toggle_next_pad_locked(
        &mut self,
        on: &bool,
    ) -> bool {
        handle_fp_editor_toggle_next_pad_locked(self, on)
    }

    /// #599 — an unreadable rotation leaves the stored default alone
    /// instead of clearing it.
    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_set_next_pad_hole_rotation(
        &mut self,
        v: &str,
    ) -> bool {
        handle_fp_editor_set_next_pad_hole_rotation(self, v)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_toggle_next_pad_plated(
        &mut self,
        plated: &bool,
    ) -> bool {
        handle_fp_editor_toggle_next_pad_plated(self, plated)
    }
}

fn with_selected_sketch_pad<F>(
    app: &mut Signex,
    id: signex_sketch::id::SketchEntityId,
    f: F,
) -> bool
where
    F: FnOnce(&mut signex_sketch::attr::PadAttr),
{
    app.with_selected_sketch_pad_field(id, None, f)
}

fn with_selected_sketch_pad_field<F>(
    app: &mut Signex,
    id: signex_sketch::id::SketchEntityId,
    field: Option<&'static str>,
    f: F,
) -> bool
where
    F: FnOnce(&mut signex_sketch::attr::PadAttr),
{
    if let Some(editor) = app.active_footprint_editor_mut() {
        let key = field.map(|name| (name, id.0.as_u128()));
        editor.record_edit(key, |editor| {
            let sketch = editor.primitive_mut().sketch.as_mut();
            let Some(sketch) = sketch else {
                return false;
            };
            let Some(attr) = sketch
                .entities
                .iter_mut()
                .find(|e| e.id == id)
                .and_then(|e| e.pad.as_mut())
            else {
                return false;
            };
            f(attr);
            editor.mark_dirty();
            editor.gui.canvas_cache.clear();
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_selected_pad_designator(app: &mut Signex, idx: usize, value: String) -> bool {
    use super::super::pin_one_rename;
    // The Pin 1 marker follows the pad being typed in, from the run's
    // start (#4219).
    let start = app
        .active_footprint_editor_mut()
        .map(|editor| pin_one_rename::run_start(editor, idx));
    app.with_selected_pad_field(idx, Some("pad_number"), |pad| pad.number = value);
    let editor = app.active_footprint_editor_mut();
    let followed = start
        .zip(editor)
        .is_some_and(|(start, editor)| pin_one_rename::follow_from(editor, start));
    if followed {
        app.refresh_panel_ctx();
    }
    true
}

fn fp_editor_set_selected_pad_shape(
    app: &mut Signex,
    idx: usize,
    shape: signex_library::PadShape,
) -> bool {
    // A pad drawn from a sketch profile asks before its outline is
    // replaced (mockup row 219).
    if crate::library::editor::footprint::hold_custom_shape_change(
        app.active_footprint_editor_mut(),
        idx,
        &shape,
    ) {
        return true;
    }
    app.with_selected_pad(idx, |pad| {
        pad.shape = super::super::pad_trapezoid::seeded_trapezoid(shape, &pad.shape, pad.size_mm.0);
    });
    true
}

fn fp_editor_set_selected_pad_kind(
    app: &mut Signex,
    idx: usize,
    kind: signex_library::PadKind,
) -> bool {
    app.with_selected_pad(idx, |pad| pad.kind = kind);
    true
}

fn fp_editor_set_selected_pad_size_x(app: &mut Signex, idx: usize, value: String) -> bool {
    app.set_selected_pad_size(idx, 0, &value)
}

fn fp_editor_set_selected_pad_size_y(app: &mut Signex, idx: usize, value: String) -> bool {
    app.set_selected_pad_size(idx, 1, &value)
}

fn set_selected_pad_size(app: &mut Signex, idx: usize, axis: usize, value: &str) -> bool {
    let (field, undo_key) = if axis == 0 {
        (pad_field::SIZE_X, "pad_size_x")
    } else {
        (pad_field::SIZE_Y, "pad_size_y")
    };
    let with_axis = |size: (f64, f64), v: f64| if axis == 0 { (v, size.1) } else { (size.0, v) };
    let parsed = crate::numeric_field::parse_field_f64(value).filter(|v| *v > 0.0);
    let fits = parsed.is_some_and(|v| {
        app.active_footprint_editor()
            .and_then(|editor| editor.draft.content.pads.get(idx))
            .is_some_and(|pad| size_fits_shape(&pad.shape, with_axis(pad.size_mm, v)))
    });
    match parsed {
        Some(v) if fits => {
            app.pad_field_typed(Some(idx), field, None);
            app.with_selected_pad_field(idx, Some(undo_key), |pad| {
                if size_fits_shape(&pad.shape, with_axis(pad.size_mm, v)) {
                    pad.size_mm = with_axis(pad.size_mm, v);
                }
            });
        }
        _ => app.pad_field_refused(Some(idx), field, value),
    }
    true
}

fn fp_editor_set_selected_pad_drill_diameter(app: &mut Signex, idx: usize, value: String) -> bool {
    let keys = (pad_field::DRILL_DIAMETER, "pad_drill_diameter");
    app.set_selected_pad_optional_mm(idx, keys, &value, |pad, parsed| {
        pad.drill_diameter_mm = parsed;
        // A slot length belongs to a drill; with no drill it must
        // not survive to resurface when a diameter is typed again.
        if parsed.is_none() {
            pad.passthrough.drill_slot_length_mm = None;
        }
    })
}

fn fp_editor_set_selected_pad_drill_slot_length(
    app: &mut Signex,
    idx: usize,
    value: String,
) -> bool {
    let keys = (pad_field::DRILL_SLOT_LENGTH, "pad_drill_slot_length");
    app.set_selected_pad_optional_mm(idx, keys, &value, |pad, parsed| {
        if pad.drill_diameter_mm.is_some() {
            pad.passthrough.drill_slot_length_mm = parsed;
        }
    })
}

fn fp_editor_set_selected_pad_corner_radius_pct(
    app: &mut Signex,
    idx: usize,
    value: String,
) -> bool {
    let edit = fp_parse_optional_number_in(
        &value,
        numeric_input::CORNER_RADIUS_PCT_MIN,
        numeric_input::CORNER_RADIUS_PCT_MAX,
    );
    match fp_resolve_optional_number("Corner radius %, selected pad", &value, edit) {
        Some(stored) => {
            app.pad_field_typed(Some(idx), pad_field::CORNER_RADIUS, None);
            app.with_selected_pad_field(idx, Some("pad_corner_radius"), |pad| {
                pad.stack.corner_radius_pct = stored
            });
        }
        None => app.pad_field_refused(Some(idx), pad_field::CORNER_RADIUS, &value),
    }
    true
}

fn fp_editor_set_selected_pad_template(app: &mut Signex, idx: usize, value: String) -> bool {
    app.with_selected_pad_field(idx, Some("pad_template"), |pad| pad.template = value);
    true
}

fn fp_editor_pick_next_pad_template(app: &mut Signex, template: String, library: String) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.template = template;
        editor.gui.state.next_pad_defaults.template_library = library;
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_pick_selected_pad_template(
    app: &mut Signex,
    idx: usize,
    template: String,
    library: String,
) -> bool {
    app.with_selected_pad_field(idx, None, |pad| {
        pad.template = template;
        pad.template_library = library;
    });
    true
}

fn fp_editor_set_selected_pad_paste_margin_top(
    app: &mut Signex,
    idx: usize,
    value: String,
) -> bool {
    let keys = (pad_field::PASTE_TOP, "pad_paste_margin_top");
    app.set_selected_pad_optional_mm(idx, keys, &value, |pad, parsed| {
        pad.stack.paste_margin_top = parsed
    })
}

fn fp_editor_set_selected_pad_paste_margin_bottom(
    app: &mut Signex,
    idx: usize,
    value: String,
) -> bool {
    let keys = (pad_field::PASTE_BOTTOM, "pad_paste_margin_bottom");
    app.set_selected_pad_optional_mm(idx, keys, &value, |pad, parsed| {
        pad.stack.paste_margin_bottom = parsed
    })
}

fn fp_editor_toggle_selected_pad_paste_enabled_top(app: &mut Signex, idx: usize, on: bool) -> bool {
    app.with_selected_pad(idx, |pad| pad.stack.paste_enabled_top = on);
    true
}

fn fp_editor_toggle_selected_pad_paste_enabled_bottom(
    app: &mut Signex,
    idx: usize,
    on: bool,
) -> bool {
    app.with_selected_pad(idx, |pad| pad.stack.paste_enabled_bottom = on);
    true
}

fn fp_editor_set_selected_pad_mask_margin_top(app: &mut Signex, idx: usize, value: String) -> bool {
    let keys = (pad_field::MASK_TOP, "pad_mask_margin_top");
    app.set_selected_pad_optional_mm(idx, keys, &value, |pad, parsed| {
        pad.stack.mask_margin_top = parsed
    })
}

fn fp_editor_set_selected_pad_mask_margin_bottom(
    app: &mut Signex,
    idx: usize,
    value: String,
) -> bool {
    let keys = (pad_field::MASK_BOTTOM, "pad_mask_margin_bottom");
    app.set_selected_pad_optional_mm(idx, keys, &value, |pad, parsed| {
        pad.stack.mask_margin_bottom = parsed
    })
}

fn fp_editor_toggle_selected_pad_mask_tented_top(app: &mut Signex, idx: usize, on: bool) -> bool {
    app.with_selected_pad(idx, |pad| pad.stack.mask_tented_top = on);
    true
}

fn fp_editor_toggle_selected_pad_mask_tented_bottom(
    app: &mut Signex,
    idx: usize,
    on: bool,
) -> bool {
    app.with_selected_pad(idx, |pad| pad.stack.mask_tented_bottom = on);
    true
}

fn fp_editor_toggle_selected_pad_thermal_relief(app: &mut Signex, idx: usize, on: bool) -> bool {
    app.with_selected_pad(idx, |pad| pad.stack.thermal_relief = on);
    true
}

fn fp_editor_set_selected_pad_feature_top(
    app: &mut Signex,
    idx: usize,
    value: signex_sketch::attr::PadFeature,
) -> bool {
    app.with_selected_pad(idx, |pad| pad.feature_top = value);
    true
}

fn fp_editor_set_selected_pad_feature_bottom(
    app: &mut Signex,
    idx: usize,
    value: signex_sketch::attr::PadFeature,
) -> bool {
    app.with_selected_pad(idx, |pad| pad.feature_bottom = value);
    true
}

fn fp_editor_toggle_selected_pad_testpoint_top_assembly(
    app: &mut Signex,
    idx: usize,
    on: bool,
) -> bool {
    app.with_selected_pad(idx, |pad| pad.testpoint.top_assembly = on);
    true
}

fn fp_editor_toggle_selected_pad_testpoint_top_fab(app: &mut Signex, idx: usize, on: bool) -> bool {
    app.with_selected_pad(idx, |pad| pad.testpoint.top_fab = on);
    true
}

fn fp_editor_toggle_selected_pad_testpoint_bottom_assembly(
    app: &mut Signex,
    idx: usize,
    on: bool,
) -> bool {
    app.with_selected_pad(idx, |pad| pad.testpoint.bottom_assembly = on);
    true
}

fn fp_editor_toggle_selected_pad_testpoint_bottom_fab(
    app: &mut Signex,
    idx: usize,
    on: bool,
) -> bool {
    app.with_selected_pad(idx, |pad| pad.testpoint.bottom_fab = on);
    true
}

fn handle_fp_editor_set_next_pad_electrical_type(
    app: &mut Signex,
    v: &signex_sketch::attr::ElectricalType,
) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.electrical_type = *v;
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_set_next_pad_net(app: &mut Signex, v: &str) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.net = v.to_string();
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_toggle_next_pad_locked(app: &mut Signex, on: &bool) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.locked = *on;
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_set_next_pad_hole_rotation(app: &mut Signex, v: &str) -> bool {
    let edit = fp_parse_optional_number(v);
    if let Some(stored) = fp_resolve_optional_number("Hole rotation (°), new pad default", v, edit)
        && let Some(editor) = app.active_footprint_editor_mut()
    {
        editor.gui.state.next_pad_defaults.hole_rotation_deg = stored;
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_toggle_next_pad_plated(app: &mut Signex, plated: &bool) -> bool {
    use signex_library::PadKind as Pk;
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.next_pad_defaults.kind = if *plated { Pk::Tht } else { Pk::NptHole };
    }
    app.refresh_panel_ctx();
    true
}
