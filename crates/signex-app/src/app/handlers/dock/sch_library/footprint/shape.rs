//! Footprint-editor pour / keepout / cutout / snap / array setters —
//! the helper methods behind the remaining `FpEditor*` dock-panel
//! messages that edit copper pours, keepouts, cutouts, the snapping
//! model, and pad arrays on the active `.snxfpt` editor. The
//! dispatcher in `mod.rs` routes here.
//!
//! Pure code motion out of the former `sch_library.rs` god-file
//! (ADR-0001 #163); zero behaviour change.

use super::super::*;

use crate::app::FootprintDocument;
use crate::library::editor::footprint::SnapOptions;

/// The active footprint's sketch entity `id`, if it has a sketch and
/// the entity exists.
pub(super) fn sketch_entity_mut(
    editor: &mut FootprintDocument,
    id: signex_sketch::id::SketchEntityId,
) -> Option<&mut signex_sketch::entity::Entity> {
    editor
        .primitive_mut()
        .sketch
        .as_mut()?
        .entities
        .iter_mut()
        .find(|e| e.id == id)
}

/// The active footprint's sketch array `array_id`, if it exists.
pub(super) fn sketch_array_mut(
    editor: &mut FootprintDocument,
    array_id: signex_sketch::array::ArrayId,
) -> Option<&mut signex_sketch::array::Array> {
    editor
        .primitive_mut()
        .sketch
        .as_mut()?
        .arrays
        .iter_mut()
        .find(|a| a.id == array_id)
}

/// Re-solve and re-bake after a sketch attribute edit, then mark the
/// editor dirty and redraw.
pub(super) fn rebuild_sketch(editor: &mut FootprintDocument) {
    use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit_with_warnings;
    use crate::library::editor::footprint::sketch_mode::SketchEdit;
    editor.with_parts(|state, content, primitive| {
        apply_sketch_edit_with_warnings(state, content, primitive, SketchEdit::ForceRebuild);
    });
    editor.mark_dirty();
    editor.gui.canvas_cache.clear();
}

impl Signex {
    /// v0.16.4 — mutate the selected entity's pour `net` and re-bake.
    pub(crate) fn fp_editor_set_pour_net(
        &mut self,
        id: signex_sketch::id::SketchEntityId,
        value: String,
    ) -> bool {
        fp_editor_set_pour_net(self, id, value)
    }

    pub(crate) fn fp_editor_set_pour_fill_type(
        &mut self,
        id: signex_sketch::id::SketchEntityId,
        value: signex_sketch::attr::PourFillType,
    ) -> bool {
        fp_editor_set_pour_fill_type(self, id, value)
    }

    pub(crate) fn fp_editor_set_pour_priority(
        &mut self,
        id: signex_sketch::id::SketchEntityId,
        value: String,
    ) -> bool {
        fp_editor_set_pour_priority(self, id, value)
    }

    pub(crate) fn fp_editor_set_keepout_kind(
        &mut self,
        id: signex_sketch::id::SketchEntityId,
        kind: crate::panels::KeepoutKindFlag,
        value: bool,
    ) -> bool {
        fp_editor_set_keepout_kind(self, id, kind, value)
    }

    pub(crate) fn fp_editor_set_cutout_edge_radius(
        &mut self,
        id: signex_sketch::id::SketchEntityId,
        value: String,
    ) -> bool {
        fp_editor_set_cutout_edge_radius(self, id, value)
    }

    pub(crate) fn fp_editor_toggle_snap_option(
        &mut self,
        flag: crate::panels::SnapOptionFlag,
    ) -> bool {
        fp_editor_toggle_snap_option(self, flag)
    }

    /// Snap Distance setter.
    pub(crate) fn handle_fp_set_snap_distance(&mut self, raw: String) -> bool {
        handle_fp_set_snap_distance(self, raw)
    }

    /// Axis Snap Range setter.
    pub(crate) fn handle_fp_set_axis_snap_range(&mut self, raw: String) -> bool {
        handle_fp_set_axis_snap_range(self, raw)
    }

    /// A snap reach typed in its box. A value in range is stored; anything
    /// else changes nothing and stays in the box under `buffer` (#2792).
    fn fp_set_snap_reach(
        &mut self,
        buffer: &str,
        raw: &str,
        store: impl FnOnce(&mut SnapOptions, f64),
    ) -> bool {
        fp_set_snap_reach(self, buffer, raw, store)
    }

    /// v0.18.9 — Properties-panel "Grid step" numeric input. Parses
    /// the user's text; on a clean positive parse writes
    /// `state.snap_options.grid_step_mm`. Invalid / empty / non-
    /// positive strings no-op so partial keystrokes don't snap to
    /// zero (which would crash the canvas's grid math). NaN / inf are
    /// refused with a Messages-panel line (#925).
    pub(crate) fn fp_editor_set_snap_grid_step(&mut self, value: &str) -> bool {
        fp_editor_set_snap_grid_step(self, value)
    }

    pub(crate) fn fp_editor_set_cutout_through(
        &mut self,
        id: signex_sketch::id::SketchEntityId,
        value: bool,
    ) -> bool {
        fp_editor_set_cutout_through(self, id, value)
    }

    /// #2595 — the pocket's Depth field. A taken depth is one undo step
    /// (typing into the field coalesces); a refused one stays in the field
    /// with its reason and leaves the cutout as it was. On a board sketch
    /// the depth must also be less than the board's thickness.
    pub(crate) fn fp_editor_set_cutout_depth(
        &mut self,
        id: signex_sketch::id::SketchEntityId,
        value: &str,
    ) -> bool {
        fp_editor_set_cutout_depth(self, id, value)
    }

    /// #2595 — the face the pocket is cut from, one undo step.
    pub(crate) fn fp_editor_set_cutout_side(
        &mut self,
        id: signex_sketch::id::SketchEntityId,
        value: signex_sketch::attr::PocketSide,
    ) -> bool {
        fp_editor_set_cutout_side(self, id, value)
    }

    /// The thickness of the board whose sketch is in view, as every output
    /// cuts pockets against it (`PcbBoard::effective_thickness_mm`, the
    /// default when the stored one is not above zero), so the Depth field
    /// and the outputs agree (Caner, 2026-11-30, #3320); `None` for a
    /// footprint, which has no board.
    pub(crate) fn pocket_board_thickness(&self) -> Option<f64> {
        pocket_board_thickness(self)
    }

    /// v0.23 — Pattern sub-form text-input edit. Walks `sketch.arrays`
    /// to find the array, mutates the field identified by
    /// `ArrayParamField`, then runs `SketchEdit::ForceRebuild` so the
    /// bake re-expands. `MaskExpr` with an empty value clears the
    /// depopulation entirely (to avoid leaving a `mask_expr=""` orphan
    /// that blocks re-enabling instances later).
    pub(crate) fn fp_editor_edit_array_param(
        &mut self,
        array_id: signex_sketch::array::ArrayId,
        field: crate::panels::ArrayParamField,
        value: String,
    ) -> bool {
        fp_editor_edit_array_param(self, array_id, field, value)
    }

    /// v0.23 — Switch numbering scheme. Maps the panel's enum onto
    /// [`signex_sketch::array::NumberingScheme`] using sensible
    /// defaults (1-step LinearIncrement, BGA `A1`-rooted, empty
    /// Explicit list). Existing inner state isn't preserved across
    /// kind flips — switching numbering schemes is a discrete edit.
    pub(crate) fn fp_editor_set_array_numbering_scheme(
        &mut self,
        array_id: signex_sketch::array::ArrayId,
        scheme: crate::panels::NumberingSchemeKindUi,
    ) -> bool {
        fp_editor_set_array_numbering_scheme(self, array_id, scheme)
    }

    /// The Sweep of a grid numbered 1, 2, 3 (mockup row 126), one undo step.
    /// Any other scheme has no sweep and the edit is a no-op.
    pub(crate) fn fp_editor_set_array_sweep(
        &mut self,
        array_id: signex_sketch::array::ArrayId,
        value: signex_sketch::array::GridSweep,
    ) -> bool {
        fp_editor_set_array_sweep(self, array_id, value)
    }

    /// What a pattern's numbering does with its suppressed instances (mockup
    /// row 221, #3257), one undo step. A board pattern has no such choice.
    pub(crate) fn fp_editor_set_array_suppressed_pads(
        &mut self,
        array_id: signex_sketch::array::ArrayId,
        value: signex_sketch::array::SuppressedPads,
    ) -> bool {
        fp_editor_set_array_suppressed_pads(self, array_id, value)
    }

    /// Remember the scope switch's answer (mockup row 221): `This pad` or
    /// `All pads` answers each patterned pad edit; `None` asks each time.
    /// Editor state only: nothing is stored, no undo step.
    pub(crate) fn fp_editor_set_pad_scope_switch(
        &mut self,
        scope: Option<crate::library::editor::footprint::PadScope>,
    ) -> bool {
        use crate::library::editor::footprint::PadScope;
        if let Some(editor) = self.active_footprint_editor_mut() {
            editor.gui.state.pad_scope_switch =
                scope.filter(|s| matches!(s, PadScope::ThisPad | PadScope::AllPads));
        }
        self.refresh_panel_ctx();
        true
    }

    /// Give the selected pattern instance back one attribute, or all of them
    /// (`None`), as one undo step (mockup row 221, #3257).
    pub(crate) fn fp_editor_reset_pad_overrides(
        &mut self,
        attr: Option<crate::library::editor::footprint::PadAttribute>,
    ) -> bool {
        if let Some(editor) = self.active_footprint_editor_mut()
            && let Some(idx) = editor.gui.state.selected_pad
        {
            crate::library::editor::footprint::reset_overrides(editor, idx, attr);
        }
        self.refresh_panel_ctx();
        true
    }

    pub(crate) fn fp_editor_set_bga_skip_letters(
        &mut self,
        array_id: signex_sketch::array::ArrayId,
        skip_letters: bool,
    ) -> bool {
        fp_editor_set_bga_skip_letters(self, array_id, skip_letters)
    }

    /// v0.25 polish — set BGA `start_row` letter. Empty / non-letter
    /// input no-ops; multi-char takes the first letter; uppercased
    /// before storage. Letters I/O/Q/S/X/Z are valid starts even when
    /// `skip_letters = true` (the skip applies to the row alphabet,
    /// not the start point).
    pub(crate) fn fp_editor_set_bga_start_row(
        &mut self,
        array_id: signex_sketch::array::ArrayId,
        value: String,
    ) -> bool {
        fp_editor_set_bga_start_row(self, array_id, value)
    }

    /// v0.25 polish — set BGA `start_col` integer. Empty / non-numeric
    /// no-ops; values are u32 so negatives are silently rejected by
    /// the parse.
    pub(crate) fn fp_editor_set_bga_start_col(
        &mut self,
        array_id: signex_sketch::array::ArrayId,
        value: String,
    ) -> bool {
        fp_editor_set_bga_start_col(self, array_id, value)
    }

    /// v0.23 — Delete an array. The source entity stays in the sketch
    /// — only the array record is removed, so existing constraints on
    /// the source survive intact.
    pub(crate) fn fp_editor_delete_array(
        &mut self,
        array_id: signex_sketch::array::ArrayId,
    ) -> bool {
        fp_editor_delete_array(self, array_id)
    }

    /// v0.23 — Begin re-picking a polar centre. Sets
    /// `ToolPending::RepickPolarCenter` so the next sketch click on a
    /// Point overwrites the array's `center`. The dispatcher in
    /// [`crate::app::dispatch::library`] consumes the pending state and
    /// resets to `Idle`.
    pub(crate) fn fp_editor_begin_repick_polar_center(
        &mut self,
        array_id: signex_sketch::array::ArrayId,
    ) -> bool {
        fp_editor_begin_repick_polar_center(self, array_id)
    }

    /// v0.23 — Toggle a single `(i, j)` instance in an array's
    /// per-instance suppression list. `value=true` enables the
    /// instance; `value=false` suppresses it. Linear and polar arrays set
    /// `j = 0`.
    /// The list itself is kept by `ArrayKind::set_instance_suppressed`,
    /// the one helper the canvas instance click uses too.
    pub(crate) fn fp_editor_toggle_array_instance(
        &mut self,
        array_id: signex_sketch::array::ArrayId,
        i: u32,
        j: u32,
        value: bool,
    ) -> bool {
        fp_editor_toggle_array_instance(self, array_id, i, j, value)
    }

    /// Properties' conflict row Remove: delete that constraint from the
    /// editor in view, as the canvas constraint menu's Delete does (one
    /// undo step, then a solve).
    pub(crate) fn fp_editor_remove_conflicting_constraint(
        &mut self,
        constraint: signex_sketch::id::ConstraintId,
    ) -> iced::Task<crate::app::Message> {
        fp_editor_remove_conflicting_constraint(self, constraint)
    }
}

fn fp_editor_set_pour_net(
    app: &mut Signex,
    id: signex_sketch::id::SketchEntityId,
    value: String,
) -> bool {
    let net = if value.trim().is_empty() {
        None
    } else {
        Some(value)
    };
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(Some(("pour_net", id.0.as_u128())), |editor| {
            let Some(p) = sketch_entity_mut(editor, id).and_then(|e| e.pour.as_mut()) else {
                return false;
            };
            p.net = net;
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_pour_fill_type(
    app: &mut Signex,
    id: signex_sketch::id::SketchEntityId,
    value: signex_sketch::attr::PourFillType,
) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(None, |editor| {
            let Some(p) = sketch_entity_mut(editor, id).and_then(|e| e.pour.as_mut()) else {
                return false;
            };
            p.fill_type = value;
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_pour_priority(
    app: &mut Signex,
    id: signex_sketch::id::SketchEntityId,
    value: String,
) -> bool {
    let Ok(n) = value.trim().parse::<u32>() else {
        return true;
    };
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(Some(("pour_priority", id.0.as_u128())), |editor| {
            let Some(p) = sketch_entity_mut(editor, id).and_then(|e| e.pour.as_mut()) else {
                return false;
            };
            p.priority = n;
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_keepout_kind(
    app: &mut Signex,
    id: signex_sketch::id::SketchEntityId,
    kind: crate::panels::KeepoutKindFlag,
    value: bool,
) -> bool {
    use crate::panels::KeepoutKindFlag;
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(None, |editor| {
            let Some(k) = sketch_entity_mut(editor, id).and_then(|e| e.keepout.as_mut()) else {
                return false;
            };
            match kind {
                KeepoutKindFlag::NoRouting => k.kinds.no_routing = value,
                KeepoutKindFlag::NoComponents => k.kinds.no_components = value,
                KeepoutKindFlag::NoCopper => k.kinds.no_copper = value,
                KeepoutKindFlag::NoVias => k.kinds.no_vias = value,
                KeepoutKindFlag::NoDrilling => k.kinds.no_drilling = value,
                KeepoutKindFlag::NoPours => k.kinds.no_pours = value,
            }
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_cutout_edge_radius(
    app: &mut Signex,
    id: signex_sketch::id::SketchEntityId,
    value: String,
) -> bool {
    let edge_radius = if value.trim().is_empty() {
        None
    } else {
        Some(value)
    };
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(Some(("cutout_edge_radius", id.0.as_u128())), |editor| {
            let Some(c) = sketch_entity_mut(editor, id).and_then(|e| e.board_cutout.as_mut())
            else {
                return false;
            };
            c.edge_radius_expr = edge_radius;
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_toggle_snap_option(app: &mut Signex, flag: crate::panels::SnapOptionFlag) -> bool {
    use crate::panels::SnapOptionFlag;
    if let Some(editor) = app.active_footprint_editor_mut() {
        let opts = &mut editor.gui.state.snap_options;
        match flag {
            SnapOptionFlag::PointHit => opts.point_hit = !opts.point_hit,
            SnapOptionFlag::HorizontalVertical => {
                opts.horizontal_vertical = !opts.horizontal_vertical
            }
            SnapOptionFlag::Angle => opts.angle = !opts.angle,
            SnapOptionFlag::Grid => opts.grid = !opts.grid,
            SnapOptionFlag::TrackVertices => opts.snap_track_vertices = !opts.snap_track_vertices,
            SnapOptionFlag::TrackLines => opts.snap_track_lines = !opts.snap_track_lines,
            SnapOptionFlag::ArcCenters => opts.snap_arc_centers = !opts.snap_arc_centers,
            SnapOptionFlag::Intersections => opts.snap_intersections = !opts.snap_intersections,
            SnapOptionFlag::PadCenters => opts.snap_pad_centers = !opts.snap_pad_centers,
            SnapOptionFlag::PadVertices => opts.snap_pad_vertices = !opts.snap_pad_vertices,
            SnapOptionFlag::PadEdges => opts.snap_pad_edges = !opts.snap_pad_edges,
            SnapOptionFlag::ViaCenters => opts.snap_via_centers = !opts.snap_via_centers,
            SnapOptionFlag::Texts => opts.snap_texts = !opts.snap_texts,
            SnapOptionFlag::Regions => opts.snap_regions = !opts.snap_regions,
            SnapOptionFlag::FootprintOrigins => {
                opts.snap_footprint_origins = !opts.snap_footprint_origins
            }
            SnapOptionFlag::Body3dPoints => opts.snap_3d_body_points = !opts.snap_3d_body_points,
            SnapOptionFlag::SnapToGrids => opts.snap_to_grids = !opts.snap_to_grids,
            SnapOptionFlag::SnapToGuides => opts.snap_to_guides = !opts.snap_to_guides,
            SnapOptionFlag::SnapToAxes => opts.snap_to_axes = !opts.snap_to_axes,
        }
        editor.gui.canvas_cache.clear();
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_set_snap_distance(app: &mut Signex, raw: String) -> bool {
    app.fp_set_snap_reach(SnapOptions::DISTANCE_BUFFER, &raw, |opts, v| {
        opts.snap_distance_mm = v
    })
}

fn handle_fp_set_axis_snap_range(app: &mut Signex, raw: String) -> bool {
    app.fp_set_snap_reach(SnapOptions::AXIS_RANGE_BUFFER, &raw, |opts, v| {
        opts.axis_snap_range_mm = v
    })
}

fn fp_set_snap_reach(
    app: &mut Signex,
    buffer: &str,
    raw: &str,
    store: impl FnOnce(&mut SnapOptions, f64),
) -> bool {
    // `parse_field_f64` reports a `nan` / `inf` to Messages.
    let typed = crate::numeric_field::parse_field_f64(raw)
        .filter(|value| SnapOptions::REACH_RANGE_MM.contains(value));
    if let Some(editor) = app.active_footprint_editor_mut() {
        match typed {
            Some(value) => {
                editor.gui.state.numeric_buffers.remove(buffer);
                store(&mut editor.gui.state.snap_options, value);
                editor.gui.canvas_cache.clear();
            }
            None => {
                editor
                    .gui
                    .state
                    .numeric_buffers
                    .insert(buffer.to_owned(), raw.to_owned());
            }
        }
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_snap_grid_step(app: &mut Signex, value: &str) -> bool {
    let parsed = match crate::numeric_field::parse_field_f64(value) {
        Some(v) if v > 0.0 => v,
        _ => return true,
    };
    // Zero is a step still being typed ("0.0" on the way to "0.05"); one
    // above it and under the minimum is not.
    if let Err(reason) = crate::numeric_field::footprint_grid_step(parsed, None) {
        crate::diagnostics::log_warning(format!(
            "Grid step refused, previous value kept: {reason}"
        ));
        return true;
    }
    if let Some(editor) = app.active_footprint_editor_mut() {
        // The active grid takes the step; typing is one undo step.
        let key = Some(("grid.step", editor.gui.state.active_grid_idx as u128));
        crate::library::editor::footprint::grid_store::edit_grids(editor, key, |state| {
            state.set_active_grid_step(parsed)
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_cutout_through(
    app: &mut Signex,
    id: signex_sketch::id::SketchEntityId,
    value: bool,
) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(None, |editor| {
            let Some(c) = sketch_entity_mut(editor, id).and_then(|e| e.board_cutout.as_mut())
            else {
                return false;
            };
            c.through = value;
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_cutout_depth(
    app: &mut Signex,
    id: signex_sketch::id::SketchEntityId,
    value: &str,
) -> bool {
    use crate::library::editor::footprint::cutout_depth::{
        DepthEntry, depth_buffer_key, read_depth,
    };
    let thickness = app.pocket_board_thickness();
    let entry = read_depth(value, thickness);
    if let Some(editor) = app.active_footprint_editor_mut() {
        let key = depth_buffer_key(id);
        let depth = match entry {
            DepthEntry::Refused(_) => {
                editor
                    .gui
                    .state
                    .numeric_buffers
                    .insert(key.clone(), value.to_owned());
                None
            }
            DepthEntry::Clear => Some(None),
            DepthEntry::Expr(expr) => Some(Some(expr)),
        };
        if let Some(depth) = depth {
            editor.gui.state.numeric_buffers.remove(&key);
            editor.record_edit(Some(("cutout_depth", id.0.as_u128())), |editor| {
                let Some(c) = sketch_entity_mut(editor, id).and_then(|e| e.board_cutout.as_mut())
                else {
                    return false;
                };
                if c.depth_expr == depth {
                    return false;
                }
                c.depth_expr = depth;
                rebuild_sketch(editor);
                true
            });
        }
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_cutout_side(
    app: &mut Signex,
    id: signex_sketch::id::SketchEntityId,
    value: signex_sketch::attr::PocketSide,
) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(None, |editor| {
            let Some(c) = sketch_entity_mut(editor, id).and_then(|e| e.board_cutout.as_mut())
            else {
                return false;
            };
            if c.side == value {
                return false;
            }
            c.side = value;
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn pocket_board_thickness(app: &Signex) -> Option<f64> {
    let session = app.board_sketch_in_view()?;
    app.document_state
        .pcb_board(&session.board_path)
        .map(|board| board.effective_thickness_mm())
}

fn fp_editor_edit_array_param(
    app: &mut Signex,
    array_id: signex_sketch::array::ArrayId,
    field: crate::panels::ArrayParamField,
    value: String,
) -> bool {
    use crate::panels::ArrayParamField;
    use signex_sketch::array::{ArrayKind, GridDepopulation};
    if field == ArrayParamField::NumberMask {
        return app.fp_editor_set_array_number_mask(array_id, value);
    }
    if let Some(editor) = app.active_footprint_editor_mut() {
        // A board's sweep is typed Y up and stored mirrored (#2727).
        let value = match field {
            ArrayParamField::PolarSweepAngleExpr => editor.gui.state.sweep_typed(array_id, value),
            _ => value,
        };
        // Low byte = which field, so two fields of one array do not merge.
        let key = Some((
            "array_param",
            (array_id.0.as_u128() & !0xff) | field as u128,
        ));
        editor.record_edit(key, |editor| {
            let Some(array) = sketch_array_mut(editor, array_id) else {
                return false;
            };
            let trimmed = value.trim();
            if matches!(
                field,
                ArrayParamField::NumberStartExpr | ArrayParamField::NumberStepExpr
            ) {
                // Start and Step live on the 1, 2, 3 scheme only.
                let signex_sketch::array::NumberingScheme::LinearIncrement {
                    start_expr,
                    step_expr,
                    ..
                } = &mut array.numbering
                else {
                    return false;
                };
                if field == ArrayParamField::NumberStartExpr {
                    *start_expr = value;
                } else {
                    *step_expr = value;
                }
                rebuild_sketch(editor);
                return true;
            }
            match (&mut array.kind, field) {
                (ArrayKind::Linear { count_expr, .. }, ArrayParamField::LinearCountExpr) => {
                    *count_expr = value;
                }
                (ArrayKind::Linear { dx_expr, .. }, ArrayParamField::LinearDxExpr) => {
                    *dx_expr = value;
                }
                (ArrayKind::Linear { dy_expr, .. }, ArrayParamField::LinearDyExpr) => {
                    *dy_expr = value;
                }
                (ArrayKind::Grid { nx_expr, .. }, ArrayParamField::GridNxExpr) => {
                    *nx_expr = value;
                }
                (ArrayKind::Grid { ny_expr, .. }, ArrayParamField::GridNyExpr) => {
                    *ny_expr = value;
                }
                (ArrayKind::Grid { dx_expr, .. }, ArrayParamField::GridDxExpr) => {
                    *dx_expr = value;
                }
                (ArrayKind::Grid { dy_expr, .. }, ArrayParamField::GridDyExpr) => {
                    *dy_expr = value;
                }
                (ArrayKind::Polar { count_expr, .. }, ArrayParamField::PolarCountExpr) => {
                    *count_expr = value;
                }
                (
                    ArrayKind::Polar {
                        sweep_angle_expr, ..
                    },
                    ArrayParamField::PolarSweepAngleExpr,
                ) => {
                    *sweep_angle_expr = value;
                }
                (
                    ArrayKind::Linear { depopulation, .. }
                    | ArrayKind::Grid { depopulation, .. }
                    | ArrayKind::Polar { depopulation, .. },
                    ArrayParamField::MaskExpr,
                ) => {
                    // Preserve any existing per-instance
                    // suppression list when editing the mask
                    // expression — the user might be tweaking
                    // both at once via the Properties panel.
                    let prior = depopulation
                        .as_ref()
                        .map(|d| d.suppressed_instances.clone())
                        .unwrap_or_default();
                    if trimmed.is_empty() && prior.is_empty() {
                        *depopulation = None;
                    } else {
                        *depopulation = Some(GridDepopulation {
                            mask_expr: value,
                            suppressed_instances: prior,
                        });
                    }
                }
                // Mismatched (kind, field) pairs no-op so a
                // stale panel can't corrupt the array.
                _ => return false,
            }
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_array_numbering_scheme(
    app: &mut Signex,
    array_id: signex_sketch::array::ArrayId,
    scheme: crate::panels::NumberingSchemeKindUi,
) -> bool {
    use crate::panels::NumberingSchemeKindUi;
    use signex_sketch::array::NumberingScheme;
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(None, |editor| {
            let Some(array) = sketch_array_mut(editor, array_id) else {
                return false;
            };
            array.numbering = match scheme {
                NumberingSchemeKindUi::LinearIncrement => NumberingScheme::LinearIncrement {
                    start_expr: "1".into(),
                    step_expr: "1".into(),
                    sweep: Default::default(),
                },
                NumberingSchemeKindUi::BgaRowCol => NumberingScheme::BgaRowCol {
                    skip_letters: true,
                    start_row: 'A',
                    start_col: 1,
                },
                NumberingSchemeKindUi::Explicit => NumberingScheme::Explicit { names: Vec::new() },
            };
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_array_sweep(
    app: &mut Signex,
    array_id: signex_sketch::array::ArrayId,
    value: signex_sketch::array::GridSweep,
) -> bool {
    use signex_sketch::array::NumberingScheme;
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(None, |editor| {
            let Some(array) = sketch_array_mut(editor, array_id) else {
                return false;
            };
            let NumberingScheme::LinearIncrement { sweep, .. } = &mut array.numbering else {
                return false;
            };
            if *sweep == value {
                return false;
            }
            *sweep = value;
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_array_suppressed_pads(
    app: &mut Signex,
    array_id: signex_sketch::array::ArrayId,
    value: signex_sketch::array::SuppressedPads,
) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(None, |editor| {
            if editor.gui.state.sketch_host() != signex_types::sketch::SketchHost::Footprint {
                return false;
            }
            let Some(array) = sketch_array_mut(editor, array_id) else {
                return false;
            };
            if array.suppressed_pads == value {
                return false;
            }
            array.suppressed_pads = value;
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_bga_skip_letters(
    app: &mut Signex,
    array_id: signex_sketch::array::ArrayId,
    skip_letters: bool,
) -> bool {
    use signex_sketch::array::NumberingScheme;
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(None, |editor| {
            let Some(array) = sketch_array_mut(editor, array_id) else {
                return false;
            };
            let NumberingScheme::BgaRowCol {
                skip_letters: s, ..
            } = &mut array.numbering
            else {
                return false;
            };
            *s = skip_letters;
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_bga_start_row(
    app: &mut Signex,
    array_id: signex_sketch::array::ArrayId,
    value: String,
) -> bool {
    use signex_sketch::array::NumberingScheme;
    let Some(first_char) = value.chars().next() else {
        return true;
    };
    if !first_char.is_ascii_alphabetic() {
        return true;
    }
    let upper = first_char.to_ascii_uppercase();
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(Some(("bga_start_row", array_id.0.as_u128())), |editor| {
            let Some(array) = sketch_array_mut(editor, array_id) else {
                return false;
            };
            let NumberingScheme::BgaRowCol { start_row, .. } = &mut array.numbering else {
                return false;
            };
            *start_row = upper;
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_bga_start_col(
    app: &mut Signex,
    array_id: signex_sketch::array::ArrayId,
    value: String,
) -> bool {
    use signex_sketch::array::NumberingScheme;
    let Ok(parsed) = value.trim().parse::<u32>() else {
        return true;
    };
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(Some(("bga_start_col", array_id.0.as_u128())), |editor| {
            let Some(array) = sketch_array_mut(editor, array_id) else {
                return false;
            };
            let NumberingScheme::BgaRowCol { start_col, .. } = &mut array.numbering else {
                return false;
            };
            *start_col = parsed;
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_delete_array(app: &mut Signex, array_id: signex_sketch::array::ArrayId) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(None, |editor| {
            let Some(sketch) = editor.primitive_mut().sketch.as_mut() else {
                return false;
            };
            let before = sketch.arrays.len();
            sketch.arrays.retain(|a| a.id != array_id);
            if sketch.arrays.len() == before {
                return false;
            }
            rebuild_sketch(editor);
            true
        });
        // A centre pick armed on the deleted pattern goes with it, so
        // the next press reaches the tool (#3246).
        crate::library::editor::footprint::drop_stale_centre_pick(editor);
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_begin_repick_polar_center(
    app: &mut Signex,
    array_id: signex_sketch::array::ArrayId,
) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        use crate::library::editor::footprint::state::ToolPending;
        editor.gui.state.tool_pending = ToolPending::RepickPolarCenter {
            array_id,
            is_kind_switch: false,
        };
        editor.gui.canvas_cache.clear();
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_toggle_array_instance(
    app: &mut Signex,
    array_id: signex_sketch::array::ArrayId,
    i: u32,
    j: u32,
    value: bool,
) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.record_edit(None, |editor| {
            let Some(array) = sketch_array_mut(editor, array_id) else {
                return false;
            };
            if !array.kind.set_instance_suppressed(i, j, !value) {
                return false;
            }
            rebuild_sketch(editor);
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_remove_conflicting_constraint(
    app: &mut Signex,
    constraint: signex_sketch::id::ConstraintId,
) -> iced::Task<crate::app::Message> {
    use crate::library::editor::footprint::sketch_mode::SketchCanvasMsg;
    use crate::library::messages::{FootprintEditorMsg, LibraryMessage, PrimitiveEdit};
    let Some(path) = app.active_footprint_editor().map(|e| e.path.clone()) else {
        return iced::Task::none();
    };
    app.update(crate::app::Message::Library(
        LibraryMessage::PrimitiveEditorEvent {
            path,
            msg: PrimitiveEdit::Footprint(FootprintEditorMsg::SketchCanvas(
                SketchCanvasMsg::ConstraintDeleted(constraint),
            )),
        },
    ))
}
