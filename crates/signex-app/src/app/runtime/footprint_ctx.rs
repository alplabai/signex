use super::footprint_summaries::{
    build_conflict_suggestion, build_over_constraint_summaries, build_rejected_conflict_summaries,
    build_sketch_entity_summary, footprint_pad_kind_label, footprint_pad_shape_label,
};
use super::free_motion_summaries::build_free_motion_summaries;
use crate::library::editor::footprint::sketch_mode::exit::shown_outcome;
use crate::library::editor::standalone::sketch_exit::FootprintBakeCard;

/// v0.14.2 — project the active `.snxfpt` editor's data into a
/// panel-side snapshot. Mirrors `build_symbol_editor_panel_ctx`.
pub(super) fn build_footprint_editor_panel_ctx(
    app: &super::super::Signex,
) -> Option<crate::panels::FootprintEditorPanelContext> {
    use crate::library::editor::footprint::pad_stack_check;
    use crate::library::editor::footprint::state::EditorMode;
    use crate::panels::{
        FootprintEditorPanelContext, FootprintModeKind, FootprintPadSummary, FootprintSolveSummary,
    };

    // The footprint tab in view, or the sketch editor of a board in sketch
    // mode (#2234).
    let editor = app.active_footprint_editor()?;
    let path = editor.path.clone();

    let mode_kind = match editor.gui.state.mode {
        EditorMode::Normal => FootprintModeKind::Pads,
        EditorMode::Sketch => FootprintModeKind::Sketch,
        EditorMode::View3d => FootprintModeKind::View3d,
    };

    let pad_count = editor.primitive().pads.len();
    let (sketch_entity_count, sketch_constraint_count) = match editor.primitive().sketch.as_ref() {
        Some(s) => (s.entities.len(), s.constraints.len()),
        None => (0, 0),
    };

    let canvas_text = &editor.gui.state.canvas_text;
    let sketch = editor.primitive().sketch.as_ref();
    let last_solve = editor
        .draft
        .content
        .last_solve
        .as_ref()
        .map(|out| FootprintSolveSummary {
            elapsed_ms: out.result.elapsed_ms,
            over_constraints: build_over_constraint_summaries(editor.primitive(), out, canvas_text),
            dof: out.free_motions.dof,
            free_motions: build_free_motion_summaries(&out.free_motions, sketch),
        });
    let rejected_conflicts = {
        use crate::library::editor::footprint::sketch_mode::value_edit::resolved_params;
        let params = editor
            .primitive()
            .sketch
            .as_ref()
            .map(|sketch| resolved_params(sketch, &editor.draft.content).into_owned())
            .unwrap_or_default();
        build_rejected_conflict_summaries(
            editor.primitive(),
            &editor.gui.state.conflict,
            &params,
            canvas_text,
        )
    };

    // Pad summary — populated only when in Pads mode AND a pad is
    // selected. Avoids confusing the user with a stale pad selection
    // surfacing while they're authoring sketch entities.
    let selected_pad = if mode_kind == FootprintModeKind::Pads {
        editor.gui.state.selected_pad.and_then(|idx| {
            editor
                .gui
                .state
                .shown_pad(&editor.draft.content, idx)
                .map(|pad| {
                    use crate::library::editor::footprint::state::PadSide;
                    // Side derived from the first layer's prefix. THT/NPT
                    // pads carry both copper sides → All. Otherwise Top
                    // for F.* and Bottom for B.*.
                    let side = if pad.layers.iter().any(|l| l.as_str().starts_with("*.")) {
                        PadSide::All
                    } else if pad
                        .layers
                        .first()
                        .map(|l| l.as_str().starts_with("B."))
                        .unwrap_or(false)
                    {
                        PadSide::Bottom
                    } else {
                        PadSide::Top
                    };
                    FootprintPadSummary {
                        idx,
                        number: pad.number.clone(),
                        kind_label: footprint_pad_kind_label(pad),
                        shape_label: footprint_pad_shape_label(pad),
                        size_mm: [pad.size_mm.0, pad.size_mm.1],
                        position_mm: [pad.position_mm.0, pad.position_mm.1],
                        rotation_deg: pad.rotation_deg,
                        layer_count: pad.layers.len(),
                        has_drill: pad.drill_diameter_mm.is_some(),
                        side,
                        shape: pad.shape.clone(),
                        kind: pad.kind,
                        drill_diameter_mm: pad.drill_diameter_mm,
                        drill_slot_length_mm: pad.passthrough.drill_slot_length_mm,
                        stack: pad.stack.clone(),
                        feature_top: pad.feature_top,
                        feature_bottom: pad.feature_bottom,
                        testpoint: pad.testpoint,
                        template: pad.template.clone(),
                        template_library: pad.template_library.clone(),
                        electrical_type: pad.electrical_type,
                        net: pad.net.clone(),
                        locked: pad.locked,
                        hole_tolerance_plus_mm: pad.hole_tolerance_plus_mm,
                        hole_tolerance_minus_mm: pad.hole_tolerance_minus_mm,
                        hole_rotation_deg: pad.hole_rotation_deg,
                        copper_offset_x_mm: pad.copper_offset_x_mm,
                        copper_offset_y_mm: pad.copper_offset_y_mm,
                        sketch_source: editor.gui.state.pad_sketch_source(
                            &editor.draft.content,
                            editor.primitive().sketch.as_ref(),
                            idx,
                        ),
                        scope_values: editor.gui.state.pad_scope_values(
                            &editor.draft.content,
                            editor.primitive().sketch.as_ref(),
                            idx,
                        ),
                        scope_switch: editor.gui.state.pad_scope_switch,
                    }
                })
        })
    } else {
        None
    };

    // Sketch entity summary — populated only when in Sketch mode AND
    // an entity is selected.
    let selected_sketch_entity = if mode_kind == FootprintModeKind::Sketch {
        editor
            .gui
            .state
            .selected_sketch
            .and_then(|id| build_sketch_entity_summary(editor, id))
    } else {
        None
    };

    // v0.24 Phase 3 (Track A2) — surface the selected pad's
    // `shape_params` bindings so the Properties panel can render a
    // "Corner radius" / "Diameter" row reading the live sketch
    // parameter expression. Empty when the selected pad has no
    // bindings (e.g. Rect/Oval shapes whose geometry is bbox-only) or
    // when no pad is selected.
    let selected_pad_shape_params: Vec<crate::panels::PadShapeParamSummary> =
        if mode_kind == FootprintModeKind::Pads {
            editor
                .gui
                .state
                .selected_pad
                .and_then(|idx| editor.gui.state.shown_pad(&editor.draft.content, idx))
                .map(|pad| {
                    let parameters = editor.primitive().sketch.as_ref().map(|s| &s.parameters);
                    let mut entries: Vec<crate::panels::PadShapeParamSummary> = pad
                        .shape_params
                        .iter()
                        .filter_map(|(key, parameter_name)| {
                            // v0.24 Phase 3 — Sidecar keys ending
                            // in `_arc` map a corner key (e.g.
                            // `corner_r_ne`) to the matching Arc
                            // entity ID, NOT a sketch parameter.
                            // Filter them out so they don't render
                            // as Properties rows.
                            //
                            // v0.24 Track A6 — Chamfered pads register
                            // `chamfer_<corner>_anchor1` /
                            // `..._anchor2` sidecar keys with the
                            // anchor Point UUIDs as values. These are
                            // referenced by a future Unlink-chamfer
                            // action; like `_arc`, they're not sketch
                            // parameters so we skip them here.
                            if key.ends_with("_arc")
                                || key.ends_with("_anchor")
                                || key.ends_with("_anchor1")
                                || key.ends_with("_anchor2")
                            {
                                return None;
                            }
                            // v0.24 Track A5 — Oval pads store anchor
                            // / arc-centre / Line / Arc entity IDs
                            // under `oval_{anchor,centre,line,arc}_*`
                            // sidecar keys so the delete sweep can
                            // pick them up via `Uuid::parse_str`.
                            // None of these surface as user-editable
                            // Properties rows.
                            if key.starts_with("oval_") {
                                return None;
                            }
                            let label = match key.as_str() {
                                "corner_r" => "Corner radius".to_string(),
                                "diameter" => "Diameter".to_string(),
                                "width" => "Width".to_string(),
                                "height" => "Height".to_string(),
                                "chamfer_len" => "Chamfer length".to_string(),
                                "corner_r_ne" => "Corner radius (NE)".to_string(),
                                "corner_r_se" => "Corner radius (SE)".to_string(),
                                "corner_r_sw" => "Corner radius (SW)".to_string(),
                                "corner_r_nw" => "Corner radius (NW)".to_string(),
                                _ => key.clone(),
                            };
                            let current_expr = parameters
                                .and_then(|p| p.get_raw(parameter_name))
                                .unwrap_or("")
                                .to_string();
                            Some(crate::panels::PadShapeParamSummary {
                                key: key.clone(),
                                label,
                                parameter_name: parameter_name.clone(),
                                current_expr,
                            })
                        })
                        .collect();
                    // Sort by label so the Properties panel renders the
                    // rows in a stable order across rebuilds (HashMap
                    // iteration is unstable). "Corner radius" before
                    // "Corner radius (NE)" before "(NW)" etc — the
                    // alphabetic order of the labels gives the right
                    // grouping for the Fusion-parity layout.
                    entries.sort_by(|a, b| a.label.cmp(&b.label));
                    entries
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };

    // v0.14.2 — discover every `.snxfpt` sibling inside the
    // containing `.snxlib`'s `footprints/` directory. Walks the
    // active footprint's path ancestors looking for a `.snxlib`
    // file, then reads the sibling `footprints/` dir. No library or
    // no `footprints/` dir yields an empty siblings vec — the panel
    // handles that gracefully. A directory that exists but cannot be
    // read is not the same thing, and `list_dir_or_report` says so in
    // the Messages panel instead of showing the library as having one
    // footprint in it.
    let mut library_siblings: Vec<crate::panels::FootprintLibSibling> = Vec::new();
    let mut library_stem: Option<String> = None;
    let snxlib_ancestor = path.ancestors().find(|p| {
        p.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("snxlib"))
            .unwrap_or(false)
    });
    if let Some(snxlib_path) = snxlib_ancestor {
        library_stem = snxlib_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string());
        let footprints_dir = snxlib_path.parent().map(|d| d.join("footprints"));
        if let Some(dir) = footprints_dir {
            let mut paths: Vec<std::path::PathBuf> =
                crate::app::dir_listing::list_dir_or_report(&dir, "footprints")
                    .into_iter()
                    .filter(|p| {
                        p.extension()
                            .and_then(|e| e.to_str())
                            .map(|e| e.eq_ignore_ascii_case("snxfpt"))
                            .unwrap_or(false)
                    })
                    .collect();
            paths.sort();
            for p in paths {
                let display_name = p
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| {
                        p.file_name()
                            .map(|f| f.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    });
                let is_active = p == path;
                library_siblings.push(crate::panels::FootprintLibSibling {
                    path: p,
                    display_name,
                    is_active,
                });
            }
        }
    } else {
        // v0.16.0.1 — lone `.snxfpt` (not inside a `.snxlib`). Show
        // the single open footprint as a one-row list rather than an
        // empty panel with a misleading "right-click the .snxlib"
        // hint.
        let display_name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| editor.primitive().name.clone());
        library_siblings.push(crate::panels::FootprintLibSibling {
            path: path.clone(),
            display_name,
            is_active: true,
        });
    }

    // v0.16.2 — Properties-panel migration of the bottom inspector
    // strip. Surfaces parameters, solve warnings, and the selected
    // entity's role so the panel can host the Role pick_list +
    // Parameter inputs.
    let sketch_parameters: Vec<(String, String)> = editor
        .primitive()
        .sketch
        .as_ref()
        .map(|s| {
            s.parameters
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        })
        .unwrap_or_default();
    let solve_warnings = editor.gui.state.solve_warnings.clone();
    let legacy_pad_stack_offer = editor
        .gui
        .state
        .legacy_pad_stack_offered
        .then(|| {
            editor
                .primitive()
                .sketch
                .as_ref()
                .map(|s| pad_stack_check::legacy_default_pads(s).len())
        })
        .flatten()
        .filter(|n| *n > 0);
    let paste_disabled_smd_pads =
        pad_stack_check::smd_pads_without_paste(&editor.draft.content.pads);
    let selected_sketch_entity_id = editor.gui.state.selected_sketch;
    let (selected_sketch_role, selected_sketch_is_point) = match selected_sketch_entity_id {
        Some(id) => {
            use crate::library::editor::footprint::sketch_mode::roles::shown_role;
            use crate::library::messages::RoleTag;
            use signex_sketch::entity::EntityKind;
            editor
                .primitive()
                .sketch
                .as_ref()
                .and_then(|s| Some((s, s.entities.iter().find(|e| e.id == id)?)))
                .map(|(s, e)| {
                    (
                        shown_role(s, e, editor.gui.state.sketch_host()),
                        matches!(e.kind, EntityKind::Point { .. }),
                    )
                })
                .unwrap_or((RoleTag::Unassigned, false))
        }
        None => (crate::library::messages::RoleTag::Unassigned, false),
    };
    let (profile_roles, centerline_count) = super::board_sketch_ctx::sketch_role_rows(editor);

    // v0.16.3 — pad-placement defaults exposed for the Properties
    // panel form. Form is visible whenever Pads mode + PlacePad tool
    // are active; TAB pause adds a pause hint but does not gate the
    // form itself.
    use crate::library::editor::footprint::state::PadsTool;
    // v0.13 — placement_active true for any primitive-placement tool
    // (Pad / Via / String). TAB pause works uniformly across them.
    let placement_active = matches!(
        editor.gui.state.pads_tool,
        PadsTool::PlacePad | PadsTool::PlaceVia | PadsTool::PlaceString,
    ) && mode_kind == FootprintModeKind::Pads;
    let placement_paused = editor.gui.state.placement_paused;
    let next_pad_designator_override = editor
        .gui
        .state
        .next_pad_defaults
        .designator_override
        .clone();
    let next_pad_size_x_mm = editor.gui.state.next_pad_defaults.size_x_mm;
    let next_pad_size_y_mm = editor.gui.state.next_pad_defaults.size_y_mm;
    let next_pad_side = editor.gui.state.next_pad_defaults.side;
    let next_pad_rotation_deg = editor.gui.state.next_pad_defaults.rotation_deg;

    // v0.16.4 — role sub-form summaries. Populated only when the
    // selected entity carries the matching `*Attr`; the Properties
    // panel renders the sub-form conditionally below the Role pick_list.
    let (selected_pour, selected_keepout, selected_cutout, selected_sketch_pad) =
        match selected_sketch_entity_id {
            Some(id) => editor
                .primitive()
                .sketch
                .as_ref()
                .and_then(|s| s.entities.iter().find(|e| e.id == id))
                .map(|e| {
                    let pour = e.pour.as_ref().map(|p| crate::panels::PourSummary {
                        net: p.net.clone(),
                        fill_type: p.fill_type,
                        priority: p.priority,
                        layer: p.layer,
                        corners: p.corners,
                        corner_size: p.corner_size,
                    });
                    let keepout = e.keepout.as_ref().map(|k| crate::panels::KeepoutSummary {
                        no_routing: k.kinds.no_routing,
                        no_components: k.kinds.no_components,
                        no_copper: k.kinds.no_copper,
                        no_vias: k.kinds.no_vias,
                        no_drilling: k.kinds.no_drilling,
                        no_pours: k.kinds.no_pours,
                        layer: k.layer,
                    });
                    let cutout = e
                        .board_cutout
                        .as_ref()
                        .map(|c| crate::panels::CutoutSummary {
                            edge_radius_expr: c.edge_radius_expr.clone(),
                            through: c.through,
                            depth_expr: c.depth_expr.clone(),
                            side: c.side,
                            board_thickness_mm: app.pocket_board_thickness(),
                        });
                    let sketch_pad = e.pad.as_ref().map(|p| crate::panels::SketchPadAttrSummary {
                        id: e.id,
                        electrical_type: p.electrical_type,
                        net: p.net.clone(),
                        locked: p.locked,
                        template: p.template.clone(),
                        template_library: p.library.clone(),
                        feature_top: p.feature_top,
                        feature_bottom: p.feature_bottom,
                        testpoint: p.testpoint,
                        thermal_relief: p.stack.thermal_relief,
                        mask_top_tented: p.stack.mask_top_tented,
                        mask_bottom_tented: p.stack.mask_bottom_tented,
                        paste_top_enabled: p.stack.paste_top_enabled,
                        paste_bottom_enabled: p.stack.paste_bottom_enabled,
                        corner_radius_pct: p.stack.corner_radius_pct,
                        hole_tolerance_plus_mm: p.hole_tolerance_plus_mm,
                        hole_tolerance_minus_mm: p.hole_tolerance_minus_mm,
                        hole_rotation_deg: p.hole_rotation_deg,
                        copper_offset_x_mm: p.copper_offset_x_mm,
                        copper_offset_y_mm: p.copper_offset_y_mm,
                        has_drill: p.drill.is_some(),
                        number: p.number.clone(),
                        kind: p.kind,
                        side: p.side,
                        paste_top_expr: p.stack.paste_top_expr.clone(),
                        paste_bottom_expr: p.stack.paste_bottom_expr.clone(),
                        mask_top_expr: p.stack.mask_top_expr.clone(),
                        mask_bottom_expr: p.stack.mask_bottom_expr.clone(),
                        size_mm: editor_pad_size_mm(editor, e.id),
                    });
                    (pour, keepout, cutout, sketch_pad)
                })
                .unwrap_or((None, None, None, None)),
            None => (None, None, None, None),
        };

    // v0.18.8 — surface every footprint inside the active envelope
    // for the Footprint Library panel rows (Altium PCB Library
    // parity). The `is_active` flag mirrors `editor.draft.active_idx`;
    // panel rendering uses it to highlight the currently-edited
    // sibling.
    // Thumbnail rows of the Library panel draw each footprint's pads.
    let tiles =
        app.library.library_panel.row_style == crate::library::state::LibraryRowStyle::Thumbnail;
    let internal_footprints: Vec<crate::panels::FootprintLibInternalRow> = editor
        .draft
        .file
        .footprints
        .iter()
        .enumerate()
        .map(|(i, fp)| crate::panels::FootprintLibInternalRow {
            name: fp.name.clone(),
            pad_count: fp.pads.len(),
            is_active: i == editor.draft.active_idx,
            place_block: app.footprint_place_block(i),
            tile: tiles.then(|| std::sync::Arc::new(crate::library::panel::FootprintTile::of(fp))),
        })
        .collect();
    let internal_selected_idx = editor.gui.panel_selected_idx;

    // v0.21 — selected silk-front graphic summary with full per-kind
    // editable geometry. Line + Text get dedicated forms; Arc /
    // Rectangle / Circle / Polygon collapse to `Other` and the
    // panel surfaces a sketch-mode hint instead of a custom form.
    // v0.23 — Pattern Properties sub-form. When the selected sketch
    // entity is the source of an array, surface its parameters so the
    // Properties panel can render the Pattern sub-section. Walks
    // `sketch.arrays` for a match — first hit wins (a single entity
    // can be the source of at most one array in v0.23).
    let selected_array = selected_sketch_entity_id.and_then(|sel_id| {
        let sketch = editor.primitive().sketch.as_ref()?;
        use crate::library::editor::footprint::state::ToolPending;
        use signex_sketch::array::{ArrayKind, NumberingScheme};
        // The pattern whose glyph was clicked wins among those of this
        // source (mockup row 179e), else the first.
        let picked = editor.gui.state.sketch_overlay.selected_pattern;
        let of_source = || sketch.arrays.iter().filter(|a| a.kind.source() == sel_id);
        let array = of_source()
            .find(|a| Some(a.id) == picked)
            .or_else(|| of_source().next())?;
        let kind = match &array.kind {
            ArrayKind::Linear {
                count_expr,
                dx_expr,
                dy_expr,
                depopulation,
                ..
            } => {
                let (mask_expr, suppressed_instances) = suppressed_indices(depopulation.as_ref());
                crate::panels::ArrayKindSummary::Linear {
                    count_expr: count_expr.clone(),
                    dx_expr: dx_expr.clone(),
                    dy_expr: dy_expr.clone(),
                    mask_expr,
                    suppressed_instances,
                }
            }
            ArrayKind::Grid {
                nx_expr,
                ny_expr,
                dx_expr,
                dy_expr,
                depopulation,
                ..
            } => {
                let (mask_expr, suppressed_instances) = depopulation
                    .as_ref()
                    .map(|d| (d.mask_expr.clone(), d.suppressed_instances.clone()))
                    .unwrap_or_default();
                crate::panels::ArrayKindSummary::Grid {
                    nx_expr: nx_expr.clone(),
                    ny_expr: ny_expr.clone(),
                    dx_expr: dx_expr.clone(),
                    dy_expr: dy_expr.clone(),
                    mask_expr,
                    suppressed_instances,
                }
            }
            ArrayKind::Polar {
                count_expr,
                sweep_angle_expr,
                center,
                depopulation,
                ..
            } => {
                let center_position_mm =
                    sketch
                        .entities
                        .iter()
                        .find(|e| e.id == *center)
                        .and_then(|e| match e.kind {
                            signex_sketch::entity::EntityKind::Point { x, y } => Some([x, y]),
                            _ => None,
                        });
                let (mask_expr, suppressed_instances) = suppressed_indices(depopulation.as_ref());
                crate::panels::ArrayKindSummary::Polar {
                    count_expr: count_expr.clone(),
                    sweep_angle_expr: editor
                        .gui
                        .state
                        .sweep_field_text(array.id, sweep_angle_expr),
                    center_position_mm,
                    mask_expr,
                    suppressed_instances,
                }
            }
        };
        let numbering = match &array.numbering {
            NumberingScheme::LinearIncrement { .. } => {
                crate::panels::NumberingSchemeKindUi::LinearIncrement
            }
            NumberingScheme::BgaRowCol { .. } => crate::panels::NumberingSchemeKindUi::BgaRowCol,
            NumberingScheme::Explicit { .. } => crate::panels::NumberingSchemeKindUi::Explicit,
        };
        // v0.25 polish — surface BGA-specific config when the
        // numbering scheme is BgaRowCol so the Properties panel can
        // render skip_letters / start_row / start_col rows.
        let bga_config = match &array.numbering {
            NumberingScheme::BgaRowCol {
                skip_letters,
                start_row,
                start_col,
            } => Some(crate::panels::BgaConfigSummary {
                skip_letters: *skip_letters,
                start_row: *start_row,
                start_col: *start_col,
            }),
            _ => None,
        };
        let repicking_polar_center = matches!(
            editor.gui.state.tool_pending,
            ToolPending::RepickPolarCenter { array_id, .. } if array_id == array.id
        );
        let source = sketch.entities.iter().find(|e| e.id == sel_id);
        let source_position_mm = source.and_then(|e| match e.kind {
            signex_sketch::entity::EntityKind::Point { x, y } => Some([x, y]),
            _ => None,
        });
        let center_position_mm = match &kind {
            crate::panels::ArrayKindSummary::Polar {
                center_position_mm, ..
            } => *center_position_mm,
            _ => None,
        };
        let preview = signex_bake::array::preview_array(
            array,
            sketch,
            source_position_mm,
            center_position_mm,
            crate::panels::PATTERN_PREVIEW_MAX_INSTANCES,
        );
        Some(crate::panels::ArraySummary {
            array_id: array.id,
            kind,
            numbering,
            repicking_polar_center,
            bga_config,
            sweep: match &array.numbering {
                NumberingScheme::LinearIncrement { sweep, .. } => Some(*sweep),
                _ => None,
            },
            increment: match &array.numbering {
                NumberingScheme::LinearIncrement {
                    start_expr,
                    step_expr,
                    ..
                } => Some((start_expr.clone(), step_expr.clone())),
                _ => None,
            },
            preview,
            suppressed_pads: signex_bake::array::drawn_suppressed_pads(sketch, array),
            is_pattern_of_pattern: signex_bake::array::is_pattern_of_pattern(sketch, array.id),
            source_number: source
                .and_then(|e| e.pad.as_ref())
                .map(|p| p.number.clone())
                .unwrap_or_default(),
            source_position_mm,
            center_shown_mm: center_position_mm.map(|centre| editor.gui.state.shown_mm(centre)),
            source_size_mm: editor_pad_size_mm(editor, sel_id),
        })
    });

    let selected_silk_summary = editor.gui.state.selected_silk_f.and_then(|idx| {
        let g = editor.primitive().silk_f.get(idx)?;
        use crate::panels::SilkKindGeometry;
        use signex_library::primitive::footprint::FpGraphicKind;
        let (kind_label, kind) = match &g.kind {
            FpGraphicKind::Line { from, to } => (
                "Line",
                SilkKindGeometry::Line {
                    from_mm: *from,
                    to_mm: *to,
                },
            ),
            FpGraphicKind::Text {
                position,
                content,
                size,
                ..
            } => (
                "Text",
                SilkKindGeometry::Text {
                    position_mm: *position,
                    content: content.clone(),
                    size_mm: *size,
                },
            ),
            FpGraphicKind::Rectangle { .. } => ("Rectangle", SilkKindGeometry::Other),
            FpGraphicKind::Circle { .. } => ("Circle", SilkKindGeometry::Other),
            FpGraphicKind::Arc { .. } => ("Arc", SilkKindGeometry::Other),
            FpGraphicKind::Polygon { .. } => ("Polygon", SilkKindGeometry::Other),
        };
        Some(crate::panels::FootprintSelectedSilkSummary {
            idx,
            kind_label,
            stroke_width_mm: g.stroke_width,
            filled: g.filled,
            from_sketch: g.is_baked(),
            kind,
        })
    });

    Some(FootprintEditorPanelContext {
        path,
        footprint_name: editor.primitive().name.clone(),
        version: editor.primitive().version.clone(),
        mode_kind,
        pad_count,
        editor_pad_count: editor.draft.content.pads.len(),
        sketch_entity_count,
        sketch_constraint_count,
        last_solve,
        rejected_conflicts,
        conflict_suggestion: build_conflict_suggestion(editor),
        suppressed_constraints: super::footprint_summaries::suppressed_constraint_summaries(editor),
        selected_pad,
        selected_pad_count: editor
            .gui
            .state
            .selected_pad
            .map(|_| 1 + editor.gui.state.selected_pads_extra.len())
            .unwrap_or(0),
        selected_sketch_entity,
        auto_fit_courtyard: editor.draft.content.auto_fit_courtyard,
        layer_visibility: editor.gui.state.layer_visibility,
        other_layers: crate::library::editor::footprint::layers::panel_layer_rows(
            editor.primitive(),
            &editor.gui.state.hidden_layer_ids,
            editor.gui.state.draw_layer,
        ),
        draw_layer: editor.gui.state.draw_layer,
        library_siblings,
        library_stem,
        internal_footprints,
        internal_selected_idx,
        sketch_parameters,
        solve_warnings,
        legacy_pad_stack_offer,
        paste_disabled_smd_pads,
        selected_sketch_entity_id,
        selected_sketch_role,
        sketch_host: editor.gui.state.sketch_host(),
        selected_sketch_is_point,
        bake_outcome: shown_outcome(editor).cloned(),
        footprint_bake: FootprintBakeCard::of(editor),
        linked_pad: editor
            .gui
            .state
            .linked_pad(&editor.draft.content, editor.primitive().sketch.as_ref()),
        renumber: super::footprint_renumber::renumber_panel(editor),
        profile_roles,
        centerline_count,
        placement_active,
        placement_paused,
        next_pad_designator_override,
        next_pad_size_x_mm,
        next_pad_size_y_mm,
        next_pad_side,
        next_pad_rotation_deg,
        next_pad_stack: editor.gui.state.next_pad_defaults.stack.clone(),
        next_pad_shape: editor.gui.state.next_pad_defaults.shape.clone(),
        next_pad_drill_diameter_mm: editor.gui.state.next_pad_defaults.drill_diameter_mm,
        next_pad_drill_slot_length_mm: editor.gui.state.next_pad_defaults.drill_slot_length_mm,
        next_pad_template: editor.gui.state.next_pad_defaults.template.clone(),
        next_pad_template_library: editor.gui.state.next_pad_defaults.template_library.clone(),
        next_pad_feature_top: editor.gui.state.next_pad_defaults.feature_top,
        next_pad_feature_bottom: editor.gui.state.next_pad_defaults.feature_bottom,
        next_pad_testpoint: editor.gui.state.next_pad_defaults.testpoint,
        pad_stack_tab: editor.gui.state.pad_stack_tab,
        next_pad_electrical_type: editor.gui.state.next_pad_defaults.electrical_type,
        next_pad_net: editor.gui.state.next_pad_defaults.net.clone(),
        next_pad_locked: editor.gui.state.next_pad_defaults.locked,
        next_pad_kind: editor.gui.state.next_pad_defaults.kind,
        footprint_description: editor.primitive().description.clone(),
        footprint_default_designator: editor.primitive().default_designator.clone(),
        footprint_component_type: editor.primitive().component_type,
        footprint_height_mm: editor.primitive().height_mm,
        step_model: editor
            .primitive()
            .step_attachment
            .as_ref()
            .map(crate::panels::FootprintModelSummary::of),
        next_pad_hole_tolerance_plus_mm: editor.gui.state.next_pad_defaults.hole_tolerance_plus_mm,
        next_pad_hole_tolerance_minus_mm: editor
            .gui
            .state
            .next_pad_defaults
            .hole_tolerance_minus_mm,
        next_pad_hole_rotation_deg: editor.gui.state.next_pad_defaults.hole_rotation_deg,
        next_pad_copper_offset_x_mm: editor.gui.state.next_pad_defaults.copper_offset_x_mm,
        next_pad_copper_offset_y_mm: editor.gui.state.next_pad_defaults.copper_offset_y_mm,
        selected_pour,
        selected_keepout,
        selected_cutout,
        selected_sketch_pad,
        board: app.board_sketch_panel_props(editor),
        snap_options: editor.gui.state.snap_options,
        selection_filter: editor.gui.state.selection_filter,
        snap_subtab: editor.gui.state.snap_subtab,
        props_page: editor.gui.state.props_page,
        snapping_mode: editor.gui.state.snapping_mode,
        // As the user reads them; the state keeps model coordinates.
        guides: editor
            .gui
            .state
            .guides
            .iter()
            .map(|guide| crate::panels::FootprintGuideRow {
                is_vertical: guide.axis
                    == crate::library::editor::footprint::state::GuideAxis::Vertical,
                position_mm: editor
                    .gui
                    .state
                    .guide_shown_mm(guide.axis, guide.position_mm),
                enabled: guide.enabled,
            })
            .collect(),
        guide_menu_open: editor.gui.state.guide_add.menu_open,
        grids: editor.gui.state.grids.clone(),
        active_grid_idx: editor.gui.state.active_grid_idx,
        grid_view: editor.gui.state.grid_view.clone(),
        selected_silk_summary,
        selected_array,
        selected_pad_shape_params,
        numeric_buffers: editor.gui.state.numeric_buffers.clone(),
        illustration_hover: editor.gui.state.properties_hover.clone(),
        courtyard_extent_mm: courtyard_extent_mm(&editor.gui.state, &editor.draft.content),
        courtyard_expansion_mm: crate::library::editor::footprint::COURTYARD_SLACK_MM,
        pad_outlines: editor
            .draft
            .content
            .pads
            .iter()
            .map(|pad| crate::panels::PadOutlineSummary {
                position_mm: [pad.position_mm.0, pad.position_mm.1],
                size_mm: [pad.size_mm.0, pad.size_mm.1],
                rotation_deg: pad.rotation_deg,
                corners_mm: pad.rotated_corners_mm().map(|(x, y)| [x, y]),
                shape: pad.shape.clone(),
                has_drill: pad.drill_diameter_mm.is_some(),
                number: pad.number.clone(),
                template: pad.template.clone(),
                template_library: pad.template_library.clone(),
            })
            .collect(),
        silk_segments: crate::panels::outline_segments(
            &[
                editor.primitive().silk_f.as_slice(),
                editor.primitive().generated.silk.as_slice(),
            ]
            .concat(),
        ),
        assembly_segments: crate::panels::outline_segments(
            &[
                editor.primitive().fab_f.as_slice(),
                editor.primitive().generated.assembly.as_slice(),
            ]
            .concat(),
        ),
        generated: editor.primitive().generated.clone(),
        body_extent_mm: signex_bake::body_extent(editor.primitive()),
        pin_one_dot_missing: signex_bake::pin_one_dot_is_missing(editor.primitive()),
        sketch_state: {
            use crate::library::editor::standalone::dof_chip;
            let (tone, label) = dof_chip::dof_state(editor);
            let dof = dof_chip::sketch_dof(editor);
            crate::panels::SketchStateSummary { tone, label, dof }
        },
    })
}

/// The courtyard's extent: the generated rectangle, else the extent of the
/// outline-following polygon.
fn courtyard_extent_mm(
    state: &crate::library::editor::footprint::state::FootprintEditorState,
    content: &crate::app::FootprintContent,
) -> Option<[f64; 4]> {
    if let Some(c) = content.courtyard_mm {
        return Some([c.min_x, c.min_y, c.max_x, c.max_y]);
    }
    let outline = state.courtyard_outline(content)?;
    outline.iter().fold(None, |extent, &(x, y)| {
        Some(match extent {
            Some([x0, y0, x1, y1]) => [f64::min(x0, x), f64::min(y0, y), x1.max(x), y1.max(y)],
            None => [x, y, x, y],
        })
    })
}

/// Copper size in mm of the editor pad bound to sketch entity `id`.
fn editor_pad_size_mm(
    editor: &crate::app::FootprintDocument,
    id: signex_sketch::id::SketchEntityId,
) -> Option<[f64; 2]> {
    editor
        .draft
        .content
        .pads
        .iter()
        .find(|pad| pad.sketch_entity_id == Some(id))
        .map(|pad| [pad.size_mm.0, pad.size_mm.1])
}

/// A linear or polar pattern's mask and suppressed instances, each entry
/// `(i, 0)` flattened to its index `i`.
fn suppressed_indices(
    depopulation: Option<&signex_sketch::array::GridDepopulation>,
) -> (String, Vec<u32>) {
    depopulation
        .map(|d| {
            let suppressed = d
                .suppressed_instances
                .iter()
                .filter_map(|&(i, j)| (j == 0).then_some(i))
                .collect();
            (d.mask_expr.clone(), suppressed)
        })
        .unwrap_or_default()
}
