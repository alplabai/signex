//! Footprint-editor sketch-entity interaction handlers — the methods
//! behind the `FpEditor*` dock-panel messages that jump between Pads
//! and Sketch modes, select / hover sketch entities from the
//! Properties "Conflicts" list, and forward parametric-handle /
//! parameter-row / corner-radius edits to the sketch dispatcher on
//! the active `.snxfpt` editor. The dispatcher in `mod.rs` routes
//! these panel messages here.
//!
//! Pure code motion out of the former `sch_library.rs` god-file
//! (ADR-0001 #163); zero behaviour change.

use iced::Task;

use super::super::*;

impl Signex {
    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_edit_pad_in_sketch(
        &mut self,
        pad_idx: &usize,
    ) -> bool {
        handle_fp_editor_edit_pad_in_sketch(self, pad_idx)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_edit_pad_shape_param(
        &mut self,
        pad_idx: &usize,
        key: &str,
        value: &str,
    ) -> Task<Message> {
        handle_fp_editor_edit_pad_shape_param(self, pad_idx, key, value)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_unlink_corner_radius(
        &mut self,
        arc_entity_id: &signex_sketch::id::SketchEntityId,
    ) -> Task<Message> {
        handle_fp_editor_unlink_corner_radius(self, arc_entity_id)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_edit_sketch_pad_in_pads(
        &mut self,
        id: &signex_sketch::id::SketchEntityId,
    ) -> bool {
        handle_fp_editor_edit_sketch_pad_in_pads(self, id)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_select_sketch_entity(
        &mut self,
        id: &signex_sketch::id::SketchEntityId,
    ) -> bool {
        handle_fp_editor_select_sketch_entity(self, id)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_hover_over_constraint(
        &mut self,
        constraint: &Option<signex_sketch::id::ConstraintId>,
    ) -> bool {
        handle_fp_editor_hover_over_constraint(self, constraint)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_edit_parameter(
        &mut self,
        name: &str,
        expr: &str,
    ) -> Task<Message> {
        handle_fp_editor_edit_parameter(self, name, expr)
    }
}

fn handle_fp_editor_edit_pad_in_sketch(app: &mut Signex, pad_idx: &usize) -> bool {
    // mockup row 192, item D5 — the driving entity is selected and focused: the canvas
    // highlights its profile and offers Back to pad.
    if let Some(editor) = app.active_footprint_editor_mut() {
        let sketch = editor.primitive().sketch.clone();
        editor
            .gui
            .state
            .edit_pad_in_sketch(&editor.draft.content, *pad_idx, sketch.as_ref());
        editor.gui.canvas_cache.clear();
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_edit_pad_shape_param(
    app: &mut Signex,
    pad_idx: &usize,
    key: &str,
    value: &str,
) -> Task<Message> {
    let mut follow = Task::none();
    // v0.24 Phase 3 (Track A2) — Properties-panel
    // parametric-handle edit. Resolve the bound sketch
    // parameter via `pad.shape_params[key]`, then forward
    // to `FootprintSketchEditParameter` which upserts the
    // expression and triggers a solve+rebake. Undo
    // snapshot is captured at the dispatcher level via
    // `mutates_footprint_state` (defaults to true for any
    // unrecognised FootprintEditorMsg variant — verified
    // for `FootprintSketchEditParameter` already).
    let parameter_name = app.active_footprint_editor_mut().and_then(|editor| {
        editor
            .draft
            .content
            .pads
            .get(*pad_idx)
            .and_then(|pad| pad.shape_params.get(key).cloned())
    });
    if let Some(name) = parameter_name {
        if let Some(path) = app.active_footprint_editor().map(|e| e.path.clone()) {
            follow = app.update(Message::Library(
                crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
                    path,
                    msg: crate::library::messages::PrimitiveEdit::Footprint(
                        crate::library::messages::FootprintEditorMsg::SketchEditParameter {
                            name,
                            expr: value.to_string(),
                        },
                    ),
                },
            ));
            app.refresh_panel_ctx();
        }
    } else {
        tracing::warn!(
            target: "signex::v024",
            "FpEditorEditPadShapeParam: pad {pad_idx} has no shape_params[{key}] \
             binding; ignoring edit"
        );
    }
    follow
}

fn handle_fp_editor_unlink_corner_radius(
    app: &mut Signex,
    arc_entity_id: &signex_sketch::id::SketchEntityId,
) -> Task<Message> {
    let mut follow = Task::none();
    // v0.24 Phase 3 (Track A3) — forward to the
    // `FootprintEditorMsg::SketchUnlinkCornerRadius`.
    // The dispatcher walks pads for the matching arc,
    // mints the per-corner parameter, and triggers a
    // solve+rebake. Undo snapshot captured at dispatcher
    // level via mutates_footprint_state.
    // The footprint tab in view, or a board's sketch editor (#2234).
    if let Some(path) = app.active_footprint_editor().map(|e| e.path.clone()) {
        follow = app.update(Message::Library(
            crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
                path,
                msg: crate::library::messages::PrimitiveEdit::Footprint(
                    crate::library::messages::FootprintEditorMsg::SketchUnlinkCornerRadius {
                        arc_entity_id: *arc_entity_id,
                    },
                ),
            },
        ));
        app.refresh_panel_ctx();
    }
    follow
}

fn handle_fp_editor_edit_sketch_pad_in_pads(
    app: &mut Signex,
    id: &signex_sketch::id::SketchEntityId,
) -> bool {
    // v0.22 Phase D6 — mirror of FpEditorEditPadInSketch:
    // resolve the EditorPad whose `sketch_entity_id` ==
    // `id`, switch to Pads mode, and select that pad. The canvas
    // link (mockup row 192) takes the same path.
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.return_to_pad(&editor.draft.content, *id);
        editor.gui.canvas_cache.clear();
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_select_sketch_entity(
    app: &mut Signex,
    id: &signex_sketch::id::SketchEntityId,
) -> bool {
    // v0.22 Phase E3+E4 — Properties-panel "Conflicts"
    // row click → set the sketch entity as the primary
    // selection so the canvas re-renders with that
    // entity's constraint icons highlighted in red.
    if let Some(editor) = app.active_footprint_editor_mut() {
        editor.gui.state.selected_sketch = Some(*id);
        editor.gui.state.selected_sketch_secondary = None;
        editor.gui.canvas_cache.clear();
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_hover_over_constraint(
    app: &mut Signex,
    constraint: &Option<signex_sketch::id::ConstraintId>,
) -> bool {
    // v0.23 — per-row precision. `Some(id)` isolates a
    // single constraint at full red while every other
    // glyph (including other over-constraints) dims.
    // `None` clears back to the default rendering.
    if let Some(editor) = app.active_footprint_editor_mut()
        && editor.gui.state.conflicts_row_hovered != *constraint
    {
        editor.gui.state.conflicts_row_hovered = *constraint;
        editor.gui.canvas_cache.clear();
    }
    true
}

fn handle_fp_editor_edit_parameter(app: &mut Signex, name: &str, expr: &str) -> Task<Message> {
    let mut follow = Task::none();
    // v0.16.2 — Properties-panel parameter row edit.
    // Forwards to `FootprintSketchEditParameter` which
    // upserts the parameter and triggers a solve+bake.
    // The footprint tab in view, or a board's sketch editor (#2234).
    if let Some(path) = app.active_footprint_editor().map(|e| e.path.clone()) {
        follow = app.update(Message::Library(
            crate::library::messages::LibraryMessage::PrimitiveEditorEvent {
                path,
                msg: crate::library::messages::PrimitiveEdit::Footprint(
                    crate::library::messages::FootprintEditorMsg::SketchEditParameter {
                        name: name.to_string(),
                        expr: expr.to_string(),
                    },
                ),
            },
        ));
        app.refresh_panel_ctx();
    }
    follow
}
