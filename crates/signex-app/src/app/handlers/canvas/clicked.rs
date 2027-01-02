use iced::Task;

use super::super::super::*;
use super::shape_tool::ClickKind;
use crate::app::command::RunShown;
use crate::app::handlers::dock::row_edit::row_edit;

/// What a Wire tool point does to the wire in progress
/// (docs/DECISIONS.md, 2026-11-24).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::app::handlers) enum WirePoint {
    /// A click: the second point places the wire and ends it; the tool
    /// stays armed for the next wire.
    EndsWire,
    /// The add-vertex key (#1669): the point is a corner, the wire goes on.
    AddsVertex,
}

impl Signex {
    pub(in crate::app::handlers) fn handle_canvas_clicked(
        &mut self,
        world_x: f64,
        world_y: f64,
        wire_point: WirePoint,
    ) -> Task<Message> {
        handle_canvas_clicked(self, world_x, world_y, wire_point)
    }

    /// What a click of the armed tool does at `(wx, wy)`, already snapped
    /// (or typed in the Tab form); `world` is the raw point a selection
    /// click hit-tests.
    pub(in crate::app::handlers) fn click_with_tool(
        &mut self,
        (wx, wy): (f64, f64),
        (world_x, world_y): (f64, f64),
        wire_point: WirePoint,
    ) -> Task<Message> {
        click_with_tool(self, (wx, wy), (world_x, world_y), wire_point)
    }

    /// A wire belongs to the canvas it started on: a click on another one
    /// must not commit a segment from that sheet's point into this sheet.
    /// The old wire ends, so the click starts a new one here.
    fn end_wire_of_another_canvas(&mut self) {
        end_wire_of_another_canvas(self)
    }

    /// The first click of a wire or bus: anchor it at `pt`.
    fn start_wire_drawing(&mut self, pt: signex_types::schematic::Point) {
        start_wire_drawing(self, pt)
    }

    /// After a committed segment: the next one starts at `end_pt`.
    fn continue_wire_drawing(&mut self, end_pt: signex_types::schematic::Point) {
        continue_wire_drawing(self, end_pt)
    }

    /// After the wire's second click: no wire in progress, the tool stays
    /// armed and the next click starts a new wire.
    fn end_wire_drawing(&mut self) {
        end_wire_drawing(self)
    }
}

fn handle_canvas_clicked(
    app: &mut Signex,
    world_x: f64,
    world_y: f64,
    wire_point: WirePoint,
) -> Task<Message> {
    // The dim of a notebook cross-probe ends at the next click (#3092),
    // and a badge's block menu closes (#3211).
    app.end_notebook_probe_dim();
    app.ui_state.annotations.badge_menu = None;
    // Lasso: first click anchors the start,
    // the cursor path auto-samples vertices, a second
    // click closes the polygon and commits. Escape /
    // right-click cancels.
    if app.ui_state.lasso_polygon.is_some() {
        let (vx, vy) = app.snap_to_grid(world_x, world_y);
        let has_start = app
            .ui_state
            .lasso_polygon
            .as_ref()
            .is_some_and(|v| !v.is_empty());
        if !has_start {
            // First click — anchor vertex 0.
            if let Some(poly) = app.ui_state.lasso_polygon.as_mut() {
                poly.push(signex_types::schematic::Point::new(vx, vy));
            }
            app.sync_lasso_polygon_to_canvas();
            return Task::none();
        }
        // Second click — close and commit. Append the
        // click position as the final vertex so the
        // polygon lands exactly where the user clicked.
        let mut pts = app.ui_state.lasso_polygon.take().unwrap_or_default();
        pts.push(signex_types::schematic::Point::new(vx, vy));
        if pts.len() >= 3 {
            let poly: Vec<(f64, f64)> = pts.iter().map(|p| (p.x, p.y)).collect();
            if let Some(snapshot) = app.active_render_snapshot() {
                let filters = app.interaction_state.selection_filters.clone();
                app.interaction_state.active_canvas_mut().selected =
                    crate::schematic_runtime::hit_test::hit_test_polygon(snapshot, &poly)
                        .into_iter()
                        .filter(|h| {
                            crate::app::handlers::selection_workflow::passes_filter(
                                h, snapshot, &filters,
                            )
                        })
                        .collect();
                app.update_selection_info();
                app.sync_label_class_pick();
            }
        }
        // `lasso_polygon` already drained via `.take()` above;
        // mirror the None into the canvas copy + invalidate
        // the overlay cache.
        app.sync_lasso_polygon_to_canvas();
        return Task::none();
    }
    // Net-colour flood: the user picked a swatch from the
    // Active Bar and is now clicking a wire. Union-find the
    // whole connected net and apply the colour (or clear it
    // if alpha == 0) as one undoable engine edit of the sheet
    // (`commit_net_colors`, the path the `color_net` command runs).
    if let Some(pending) = app.ui_state.pending_net_color {
        // Snap the click point to the grid before hit
        // testing so the click lands where the pen ghost
        // previewed. Without this the cursor's raw world
        // coords can land a full grid cell off the nearest
        // wire — the visible pen snaps, but the hit target
        // was being missed.
        let (hit_x, hit_y) = if app.ui_state.snap_enabled && app.ui_state.grid_size_mm > 0.0 {
            let g = crate::canvas::grid::pitch_mm_exact(app.ui_state.grid_size_mm);
            ((world_x / g).round() * g, (world_y / g).round() * g)
        } else {
            (world_x, world_y)
        };
        let net = app.net_elements_at(hit_x, hit_y);
        if !net.is_empty() {
            app.commit_net_colors(&net, pending);
        }
        // Continuous placement: stay armed
        // until the user right-clicks or presses Escape.
        // Empty-canvas clicks are no-ops; wire clicks keep
        // the pen ready for the next net. Return early so
        // the normal selection path doesn't run and pick
        // up the clicked wire as a selection.
        return Task::none();
    }
    // Z-order reference picker: the user previously chose
    // Bring-To-Front-Of / Send-To-Back-Of on the Active Bar
    // and is now clicking a reference item. Resolve the hit,
    // emit a Reorder command, and clear the picker: the user
    // clicks the object to reorder against.
    if let Some(picker) = app.ui_state.reorder_picker {
        if let Some(snapshot) = app.active_render_snapshot() {
            let hit = crate::schematic_runtime::hit_test::hit_test_styled(
                snapshot,
                &app.interaction_state.active_canvas().designators,
                world_x,
                world_y,
                app.active_wire_widths(),
            );
            if let Some(reference) = hit {
                let direction = match picker {
                    super::super::super::state::ReorderPicker::Above => {
                        signex_engine::ReorderDirection::JustAbove(reference.uuid)
                    }
                    super::super::super::state::ReorderPicker::Below => {
                        signex_engine::ReorderDirection::JustBelow(reference.uuid)
                    }
                };
                let items = app.interaction_state.active_canvas_mut().selected.clone();
                row_edit(
                    app,
                    RunShown::ONE_EDIT_OVERLAY_KEPT,
                    vec![signex_engine::Command::ReorderObjects { items, direction }],
                );
            }
        }
        app.ui_state.reorder_picker = None;
        app.interaction_state
            .active_canvas_mut()
            .reorder_picker_armed = false;
        app.interaction_state
            .active_canvas_mut()
            .clear_overlay_cache();
        return Task::none();
    }

    // Placement pause: while the ghost is frozen
    // (TAB pressed, pre-placement form open), canvas clicks are
    // suppressed so the user can edit properties without a
    // stray click dropping an object. `pre_placement` lives on
    // past Resume so the first click after Resume inherits the
    // edited defaults — so key the gate on `placement_paused`,
    // not on `pre_placement.is_some()`.
    if app.interaction_state.active_canvas_mut().placement_paused {
        return Task::none();
    }
    // A tool paused in another window, whatever the tool, belongs to that
    // window's sheet: this canvas ignores the click (#2842).
    if app.is_pause_of_another(None) {
        return Task::none();
    }
    // A click outside the inline editor commits its current value
    // and returns to normal selection — same convention as most
    // IDEs (Escape cancels, click elsewhere confirms). An editor on a sheet
    // that is not in view is not on this canvas.
    if !app.has_text_typed_elsewhere()
        && let Some(state) = app.interaction_state.editing_text.take()
    {
        app.commit_text_edit(state);
        return Task::none();
    }
    // Mockup row 197: a click on a Notebook badge opens the notebook at
    // its first block instead of selecting.
    if app.interaction_state.current_tool == Tool::Select
        && app.interaction_state.placement.is_none()
        && let Some(task) = app.click_notebook_badge(world_x, world_y)
    {
        return task;
    }
    let (wx, wy) = if app.interaction_state.current_tool == Tool::Wire {
        app.snap_wire_point(app.active_render_snapshot(), world_x, world_y)
    } else {
        app.snap_to_grid(world_x, world_y)
    };
    // A click places where it lands: a position typed in the Tab form
    // is not carried over to the object after it (#2532).
    app.clear_typed_position();
    app.click_with_tool((wx, wy), (world_x, world_y), wire_point)
}

fn click_with_tool(
    app: &mut Signex,
    (wx, wy): (f64, f64),
    (world_x, world_y): (f64, f64),
    wire_point: WirePoint,
) -> Task<Message> {
    // A part on the cursor: the click places it, whatever tool is shown.
    if app.interaction_state.placement.is_some() {
        return app.handle_placement_click(wx, wy);
    }

    app.end_wire_of_another_canvas();
    match app.interaction_state.current_tool {
        Tool::Wire => {
            let pt = signex_types::schematic::Point::new(wx, wy);
            if !app.interaction_state.wire_drawing {
                app.start_wire_drawing(pt);
            } else if let Some(&start) = app.interaction_state.wire_points.last() {
                let (end_pt, placed) =
                    app.place_wire_at(start, pt, app.interaction_state.corner_rule);
                // A point that placed nothing keeps the start.
                if placed && wire_point == WirePoint::EndsWire {
                    app.end_wire_drawing();
                } else {
                    app.continue_wire_drawing(end_pt);
                }
            }
        }
        Tool::Bus => {
            let pt = signex_types::schematic::Point::new(wx, wy);
            if !app.interaction_state.wire_drawing {
                app.start_wire_drawing(pt);
            } else if let Some(&start) = app.interaction_state.wire_points.last() {
                let (end_pt, _) = app.place_bus_at(start, pt, app.interaction_state.corner_rule);
                app.continue_wire_drawing(end_pt);
            }
        }
        // #1280: a harness wire is drawn like a bus.
        Tool::HarnessWire => {
            let pt = signex_types::schematic::Point::new(wx, wy);
            if !app.interaction_state.wire_drawing {
                app.start_wire_drawing(pt);
            } else if let Some(&start) = app.interaction_state.wire_points.last() {
                let (end_pt, _) =
                    app.place_harness_wire_at(start, pt, app.interaction_state.corner_rule);
                app.continue_wire_drawing(end_pt);
            }
        }
        Tool::HarnessConnector => {
            app.harness_connector_click(signex_types::schematic::Point::new(wx, wy));
        }
        Tool::HarnessEntry => {
            app.harness_entry_click(signex_types::schematic::Point::new(wx, wy));
        }
        Tool::Component if app.interaction_state.pending_power.is_some() => {
            if let Some((net_name, lib_id)) = app.interaction_state.pending_power.clone() {
                app.place_power_from_form(
                    signex_types::schematic::Point::new(wx, wy),
                    &net_name,
                    &lib_id,
                );
            }
        }
        Tool::NoConnect => {
            app.place_no_connect_at(signex_types::schematic::Point::new(wx, wy));
        }
        Tool::Junction => {
            app.place_junction_at(signex_types::schematic::Point::new(wx, wy));
        }
        Tool::NoErcDirective => {
            app.place_no_erc_directive_at(signex_types::schematic::Point::new(wx, wy));
        }
        Tool::BusEntry => {
            let size = app.interaction_state.bus_entry_size;
            app.place_bus_entry_at(signex_types::schematic::Point::new(wx, wy), size);
        }
        tool @ (Tool::Line | Tool::Rectangle | Tool::Circle | Tool::Arc | Tool::Polyline) => {
            let p = signex_types::schematic::Point::new(wx, wy);
            app.shape_tool_point(tool, p, ClickKind::Click);
        }
        // #1267 / #1300: the Bezier, curve and dimension tools take one
        // point per click; the Table tool places on its first.
        tool @ (Tool::Bezier
        | Tool::Ellipse
        | Tool::EllipticalArc
        | Tool::RoundRectangle
        | Tool::LinearDimension
        | Tool::AlignedDimension
        | Tool::Table) => {
            app.annotation_tool_point(tool, signex_types::schematic::Point::new(wx, wy));
        }
        Tool::Sheet => return app.place_sheet_click(wx, wy),
        Tool::DeviceSheet => app.place_device_sheet_click(wx, wy),
        Tool::SheetEntry => app.place_sheet_entry_click(wx, wy),
        Tool::Measure => app.measure_click(wx, wy),
        Tool::SheetKeepout => app.keepout_tool_click(wx, wy),
        Tool::BreakWire => app.break_wire_click(wx, wy),
        tool @ (Tool::Blanket | Tool::CompileMask) => {
            let p = signex_types::schematic::Point::new(wx, wy);
            app.directive_region_point(tool, p, ClickKind::Click);
        }
        Tool::DiffPair => app.diff_pair_click(signex_types::schematic::Point::new(wx, wy)),
        Tool::NetParameters => {
            app.net_parameters_click(signex_types::schematic::Point::new(wx, wy));
        }
        Tool::Text => {
            let note_text = app
                .document_view
                .panel_ctx
                .pre_placement
                .as_ref()
                .map(|pp| pp.label_text.clone())
                .unwrap_or_else(|| "Text".to_string());
            let note = app.text_note_from_form(
                signex_types::schematic::Point::new(wx, wy),
                note_text.clone(),
            );
            if app.place_text_note(note) {
                app.text_note_placed(&note_text);
            }
            app.interaction_state.current_tool = Tool::Select;
        }
        Tool::Label => {
            let spec = app.label_spec_from_form();
            let placed_text = spec.text.clone();
            if app.place_label_at(signex_types::schematic::Point::new(wx, wy), spec) {
                app.label_placed(&placed_text);
            }
        }
        _ => {
            return app.handle_selection_request(selection_request::SelectionRequest::HitAt {
                world_x,
                world_y,
            });
        }
    }
    Task::none()
}

fn end_wire_of_another_canvas(app: &mut Signex) {
    let state = &mut app.interaction_state;
    if !state.wire_drawing || state.wire_window == state.acting_window {
        return;
    }
    // Main's own slot is out of reach while a window acts: `run_in_window`
    // clears it when it swaps back.
    if let Some(slot) = state.wire_window.and_then(|id| state.canvases.get_mut(&id)) {
        slot.wire_preview.clear();
        slot.drawing_mode = false;
    }
    state.wire_drawing = false;
    state.wire_points.clear();
}

fn start_wire_drawing(app: &mut Signex, pt: signex_types::schematic::Point) {
    app.interaction_state.wire_drawing = true;
    app.interaction_state.wire_window = app.interaction_state.acting_window;
    app.interaction_state.wire_points.clear();
    app.interaction_state.wire_points.push(pt);
    app.interaction_state.wire_start_style = app.wire_style_at(pt);
    let canvas = app.interaction_state.active_canvas_mut();
    canvas.wire_preview = vec![pt];
    canvas.drawing_mode = true;
    canvas.tool_preview = None;
}

fn continue_wire_drawing(app: &mut Signex, end_pt: signex_types::schematic::Point) {
    app.interaction_state.wire_points = vec![end_pt];
    app.interaction_state.active_canvas_mut().wire_preview = vec![end_pt];
}

fn end_wire_drawing(app: &mut Signex) {
    let state = &mut app.interaction_state;
    state.wire_drawing = false;
    state.wire_points.clear();
    let canvas = state.active_canvas_mut();
    canvas.wire_preview.clear();
    canvas.drawing_mode = false;
}
