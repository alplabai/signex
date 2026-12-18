//! Footprint-editor silkscreen graphic handlers — the methods behind
//! the `FpEditor*` dock-panel messages that edit the selected
//! silk-front graphic (Line endpoints, Text position / size / content,
//! stroke width, filled toggle, delete) on the active `.snxfpt`
//! editor. Owns the `SilkLineEndpoint` / `SilkTextField` selector enums
//! the endpoint / field setters take. The dispatcher in `mod.rs` routes
//! these panel messages here.
//!
//! An entry baked from the sketch is refused here (#1718): the next bake
//! would undo the edit, so it is edited in Sketch mode.

use super::super::*;

/// v0.21 — Silk Line endpoint to mutate.
#[derive(Debug, Clone, Copy)]
pub(crate) enum SilkLineEndpoint {
    FromX,
    FromY,
    ToX,
    ToY,
}

/// v0.21 — Silk Text field to mutate.
#[derive(Debug, Clone, Copy)]
pub(crate) enum SilkTextField {
    PositionX,
    PositionY,
    Size,
}

/// The selected top-silk entry Pads mode may edit. Settles an owed drag
/// solve first, since its bake can move the entry; refuses, with a
/// Messages line, an entry the sketch baked.
fn editable_selected_silk(editor: &mut crate::app::FootprintDocument) -> Option<usize> {
    use crate::library::editor::footprint::state::silk_selection::{
        is_sketch_owned_silk, report_sketch_owned_silk,
    };
    editor.settle_pending_solve();
    let idx = editor.gui.state.selected_silk_f?;
    if is_sketch_owned_silk(editor.primitive(), idx) {
        report_sketch_owned_silk(idx);
        return None;
    }
    Some(idx)
}

/// Coalescing target for a silk field edit: the graphic index plus
/// which of its fields, so two fields of one graphic do not merge.
fn silk_key(idx: usize, field: usize) -> u128 {
    ((idx as u128) << 8) | field as u128
}

impl Signex {
    pub(crate) fn fp_editor_set_silk_line_endpoint(
        &mut self,
        endpoint: SilkLineEndpoint,
        value: String,
    ) -> bool {
        fp_editor_set_silk_line_endpoint(self, endpoint, value)
    }

    pub(crate) fn fp_editor_set_silk_text_field(
        &mut self,
        field: SilkTextField,
        value: String,
    ) -> bool {
        fp_editor_set_silk_text_field(self, field, value)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_set_silk_stroke_width(
        &mut self,
        v: &str,
    ) -> bool {
        handle_fp_editor_set_silk_stroke_width(self, v)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_toggle_silk_filled(
        &mut self,
        on: &bool,
    ) -> bool {
        handle_fp_editor_toggle_silk_filled(self, on)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_set_silk_text(
        &mut self,
        value: &str,
    ) -> bool {
        handle_fp_editor_set_silk_text(self, value)
    }

    pub(in crate::app::handlers::dock::sch_library) fn handle_fp_editor_delete_selected_silk(
        &mut self,
    ) -> bool {
        handle_fp_editor_delete_selected_silk(self)
    }
}

fn fp_editor_set_silk_line_endpoint(
    app: &mut Signex,
    endpoint: SilkLineEndpoint,
    value: String,
) -> bool {
    let parsed = crate::numeric_field::parse_field_f64(&value);
    if let Some(parsed) = parsed
        && let Some(editor) = app.active_footprint_editor_mut()
        && let Some(idx) = editable_selected_silk(editor)
    {
        let key = Some(("silk_line_endpoint", silk_key(idx, endpoint as usize)));
        editor.record_edit(key, |editor| {
            if let Some(g) = editor.primitive_mut().silk_f.get_mut(idx)
                && let signex_library::primitive::footprint::FpGraphicKind::Line { from, to } =
                    &mut g.kind
            {
                match endpoint {
                    SilkLineEndpoint::FromX => from[0] = parsed,
                    SilkLineEndpoint::FromY => from[1] = parsed,
                    SilkLineEndpoint::ToX => to[0] = parsed,
                    SilkLineEndpoint::ToY => to[1] = parsed,
                }
                editor.mark_dirty();
                editor.gui.canvas_cache.clear();
                return true;
            }
            false
        });
    }
    app.refresh_panel_ctx();
    true
}

fn fp_editor_set_silk_text_field(app: &mut Signex, field: SilkTextField, value: String) -> bool {
    let parsed = crate::numeric_field::parse_field_f64(&value);
    if let Some(parsed) = parsed
        && let Some(editor) = app.active_footprint_editor_mut()
        && let Some(idx) = editable_selected_silk(editor)
    {
        let key = Some(("silk_text_field", silk_key(idx, field as usize)));
        editor.record_edit(key, |editor| {
            if let Some(g) = editor.primitive_mut().silk_f.get_mut(idx)
                && let signex_library::primitive::footprint::FpGraphicKind::Text {
                    position,
                    size,
                    ..
                } = &mut g.kind
            {
                match field {
                    SilkTextField::PositionX => position[0] = parsed,
                    SilkTextField::PositionY => position[1] = parsed,
                    SilkTextField::Size => {
                        if parsed > 0.0 {
                            *size = parsed;
                        }
                    }
                }
                editor.mark_dirty();
                editor.gui.canvas_cache.clear();
                return true;
            }
            false
        });
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_set_silk_stroke_width(app: &mut Signex, v: &str) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut() {
        let parsed = crate::numeric_field::parse_field_f64(v);
        if let Some(idx) = editable_selected_silk(editor)
            && let Some(w) = parsed
            && w >= 0.0
        {
            editor.record_edit(Some(("silk_stroke_width", idx as u128)), |editor| {
                let Some(g) = editor.primitive_mut().silk_f.get_mut(idx) else {
                    return false;
                };
                g.stroke_width = w;
                editor.mark_dirty();
                editor.gui.canvas_cache.clear();
                true
            });
        }
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_toggle_silk_filled(app: &mut Signex, on: &bool) -> bool {
    if let Some(editor) = app.active_footprint_editor_mut()
        && let Some(idx) = editable_selected_silk(editor)
    {
        editor.record_edit(None, |editor| {
            let Some(g) = editor.primitive_mut().silk_f.get_mut(idx) else {
                return false;
            };
            g.filled = *on;
            editor.mark_dirty();
            editor.gui.canvas_cache.clear();
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_set_silk_text(app: &mut Signex, value: &str) -> bool {
    // v0.18.24 — edit the selected silk-front graphic's
    // Text content. No-op when the selection isn't a
    // Text or no silk graphic is selected.
    let value = value.to_string();
    if let Some(editor) = app.active_footprint_editor_mut()
        && let Some(idx) = editable_selected_silk(editor)
    {
        editor.record_edit(Some(("silk_text", idx as u128)), |editor| {
            use signex_library::primitive::footprint::FpGraphicKind;
            let Some(g) = editor.primitive_mut().silk_f.get_mut(idx) else {
                return false;
            };
            let FpGraphicKind::Text { content, .. } = &mut g.kind else {
                return false;
            };
            *content = value;
            editor.mark_dirty();
            editor.gui.canvas_cache.clear();
            true
        });
    }
    app.refresh_panel_ctx();
    true
}

fn handle_fp_editor_delete_selected_silk(app: &mut Signex) -> bool {
    // v0.18.24 — delete the currently-selected silk-front
    // graphic and clear the selection.
    if let Some(editor) = app.active_footprint_editor_mut()
        && let Some(idx) = editable_selected_silk(editor)
    {
        editor.record_edit(None, |editor| {
            let removed = editor.with_parts(|state, _, primitive| {
                if idx < primitive.silk_f.len() {
                    primitive.silk_f.remove(idx);
                    // HI-25: keep the selection cursor consistent
                    // with the new vec length / shifted indices.
                    state.selected_silk_f =
                        crate::library::editor::footprint::state::adjust_selection_after_remove(
                            state.selected_silk_f,
                            idx,
                        );
                    true
                } else {
                    state.selected_silk_f = None;
                    false
                }
            });
            editor.mark_dirty();
            editor.gui.canvas_cache.clear();
            removed
        });
    }
    app.refresh_panel_ctx();
    true
}
