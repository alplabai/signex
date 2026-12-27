use iced::Task;
use signex_types::coord::Unit;

use super::super::*;
use crate::app::command::{Planned, RunShown, run_click};

mod child_sheet_create;
#[cfg(test)]
mod child_sheet_create_tests;
mod child_sheet_path;
#[cfg(test)]
mod commit_order_tests;
#[cfg(test)]
mod cursor_after_gesture_tests;
#[cfg(test)]
mod cursor_moved_tests;
pub(crate) use child_sheet_path::{
    escapes_through_symlink, link_from, reference_from, relative_within, resolve_new_sheet_path,
};
mod break_wire_tool;
mod clicked;
pub(in crate::app::handlers) use clicked::WirePoint;
mod descend;
pub(crate) mod net_color_click;
mod sheet_open;
#[cfg(test)]
pub(crate) mod sheet_open_tests;
pub use sheet_open::{AfterOpen, PendingSheetOpen, SheetOpen};
mod double_clicked;
#[cfg(test)]
mod drag_every_kind_tests;
mod field_edit;
#[cfg(test)]
mod field_edit_click_away_tests;
pub(crate) use field_edit::{editor_placeholder, next_part_field};
pub(crate) mod fit_view;
mod grip_drop;
#[cfg(test)]
mod harness_grip_tests;
mod layout_drag;
mod measure_tool;
mod move_pick;
mod place_directive;
pub(crate) mod place_harness;
#[cfg(test)]
mod place_harness_preview_tests;
#[cfg(test)]
mod region_grip_tests;
#[cfg(test)]
mod shape_grip_tests;
pub(crate) use place_directive::{blanket_directive, compile_mask_directive, diff_pair_directive};
mod annotation_pause;
#[cfg(test)]
mod annotation_pause_tests;
mod dimension_tool;
mod pause_end;
#[cfg(test)]
mod pause_end_tests;
pub(crate) use dimension_tool::ends_held_resume_esc;
mod place_bezier;
mod place_curve;
#[cfg(test)]
mod place_curve_tests;
pub(crate) use place_curve::curve_tool_of;
mod place_dimension;
pub(crate) use place_directive::{
    DIRECTIVE_AS_GIVEN, NET_PARAMETERS_OFF_WIRE, edit_target_has_wire_at,
};
pub(crate) use place_directive::{net_parameters_directive, parse_value};
mod directive_panel;
mod place_drawing;
pub(crate) use place_drawing::{
    arc_drawing, circle_drawing, line_drawing, polyline_drawing, rect_drawing,
};
#[cfg(test)]
mod object_preview_tests;
mod port_net_params;
pub(crate) use place_dimension::{AnnotationTool, DimensionToolStyle, dimension_from_clicks};
mod place_label;
mod place_table;
pub(crate) use place_label::{GLOBAL_PORT_SHAPE, label_command};
mod place_point;
pub(crate) use place_point::{
    junction_command, no_connect_command, no_erc_command, power_commands,
};
mod place_text;
mod place_wire;
pub(crate) mod point_preview;
#[cfg(test)]
mod point_preview_tests;
pub(crate) use place_wire::{DEFAULT_WIRE_STYLE, bus_commands, wire_commands};
mod shape_tool;
pub(crate) use shape_tool::previewed_polyline;
#[cfg(test)]
mod shape_tool_tests;
mod sheet_tool;
pub use sheet_tool::SheetPlaceJobs;
pub(crate) use sheet_tool::previewed_child_sheet;
#[cfg(test)]
mod dimension_tool_holder_tests;
#[cfg(test)]
mod dimension_tool_keys_tests;
#[cfg(test)]
mod dimension_tool_pause_tests;
#[cfg(test)]
mod dimension_tool_tests;
#[cfg(test)]
mod dimension_tool_window_tests;
mod library_status;
#[cfg(test)]
pub(crate) mod placement_tests;
#[cfg(test)]
mod power_ghost_text_tests;
#[cfg(test)]
mod redraw_tests;
mod status_activity;
mod status_readout;
mod sync_sheet_pins;
pub(crate) use sync_sheet_pins::PendingFileSync;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod undocked_editor_tests;
mod viewport_resize;
#[cfg(test)]
mod viewport_resize_tests;
mod wire_corner;
#[cfg(test)]
mod wire_corner_tests;
#[cfg(test)]
mod wire_merge_tests;
#[cfg(test)]
mod wire_second_click_tests;
#[cfg(test)]
mod wire_undo_tests;

/// Run `commands` on the sheet edits go to, one undo step shown as `shown`:
/// whether the sheet changed, or why not, which Messages already says.
/// Without commands nothing is asked and nothing changes.
pub(crate) fn try_commit_edit(
    app: &mut Signex,
    shown: RunShown,
    commands: Vec<signex_engine::Command>,
) -> Result<bool, String> {
    if commands.is_empty() {
        return Ok(false);
    }
    let planned = Planned {
        commands,
        kept: (),
        step: None,
    };
    run_click(app, shown, planned).map(|landed| landed.changed)
}

/// [`try_commit_edit`] for a caller that needs no reason.
pub(crate) fn commit_edit(
    app: &mut Signex,
    shown: RunShown,
    commands: Vec<signex_engine::Command>,
) -> bool {
    try_commit_edit(app, shown, commands).unwrap_or(false)
}

/// Read the shape width + fill defaults out of the current
/// pre_placement slot (TAB-configured) so shape tools pick up the
/// user's Width/Fill edits when committing the next click.
pub(crate) fn pre_placement_shape(
    doc: &super::super::state::DocumentState,
    view: &super::super::state::DocumentViewState,
) -> (f64, signex_types::schematic::FillType) {
    let (default_mm, default_fill) = default_shape(doc);
    view.panel_ctx
        .pre_placement
        .as_ref()
        .map(|pp| {
            let w = if pp.shape_width_mm > 0.0 {
                pp.shape_width_mm
            } else {
                default_mm
            };
            (w, pp.shape_fill)
        })
        .unwrap_or((default_mm, default_fill))
}

/// The project's shape width and fill on the sheet the edit targets: what a
/// shape placed without the form takes (an agent or CLI run, #2326). An unset
/// width is written as the project's shape default (#2026), so the placed
/// shape shows the width it draws at.
pub(crate) fn default_shape(
    doc: &super::super::state::DocumentState,
) -> (f64, signex_types::schematic::FillType) {
    let defaults = doc.active_schematic_defaults();
    (defaults.shape_stroke_mm(0.0), defaults.shape_fill)
}

impl Signex {
    pub(crate) fn handle_canvas_interaction_event(&mut self, event: CanvasEvent) -> Task<Message> {
        handle_canvas_interaction_event(self, event)
    }

    pub(crate) fn handle_unit_cycle_request(&mut self) -> Task<Message> {
        handle_unit_cycle_request(self)
    }

    pub(crate) fn resolve_child_sheet_path(
        &self,
        child_filename: &str,
    ) -> Option<std::path::PathBuf> {
        resolve_child_sheet_path(self, child_filename)
    }

    /// Focus the tab already showing `path`, or reattach the dirty engine
    /// parked without a tab (#1135). `false` when no document holds the file.
    /// Touches no file.
    pub(crate) fn focus_open_sheet(&mut self, path: &std::path::Path) -> bool {
        focus_open_sheet(self, path)
    }

    /// The first selected sheet symbol on the active sheet: its uuid and the
    /// file it references.
    pub(crate) fn selected_child_sheet(&self) -> Option<(uuid::Uuid, String)> {
        selected_child_sheet(self)
    }

    /// File references of every selected sheet symbol on the active sheet,
    /// each distinct file once, in selection order.
    pub(crate) fn selected_child_sheet_filenames(&self) -> Vec<String> {
        selected_child_sheet_filenames(self)
    }

    /// Open Sheet on the selected sheet symbol; `None` when none is selected.
    pub(crate) fn open_selected_child_sheet(&mut self) -> Option<Task<Message>> {
        open_selected_child_sheet(self)
    }

    /// The document a reported cursor point belongs to: the active schematic,
    /// else the active tab (a PCB has no `active_path`). `active_path` comes
    /// first because an undocked schematic window's event swaps it but not
    /// `active_tab`. An undocked PCB window's event swaps both (#494), and
    /// both then name its tab.
    fn cursor_document_now(&self) -> Option<&std::path::Path> {
        cursor_document_now(self)
    }

    /// The last reported cursor point on the sheet (world mm), when it belongs
    /// to the document now in view; `None` before the first hover or after a
    /// tab switch.
    pub(crate) fn cursor_world_now(&self) -> Option<(f64, f64)> {
        cursor_world_now(self)
    }

    /// Whether `world` lies on an object of the sheet in view, with that
    /// sheet's net-class and special-string widths. Run when a canvas menu
    /// opens, inside an undocked window's swap for its menu (#2629).
    pub(crate) fn sheet_object_at(&self, world: Option<(f64, f64)>) -> bool {
        sheet_object_at(self, world)
    }

    /// Redraw the active schematic or PCB canvas after its camera moved.
    fn clear_active_camera_caches(&mut self) {
        clear_active_camera_caches(self)
    }
}

fn handle_canvas_interaction_event(app: &mut Signex, event: CanvasEvent) -> Task<Message> {
    match event {
        CanvasEvent::CursorAt { x, y, zoom_pct } => {
            app.ui_state.cursor_x = x as f64;
            app.ui_state.cursor_y = y as f64;
            app.pre_placement_cursor_moved(x as f64, y as f64);
            app.dimension_tool_cursor_moved();
            if app.ui_state.cursor_document.as_deref() != app.cursor_document_now() {
                app.ui_state.cursor_document =
                    app.cursor_document_now().map(std::path::Path::to_path_buf);
            }
            // Hover detection: one hit test against the active sheet
            // feeds both the symbol tooltip (a 700 ms dwell on a placed
            // symbol) and the net-insight dwell (#1270), which reads the
            // index only once the dwell is up.
            let hit = app.item_hit_at(x as f64, y as f64);
            app.observe_net_hover(hit, (x as f64, y as f64));
            // Mockup row 197: a Notebook badge under the pointer shows its card.
            app.observe_notebook_badge_hover(x as f64, y as f64);
            // #3522: a timing lane under the pointer previews its net.
            app.observe_timing_lane_hover(x as f64, y as f64);
            // #3401: text drawn in a stand-in font names its family.
            app.interaction_state.hover_font_family =
                hit.and_then(|hit| app.substituted_family_of(hit));
            let hover_uuid: Option<uuid::Uuid> = hit.and_then(|hit| {
                matches!(hit.kind, signex_types::schematic::SelectedKind::Symbol)
                    .then_some(hit.uuid)
            });
            if hover_uuid != app.interaction_state.hover_symbol_uuid {
                app.interaction_state.hover_symbol_uuid = hover_uuid;
                app.interaction_state.hover_started_at =
                    hover_uuid.map(|_| std::time::Instant::now());
            }
            // Track screen position for the tooltip's translate
            // offset on every move, even if the symbol is the
            // same (the card follows the cursor).
            app.interaction_state.hover_screen_pos = if hover_uuid.is_some() {
                Some(app.interaction_state.last_mouse_pos)
            } else {
                None
            };
            // Lasso auto-sample: while a lasso is anchored (>= 1
            // vertex already committed), sample a new vertex each
            // time the cursor moves more than SAMPLE_MIN from the
            // last recorded point. Produces a freehand polyline
            // between the two clicks.
            // Sample at a constant ~6 screen pixels so the lasso
            // tracks the cursor at all zoom levels. At 100% zoom
            // (scale=3 px/mm) that's 2.0 mm world; at 50% zoom
            // we need 4.0 mm world for the same screen distance.
            // `zoom_pct` comes from `camera.zoom_percent()` which
            // is `scale/3 * 100`, so mm-per-6px = 200 / zoom_pct.
            const SAMPLE_MIN_PX: f64 = 6.0;
            let sample_min_mm = if zoom_pct > 1.0 {
                (SAMPLE_MIN_PX * 100.0) / (zoom_pct * 3.0)
            } else {
                2.0
            };
            let sampled = if let Some(pts) = app.ui_state.lasso_polygon.as_mut()
                && let Some(&last) = pts.last()
            {
                let dx = x as f64 - last.x;
                let dy = y as f64 - last.y;
                if (dx * dx + dy * dy).sqrt() >= sample_min_mm {
                    pts.push(signex_types::schematic::Point::new(x as f64, y as f64));
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if sampled {
                app.sync_lasso_polygon_to_canvas();
            }
        }
        CanvasEvent::Clicked { world_x, world_y } => {
            // #3522: a lane of a selected timing diagram highlights its net.
            if let Some(task) = app.timing_lane_clicked(world_x, world_y) {
                return task;
            }
            // #4142: a click that selects nothing may pick a keepout.
            let armed = app.keepout_pick_armed();
            let task = app.handle_canvas_clicked(world_x, world_y, WirePoint::EndsWire);
            let at = signex_types::schematic::Point::new(world_x, world_y);
            app.keepout_clicked(at, armed);
            return task;
        }
        // #3211: Alt+click on a badge lists its blocks; elsewhere it is
        // the plain click it always was.
        CanvasEvent::AltClicked { world_x, world_y } => {
            app.ui_state.annotations.badge_menu = None;
            if app.interaction_state.current_tool == Tool::Select
                && app.interaction_state.placement.is_none()
                && let Some(task) = app.alt_click_notebook_badge(world_x, world_y)
            {
                app.end_notebook_probe_dim();
                return task;
            }
            return app.handle_canvas_clicked(world_x, world_y, WirePoint::EndsWire);
        }
        CanvasEvent::MoveSelected {
            dx,
            dy,
            connections,
        } => {
            // Snap so the PRIMARY selected item's connection point (its
            // stored `position`) lands on a grid dot after the move, not
            // just the drag delta. Snapping only the delta preserves an
            // off-grid origin; users expect the endpoint to be on-grid.
            let (dx, dy) = crate::canvas::drag_preview::snapped_move_delta(
                app.active_render_snapshot(),
                &app.interaction_state.active_canvas().selected,
                dx,
                dy,
                app.ui_state.snap_enabled,
                crate::canvas::grid::pitch_mm_exact(app.ui_state.grid_size_mm),
                app.ui_state.snap_hotspots.then(|| {
                    signex_types::schematic::hotspot_capture_radius(if app.ui_state.snap_enabled {
                        crate::canvas::grid::pitch_mm_exact(app.ui_state.grid_size_mm)
                    } else {
                        0.0
                    })
                }),
            );
            if (dx.abs() > 0.001 || dy.abs() > 0.001)
                && !app
                    .interaction_state
                    .active_canvas_mut()
                    .selected
                    .is_empty()
            {
                let command = signex_engine::Command::MoveSelection {
                    items: app.interaction_state.active_canvas().selected.clone(),
                    dx,
                    dy,
                    keep_wires: connections.keeps_wires(app.ui_state.move_keeps_wires),
                    wiring: app.interaction_state.drag_wiring,
                };
                commit_edit(app, RunShown::ONE_EDIT, vec![command]);
            }
        }
        CanvasEvent::MovePicked { world_x, world_y } => {
            app.handle_canvas_move_picked(world_x, world_y);
        }
        CanvasEvent::WireEndDragged {
            wire,
            start,
            x,
            y,
            connections,
        } => {
            // The canvas already snapped the end; the engine keeps a
            // straight wire on its line and brings the attached wires.
            let command = signex_engine::Command::MoveWireEnd {
                wire,
                start,
                to: signex_types::schematic::Point::new(x, y),
                keep_wires: connections.keeps_wires(app.ui_state.move_keeps_wires),
            };
            commit_edit(app, RunShown::ONE_EDIT, vec![command]);
        }
        CanvasEvent::BezierPointsDragged { drawing, points } => {
            app.apply_annotation_edit_to(
                drawing,
                &crate::app::sch_tables::AnnotationEdit::BezierPoints(points),
            );
        }
        CanvasEvent::DoubleClicked {
            world_x,
            world_y,
            screen_x: _,
            screen_y: _,
        } => return app.handle_canvas_double_clicked(world_x, world_y),
        CanvasEvent::BoxSelect {
            x1,
            y1,
            x2,
            y2,
            direction,
        } => {
            // #4142: a box select drops the keepout pick.
            app.drop_keepout_pick();
            return app.handle_selection_request(selection_request::SelectionRequest::BoxSelect {
                x1,
                y1,
                x2,
                y2,
                direction,
            });
        }
        CanvasEvent::CursorLeft => app.clear_canvas_hover(),
        CanvasEvent::CursorMoved | CanvasEvent::ViewMoved => {
            // The sheet background (paper, grid, frame) follows the camera
            // alone, so a hover keeps its cache; a pan or zoom drops it
            // (and `draw_background` re-checks the camera, #1993).
            if matches!(event, CanvasEvent::ViewMoved) {
                app.interaction_state.active_canvas_mut().clear_bg_cache();
            }
            app.interaction_state
                .active_canvas_mut()
                .clear_overlay_cache();
            app.interaction_state.pcb_canvas.clear_bg_cache();
            app.interaction_state.active_canvas().cancel_pending_fit();
            app.interaction_state.pcb_canvas.pending_fit.set(None);
        }
        CanvasEvent::CenterAtCursor => {
            // `cursor_x/y` is the world position `CursorAt` last reported.
            // It means nothing in another document (a tab switched with
            // the keyboard, another window), nor before the first hover.
            if app.ui_state.cursor_document.is_none()
                || app.ui_state.cursor_document.as_deref() != app.cursor_document_now()
            {
                return Task::none();
            }
            let (x, y) = (app.ui_state.cursor_x as f32, app.ui_state.cursor_y as f32);
            // A user camera move cancels a deferred fit, as in `CursorMoved`;
            // otherwise a queued fit lands afterwards and undoes the centring.
            app.interaction_state.active_canvas().cancel_pending_fit();
            app.interaction_state.pcb_canvas.pending_fit.set(None);
            if app.has_active_schematic() {
                app.interaction_state
                    .active_canvas_mut()
                    .center_on_world(x, y);
            } else if app.has_active_pcb() {
                app.interaction_state.pcb_canvas.center_on_world(x, y);
            }
            app.clear_active_camera_caches();
        }
        CanvasEvent::FitAll => {
            // The board in 3D frames itself (#2390).
            if app.fit_board_3d() {
                return Task::none();
            }
            if app.has_active_schematic() {
                app.interaction_state.active_canvas_mut().fit_to_content();
            } else if app.has_active_pcb() {
                app.interaction_state.pcb_canvas.fit_to_board();
            }
            app.clear_active_camera_caches();
        }
        CanvasEvent::FitSelection => app.fit_selection(),
        CanvasEvent::EdgePanTicked => return app.edge_pan_ticked(),
        CanvasEvent::EdgePan(msg) => return app.dispatch_edge_pan_message(msg),
        CanvasEvent::RedrawRequested => {
            app.clear_active_camera_caches();
            if app.has_active_schematic() {
                app.interaction_state
                    .active_canvas_mut()
                    .clear_overlay_cache();
            }
        }
        CanvasEvent::CtrlClicked { world_x, world_y } => {
            // A link of a rich text note opens; elsewhere Ctrl+click
            // adds to the selection (#1114, mockup row 203).
            if let Some(open) = app.rich_note_link_at(world_x, world_y) {
                return open;
            }
            if let Some(snapshot) = app.active_render_snapshot()
                && let Some(hit) = crate::schematic_runtime::hit_test::hit_test_styled(
                    snapshot,
                    &app.interaction_state.active_canvas().designators,
                    world_x,
                    world_y,
                    app.active_wire_widths(),
                )
                && crate::app::handlers::selection_workflow::passes_filter(
                    &hit,
                    snapshot,
                    &app.interaction_state.selection_filters,
                )
            {
                if let Some(pos) = app
                    .interaction_state
                    .canvas
                    .selected
                    .iter()
                    .position(|s| s.uuid == hit.uuid)
                {
                    app.interaction_state
                        .active_canvas_mut()
                        .selected
                        .remove(pos);
                } else {
                    app.interaction_state.active_canvas_mut().selected.push(hit);
                    // An added member brings its whole union along; taking
                    // one off narrows the selection for Remove Selection
                    // from Union (#2745, docs/SCHEMATIC_UNIONS.md).
                    app.expand_selection_to_unions();
                }
                app.interaction_state
                    .active_canvas_mut()
                    .clear_overlay_cache();
                app.update_selection_info();
                app.sync_label_class_pick();
            }
        }
    }

    Task::none()
}

fn handle_unit_cycle_request(app: &mut Signex) -> Task<Message> {
    // The active editor's own set (#3476); the schematic's when none.
    let set = app.active_unit_set().unwrap_or(&Unit::SCHEMATIC);
    let next = app.ui_state.unit.next_in(set);
    app.set_unit(next)
}

fn resolve_child_sheet_path(app: &Signex, child_filename: &str) -> Option<std::path::PathBuf> {
    // #339/#406 — resolve a relative child reference against the directory
    // of the sheet that CARRIES the reference (the active tab's path), not
    // the project directory. This matches `project_graph` / the
    // netlist, so navigation lands on the same file the netlist stitched
    // instead of a phantom sibling beside the `.snxprj`. Falls back to the
    // project directory when the active tab is unsaved (no path). Both call
    // sites go through the one shared resolver (`resolve_child_reference`),
    // which also handles the empty and absolute-reference cases. An edit
    // from operands naming its document (#2199) carries it there instead.
    let parent_dir = app
        .document_state
        .agent_edits
        .target
        .clone()
        .or_else(|| app.active_tab_path())
        .and_then(|path| path.parent().map(std::path::PathBuf::from))
        .or_else(|| {
            app.document_state
                .active_loaded_project()
                .and_then(|p| p.path.parent().map(std::path::PathBuf::from))
        })
        .unwrap_or_default();
    crate::app::project_sheets::resolve_child_reference(&parent_dir, child_filename)
}

fn focus_open_sheet(app: &mut Signex, path: &std::path::Path) -> bool {
    if app.sheet_switch_refused_in_window("Switching to a sheet") {
        return false;
    }
    if let Some(index) = app
        .document_state
        .tabs
        .iter()
        .position(|tab| tab.path == path)
    {
        if index != app.document_state.active_tab {
            app.park_active_schematic_session();
            app.document_state.active_tab = index;
            app.sync_active_tab();
        }
        return true;
    }
    // A dirty engine parked without a tab holds unsaved edits: reattach
    // it rather than replace it with the on-disk sheet (#1135).
    // Only an engine: a parked board is no sheet to attach.
    if app.document_state.engines.contains_key(path) && app.document_state.is_document_dirty(path) {
        let title = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
            .unwrap_or_else(|| "Schematic".to_string());
        app.attach_parked_schematic_tab(path.to_path_buf(), title);
        return true;
    }
    false
}

fn selected_child_sheet(app: &Signex) -> Option<(uuid::Uuid, String)> {
    // Read the engine document (the source of truth) rather than the
    // render snapshot, which is only a derived copy.
    let document = app.document_state.active_engine()?.document();
    app.interaction_state
        .active_canvas()
        .selected
        .iter()
        .find(|item| item.kind == signex_types::schematic::SelectedKind::ChildSheet)
        .and_then(|item| {
            document
                .child_sheets
                .iter()
                .find(|sheet| sheet.uuid == item.uuid)
                .map(|sheet| (sheet.uuid, sheet.filename.clone()))
        })
}

fn selected_child_sheet_filenames(app: &Signex) -> Vec<String> {
    let Some(engine) = app.document_state.active_engine() else {
        return Vec::new();
    };
    let document = engine.document();
    let mut filenames: Vec<String> = Vec::new();
    for item in &app.interaction_state.active_canvas().selected {
        if item.kind != signex_types::schematic::SelectedKind::ChildSheet {
            continue;
        }
        let Some(sheet) = document.child_sheets.iter().find(|s| s.uuid == item.uuid) else {
            continue;
        };
        if !filenames.contains(&sheet.filename) {
            filenames.push(sheet.filename.clone());
        }
    }
    filenames
}

fn open_selected_child_sheet(app: &mut Signex) -> Option<Task<Message>> {
    let (sheet_symbol, filename) = app.selected_child_sheet()?;
    Some(app.open_sheet_through_symbol(sheet_symbol, filename.as_str()))
}

fn cursor_document_now(app: &Signex) -> Option<&std::path::Path> {
    app.document_state.active_path.as_deref().or_else(|| {
        app.document_state
            .tabs
            .get(app.document_state.active_tab)
            .map(|tab| tab.path.as_path())
    })
}

fn cursor_world_now(app: &Signex) -> Option<(f64, f64)> {
    let known = app.ui_state.cursor_document.as_deref()?;
    (Some(known) == app.cursor_document_now())
        .then_some((app.ui_state.cursor_x, app.ui_state.cursor_y))
}

fn sheet_object_at(app: &Signex, world: Option<(f64, f64)>) -> bool {
    let Some((x, y)) = world else {
        return false;
    };
    app.interaction_state
        .active_canvas()
        .hit_item_at(x, y, app.active_wire_widths(), app.active_class_revision())
        .is_some()
}

fn clear_active_camera_caches(app: &mut Signex) {
    if app.has_active_schematic() {
        let canvas = app.interaction_state.active_canvas_mut();
        canvas.clear_bg_cache();
        canvas.clear_content_cache();
    } else if app.has_active_pcb() {
        let canvas = &mut app.interaction_state.pcb_canvas;
        canvas.clear_bg_cache();
        canvas.clear_content_cache();
    }
}
