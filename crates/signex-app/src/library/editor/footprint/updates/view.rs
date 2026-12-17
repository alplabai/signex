//! Footprint editor — view update logic.
//!
//! Split out of `apply_footprint_primitive_edit` per ADR-0001 D1/D2.
//! `apply` is a thin router; each `FootprintEditorMsg` variant delegates
//! to one named per-action fn below (object→action, ADR-0001 D2).

use super::align_pads;
use crate::library::editor::footprint::layers::FpLayer;
use crate::library::editor::footprint::pad_to_sketch;
use crate::library::editor::footprint::state::FootprintContent;
use crate::library::messages::FootprintEditorMsg;

pub(super) fn apply(editor: &mut crate::app::FootprintDocument, msg: FootprintEditorMsg) {
    match msg {
        FootprintEditorMsg::ToggleLayer(name) => toggle_layer(editor, name),
        FootprintEditorMsg::LayersShowAllClicked => set_layers(editor, LayerPreset::All),
        FootprintEditorMsg::LayersTopSideOnlyClicked => {
            set_layers(editor, LayerPreset::TopSideOnly)
        }
        FootprintEditorMsg::ToggleAutoFit => toggle_auto_fit(editor),
        FootprintEditorMsg::SetMode(mode) => set_mode(editor, mode),
        FootprintEditorMsg::TogglePlacementPause => toggle_placement_pause(editor),
        FootprintEditorMsg::FitConsumed {
            px_per_mm,
            offset_px,
        } => {
            fit_consumed(editor, px_per_mm);
            editor.gui.state.view_offset_px = offset_px;
        }
        FootprintEditorMsg::ZoomPillStepped { factor } => {
            editor.gui.state.zoom_request.step(factor)
        }
        FootprintEditorMsg::ZoomPillFitClicked => {
            editor.gui.state.fit_pending = true;
            editor.gui.state.sketch_overlay.frame_mm = None;
        }
        // v0.26-E — clipboard ops intercepted at the call site
        // (apply_footprint_clipboard_op needs split-borrow with
        // document_view.pad_clipboard). The match arm here is
        // unreachable in practice but required for exhaustiveness.
        FootprintEditorMsg::CopyPad | FootprintEditorMsg::CutPad | FootprintEditorMsg::PastePad => {
        }
        FootprintEditorMsg::SetPadsTool(tool) => set_pads_tool(editor, tool),
        FootprintEditorMsg::ToolEscape => tool_escape(editor),
        FootprintEditorMsg::AlignPads(op) => align_pads_action(editor, op),
        FootprintEditorMsg::SetName(new_name) => set_name(editor, new_name),
        FootprintEditorMsg::RecomputeCourtyardOutline => recompute_courtyard_outline(editor),
        _ => unreachable!("non-view variant routed to view::apply"),
    }
}

fn toggle_layer(editor: &mut crate::app::FootprintDocument, name: String) {
    if let Some(layer) = FpLayer::from_standard_name(&name) {
        editor.gui.state.layer_visibility.toggle(layer);
        editor.gui.canvas_cache.clear();
    } else if super::layer_graphics::toggle_layer(editor, &name) {
        // A board layer id of the graphics on other layers (#3133).
        editor.gui.canvas_cache.clear();
    }
}

enum LayerPreset {
    All,
    TopSideOnly,
}

fn set_layers(editor: &mut crate::app::FootprintDocument, preset: LayerPreset) {
    match preset {
        LayerPreset::All => editor.gui.state.layer_visibility.show_all(),
        LayerPreset::TopSideOnly => editor.gui.state.layer_visibility.show_top_side_only(),
    }
    let top_side_only = matches!(preset, LayerPreset::TopSideOnly);
    super::layer_graphics::apply_preset(editor, top_side_only);
    editor.gui.canvas_cache.clear();
}

fn toggle_auto_fit(editor: &mut crate::app::FootprintDocument) {
    editor.draft.content.toggle_auto_fit();
    editor.with_parts(|_, content, primitive| {
        FootprintContent::sync_pads_to_primitive(content, primitive);
    });
    editor.gui.canvas_cache.clear();
}

fn set_mode(
    editor: &mut crate::app::FootprintDocument,
    mode: crate::library::editor::footprint::state::EditorMode,
) {
    use crate::library::editor::footprint::sketch_dispatch::apply_sketch_edit_with_warnings;
    use crate::library::editor::footprint::sketch_mode::{SketchEdit, exit};
    use crate::library::editor::footprint::state::EditorMode;
    let before = editor.begin_edit();
    // v0.14.2 — bidirectional sketch ↔ pads foundation.
    // When the user enters Sketch mode for the first time on
    // a footprint that has literal pads but no sketch
    // entities yet, mint a Point + PadAttr for every pad so
    // they're visible / editable in Sketch mode. The bake
    // immediately re-emits identical pads, so the round-trip
    // is identity-preserving.
    let entering_sketch = editor.gui.state.mode != EditorMode::Sketch && mode == EditorMode::Sketch;
    // Nothing to re-solve on the way out of an unedited sketch: a solve
    // could only move the footprint away from what sketch mode found.
    let leaving_unedited = editor.gui.state.mode == EditorMode::Sketch
        && mode != EditorMode::Sketch
        && exit::is_unedited(editor);
    if entering_sketch {
        use crate::library::editor::footprint::pad_to_sketch;
        let _ = editor.with_parts(|_, content, primitive| {
            pad_to_sketch::auto_mint_for_literal_pads(&mut content.pads, primitive)
        });
    }
    reset_mode_ui(editor);
    // The 3D toggle returns to the mode 3D was entered from (mockup row 187).
    if mode == EditorMode::View3d && editor.gui.state.mode != EditorMode::View3d {
        editor.gui.state.mode_before_3d = editor.gui.state.mode;
    }
    editor.gui.state.mode = mode;
    // Run the dispatcher so the sketch is initialised + solved
    // on first switch into Sketch mode (or no-op otherwise).
    if !leaving_unedited {
        editor.with_parts(|state, content, primitive| {
            apply_sketch_edit_with_warnings(state, content, primitive, SketchEdit::SetMode(mode));
        });
    }
    // The exit set's Discard changes restores the footprint as sketch
    // mode found it, after the first solve (#2518).
    if entering_sketch {
        exit::begin(editor);
    } else if mode != EditorMode::Sketch {
        editor.gui.state.sketch_exit = Default::default();
    }
    editor.gui.canvas_cache.clear();
    // A mode change is an edit only when it changed the footprint (a first
    // entry mints and bakes); mockup row 187.
    if !editor.is_unchanged_since(&before) {
        editor.mark_dirty();
    }
}

/// Close what belongs to the mode being left.
fn reset_mode_ui(editor: &mut crate::app::FootprintDocument) {
    // v0.15 — reset tool state on every mode change so a
    // stale Place Pad / Place Point selection from a prior
    // session in this tab doesn't carry over and cause
    // accidental entity placement on the first click.
    editor.gui.state.pads_tool = crate::library::editor::footprint::state::PadsTool::Select;
    editor.gui.state.active_tool = crate::library::editor::footprint::state::SketchTool::Select;
    editor.gui.state.tool_pending = crate::library::editor::footprint::state::ToolPending::Idle;
    // Same reason, for the open dropdown: Sketch ▸ Create and
    // Sketch ▸ Modify only have a trigger button while the bar
    // is in Sketch mode, so a mode change with one of them open
    // would strand the panel over a button that no longer
    // exists. (Mouse-driven mode changes can't reach here with
    // a menu open — the dropdown's backstop eats the click —
    // but a keyboard shortcut can.)
    editor.gui.state.active_bar_menu = None;
    // mockup row 192 — a mode change ends the Edit in Sketch focus.
    editor.gui.state.pad_link = None;
    // mockup row 220 — the Renumber Pads tool belongs to Pads mode.
    editor.gui.state.renumber = None;
    // and closes the sketch canvas overlays, so a hidden value edit
    // cannot keep the keyboard in another mode.
    editor.gui.state.sketch_overlay = Default::default();
    // The Guides +'s menu and the guide it armed end with the mode (#2727).
    editor.gui.state.guide_add.cancel();
}

fn toggle_placement_pause(editor: &mut crate::app::FootprintDocument) {
    editor.gui.state.placement_paused = !editor.gui.state.placement_paused;
    editor.gui.canvas_cache.clear();
}

fn fit_consumed(editor: &mut crate::app::FootprintDocument, px_per_mm: f32) {
    editor.gui.state.fit_pending = false;
    editor.gui.state.sketch_overlay.frame_mm = None;
    editor.gui.state.view_px_per_mm = px_per_mm;
}

fn set_pads_tool(
    editor: &mut crate::app::FootprintDocument,
    tool: crate::library::editor::footprint::state::PadsTool,
) {
    editor.gui.state.pads_tool = tool;
    // Picking another tool ends the Renumber Pads tool (mockup row 220).
    editor.gui.state.renumber = None;
    // and drops a guide armed from the Guides +, as on the board (#2727).
    editor.gui.state.guide_add.cancel();
    // v0.18.15.1 — leaving the PlaceTrack tool clears the
    // in-flight gesture so re-entering doesn't start
    // mid-segment from a stale anchor.
    if !matches!(
        tool,
        crate::library::editor::footprint::state::PadsTool::PlaceTrack
    ) {
        editor.gui.state.track_first = None;
    }
    // v0.18.15.3 — same cleanup for Place Arc.
    if !matches!(
        tool,
        crate::library::editor::footprint::state::PadsTool::PlaceArc
    ) {
        editor.gui.state.place_arc_pending =
            crate::library::editor::footprint::state::PlaceArcPending::Idle;
    }
    // v0.18.15.4/v0.18.17 — leaving Place Polygon /
    // Place Region commits the in-flight vertex stash if
    // it has ≥ 3 vertices, then clears. The `filled` flag
    // follows the OUTGOING tool (we just set
    // editor.gui.state.pads_tool = tool above; check the
    // OLD tool's identity by recording before the swap is
    // unnecessary because PadsTool::PlaceRegion is the
    // only tool that flips filled).
    let was_polygon_or_region = !editor.gui.state.place_polygon_vertices.is_empty();
    if was_polygon_or_region
        && !matches!(
            tool,
            crate::library::editor::footprint::state::PadsTool::PlacePolygon
                | crate::library::editor::footprint::state::PadsTool::PlaceRegion
        )
    {
        let verts = std::mem::take(&mut editor.gui.state.place_polygon_vertices);
        if verts.len() >= 3 {
            // The dispatcher arm uses
            // `editor.gui.state.pads_tool` (now equal to the
            // NEW tool), so `filled` would be wrong. We
            // can't distinguish whether the user was on
            // PlacePolygon vs PlaceRegion now — fall back
            // to `filled: false` and let the user re-fire
            // PlaceRegion if they wanted fill. Future:
            // store filled-ness on the in-flight stash
            // alongside vertices.
            let vertices: Vec<[f64; 2]> = verts.iter().map(|(x, y)| [*x, *y]).collect();
            let polygon = signex_library::primitive::footprint::FpGraphic {
                kind: signex_library::primitive::footprint::FpGraphicKind::Polygon { vertices },
                stroke_width: 0.15,
                filled: false,
                sketch_entity: None,
            };
            if super::draw_layer::place(editor, polygon) {
                editor.mark_dirty();
            }
        }
    }
    // v0.14 — close any open active-bar dropdown after a tool
    // pick. The Place dropdown's Move / Drag / Move-Selection
    // rows route through here (footprint pad-move is drag-under-
    // Select); the dropdown widget leaves menu-closing to the
    // owner. Harmless for the top-level Pads-bar tool buttons —
    // no menu is open when those fire.
    editor.gui.state.active_bar_menu = None;
    editor.gui.canvas_cache.clear();
}

fn tool_escape(editor: &mut crate::app::FootprintDocument) {
    // Esc unwinds the deepest thing first — the same ladder
    // `bootstrap::subscription` walks for modals, and what the
    // symbol editor already does. With the right-click menu
    // open, Esc dismisses it and stops there; falling through
    // would ALSO drop the pad selection the menu was opened to
    // act on, so the user loses their selection just for
    // backing out of a menu. Until now the footprint editor had
    // no Esc path for its context menu at all — the only way
    // out was a click somewhere harmless.
    if editor.gui.state.context_menu.is_some() {
        editor.gui.state.context_menu = None;
        editor.gui.canvas_cache.clear();
        return;
    }
    // Esc finishes the Renumber Pads tool (mockup row 220); the selection and
    // the numbers stay.
    if editor.gui.state.renumber.is_some() {
        super::renumber::end(editor);
        return;
    }
    // The Guides +'s menu, then the guide it armed, adding nothing (#2727).
    if editor.gui.state.guide_add.cancel() {
        return;
    }
    // A centre pick from the Pattern form (Re-pick, or the switch to
    // Polar, #2596) is cancelled before the selected pattern closes, so
    // the form it came from stays up and the pattern stays as it was.
    if matches!(
        editor.gui.state.tool_pending,
        crate::library::editor::footprint::state::ToolPending::RepickPolarCenter { .. }
    ) {
        editor.gui.state.tool_pending = crate::library::editor::footprint::state::ToolPending::Idle;
        editor.gui.canvas_cache.clear();
        return;
    }
    // The sketch canvas's constraint menu, value edit, then selected
    // pattern close next, one per Esc (mockup row 188).
    if editor.gui.state.sketch_overlay.close_innermost() {
        editor.gui.canvas_cache.clear();
        return;
    }
    // The parameters table (mockup row 189): its prompt, rename or row menu first,
    // then the table itself; the tool and selection stay. It shows in
    // Sketch mode only.
    if editor.gui.state.mode == crate::library::editor::footprint::state::EditorMode::Sketch
        && crate::library::editor::footprint::parameters_table::update::escape(
            &mut editor.gui.state.parameters_table,
        )
    {
        return;
    }
    // v0.15 — global Esc tool cancel. Resets both Pads and
    // Sketch tool state, mode-agnostic.
    editor.gui.state.pads_tool = crate::library::editor::footprint::state::PadsTool::Select;
    editor.gui.state.active_tool = crate::library::editor::footprint::state::SketchTool::Select;
    editor.gui.state.tool_pending = crate::library::editor::footprint::state::ToolPending::Idle;
    // v0.18.15.1 — Esc also bails out of an in-flight
    // Place Track 2-click gesture.
    editor.gui.state.track_first = None;
    // v0.18.15.3 — and Place Arc.
    editor.gui.state.place_arc_pending =
        crate::library::editor::footprint::state::PlaceArcPending::Idle;
    // v0.18.15.4 — Esc drops the in-flight Polygon stash
    // (no commit; matches Altium's Esc-cancels-tool
    // semantic).
    editor.gui.state.place_polygon_vertices.clear();
    // v0.13 — Esc also dismisses any open active-bar dropdown.
    editor.gui.state.active_bar_menu = None;
    // v0.20 — Esc clears the selected pad / silk graphic too,
    // matching the schematic canvas + Altium PCB Library
    // editor. Without this, Esc only reset the tool but the
    // pad selection persisted, leaving the user staring at
    // pad properties they no longer wanted to edit.
    editor.gui.state.selected_pad = None;
    editor.gui.state.selected_silk_f = None;
    editor.gui.state.placement_paused = false;
    editor.gui.canvas_cache.clear();
}

fn align_pads_action(
    editor: &mut crate::app::FootprintDocument,
    op: crate::library::editor::footprint::state::AlignOp,
) {
    // v0.14 — active-bar Align/Distribute/Spacing. Operates on
    // the combined selection (`selected_pad` + the ctrl-click
    // extras). Mirrors every moved pad into the backing sketch
    // and pushes one history snapshot, exactly like the
    // group-drag path in `FootprintMovePad`.
    use crate::library::editor::footprint::state::AlignOp;

    // Collect + dedup the selection indices up front so we can
    // bail before touching history if there isn't enough to act
    // on. Align ops need ≥2 pads; distribute needs ≥3.
    let indices = editor.gui.state.selected_pad_indices(&editor.draft.content);

    let min_needed = match op {
        AlignOp::DistributeH | AlignOp::DistributeV => 3,
        _ => 2,
    };
    // Only act when the selection is large enough — align needs
    // ≥2 pads, distribute ≥3. Smaller selections fall through as
    // a clean no-op (menu still dismisses below).
    if indices.len() >= min_needed {
        editor.push_history();
        editor.with_parts(|state, content, primitive| {
            // Spacing step: reuse the active grid step so the
            // expand/contract increment matches what the user
            // already snaps to (no hardcoded magic size).
            let step = state.snap_options.grid_step_mm.max(0.001);
            align_pads(content, &indices, op, step);
            // Mirror every selected pad's (possibly) new centre
            // into the sketch, then re-sync the literal `Pad`
            // list.
            let mut moved: Vec<crate::library::editor::footprint::state::EditorPad> =
                Vec::with_capacity(indices.len());
            for &i in &indices {
                if let Some(pad) = content.pads.get(i) {
                    moved.push(pad.clone());
                }
            }
            for snapshot in &moved {
                pad_to_sketch::mirror_move_pad_in_sketch(snapshot, primitive);
            }
            FootprintContent::sync_pads_to_primitive(content, primitive);
        });
        editor.gui.canvas_cache.clear();
        editor.mark_dirty();
    }
    editor.gui.state.active_bar_menu = None;
}

fn set_name(editor: &mut crate::app::FootprintDocument, new_name: String) {
    // Rename the ACTIVE internal footprint. The .snxfpt
    // envelope holds N footprints; only the user-selected one
    // mutates. Empty names are accepted but treated as
    // "unnamed" for breadcrumb / file display purposes.
    editor.primitive_mut().name = new_name;
    editor.mark_dirty();
    editor.gui.canvas_cache.clear();
}

fn recompute_courtyard_outline(editor: &mut crate::app::FootprintDocument) {
    // The outline is view state: nothing savable changes, so the document
    // is not marked dirty.
    if let Err(error) = editor
        .gui
        .state
        .recompute_courtyard_outline(&editor.draft.content)
    {
        crate::diagnostics::log_warning(format!("Courtyard outline: {error}"));
    }
    editor.gui.canvas_cache.clear();
}
