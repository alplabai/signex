//! Footprint editor — context_menu update logic.
//!
//! Split out of `apply_footprint_primitive_edit` per ADR-0001 D1/D2.
//! `apply` is a thin router; each `FootprintEditorMsg` variant delegates
//! to one named per-action fn below (object→action, ADR-0001 D2).

use crate::library::messages::FootprintEditorMsg;

pub(super) fn apply(editor: &mut crate::app::FootprintDocument, msg: FootprintEditorMsg) {
    match msg {
        FootprintEditorMsg::ShowContextMenu { x, y, target } => show(editor, x, y, target),
        FootprintEditorMsg::CloseContextMenu => close(editor),
        FootprintEditorMsg::ContextMenuOpenSubmenu(sm) => open_submenu(editor, sm),
        FootprintEditorMsg::ContextMenuAction(action) => run_action(editor, action),
        _ => unreachable!("non-context_menu variant routed to context_menu::apply"),
    }
}

// v0.26 — right-click context menu plumbing. State-only
// mutations; canvas cache is cleared when target adjusts the
// selection (right-click on a pad selects it).
fn show(
    editor: &mut crate::app::FootprintDocument,
    x: f32,
    y: f32,
    target: crate::library::editor::footprint::state::FootprintContextTarget,
) {
    use crate::library::editor::footprint::state::FootprintContextTarget;
    // Close any active dropdown before opening the context
    // menu so two popups never coexist.
    editor.gui.state.active_bar_menu = None;
    // Right-click on a pad selects it (so subsequent menu
    // actions like Delete / Properties act on the right-clicked
    // pad) without losing prior selection on bare-canvas
    // right-click.
    match target {
        FootprintContextTarget::Pad(idx) | FootprintContextTarget::PatternPad { pad: idx, .. } => {
            if editor.gui.state.selected_pad != Some(idx) {
                editor.gui.state.selected_pad = Some(idx);
                // #146 — a context click that changes the primary
                // selection must drop stale multi-select extras;
                // otherwise a later menu action (Align, Delete…)
                // would silently act on pads the user no longer
                // sees selected.
                editor.gui.state.selected_pads_extra.clear();
                editor.gui.state.selected_silk_f = None;
                editor.gui.canvas_cache.clear();
            }
        }
        FootprintContextTarget::SilkF(idx) => {
            if editor.gui.state.selected_silk_f != Some(idx) {
                editor.gui.state.selected_silk_f = Some(idx);
                editor.gui.state.selected_pad = None;
                // #146 — selecting a silk item abandons any pad
                // selection; clear the pad extras too so they
                // don't linger as an invisible multi-selection.
                editor.gui.state.selected_pads_extra.clear();
                editor.gui.canvas_cache.clear();
            }
        }
        FootprintContextTarget::Empty | FootprintContextTarget::PatternSlot(_) => {}
    }
    editor.gui.state.context_menu = Some(
        crate::library::editor::footprint::state::FootprintContextMenuState {
            x,
            y,
            target,
            submenu: None,
        },
    );
}

fn close(editor: &mut crate::app::FootprintDocument) {
    editor.gui.state.context_menu = None;
}

fn open_submenu(
    editor: &mut crate::app::FootprintDocument,
    sm: Option<crate::library::editor::footprint::state::FootprintContextSubmenu>,
) {
    if let Some(ref mut menu) = editor.gui.state.context_menu {
        menu.submenu = sm;
    }
}

fn run_action(
    editor: &mut crate::app::FootprintDocument,
    action: crate::library::editor::footprint::state::FootprintContextAction,
) {
    use crate::library::editor::footprint::state::FootprintContextAction as Act;
    match action {
        Act::SelectAllPads => {
            // #146 — mirror the active-bar Select All model: pad 0
            // becomes the primary selection and every remaining
            // pad lands in `selected_pads_extra`, so context-menu
            // Select All and the active-bar action select the same
            // set (previously this only picked pad 0).
            if !editor.draft.content.pads.is_empty() {
                editor.gui.state.selected_pad = Some(0);
                editor.gui.state.selected_pads_extra =
                    (1..editor.draft.content.pads.len()).collect();
            }
            editor.gui.state.context_menu = None;
            editor.gui.canvas_cache.clear();
        }
        Act::DeselectAll => {
            editor.gui.state.selected_pad = None;
            editor.gui.state.selected_pads_extra.clear();
            editor.gui.state.selected_silk_f = None;
            editor.gui.state.selected_sketch = None;
            editor.gui.state.selected_sketch_secondary = None;
            editor.gui.state.selected_sketch_extra.clear();
            editor.gui.state.context_menu = None;
            editor.gui.canvas_cache.clear();
        }
        Act::FitToWindow => {
            // v0.26-C — arm the one-shot fit signal. The
            // canvas Program''s next `update` tick has &mut
            // access to its own State (where `scale` /
            // `offset` / `did_initial_fit` live) and can
            // consume the flag; it publishes
            // `EditorMsg::Footprint(FootprintEditorMsg::FitConsumed)` to clear the
            // request so it doesn''t re-trigger every event.
            editor.gui.state.fit_pending = true;
            editor.gui.state.sketch_overlay.frame_mm = None;
            editor.gui.state.context_menu = None;
            editor.gui.canvas_cache.clear();
        }
        Act::ZoomIn | Act::ZoomOut => {
            use crate::library::editor::standalone::dof_chip::ZOOM_PILL_STEP;
            let factor = if action == Act::ZoomIn {
                ZOOM_PILL_STEP
            } else {
                1.0 / ZOOM_PILL_STEP
            };
            editor.gui.state.zoom_request.step(factor);
            editor.gui.state.context_menu = None;
        }
        // The dispatcher opens the step list, shows the Properties panel or
        // runs the clipboard op before routing here.
        Act::OpenGridPicker | Act::OpenProperties | Act::Clipboard(_) | Act::ToggleInstance(_) => {
            editor.gui.state.context_menu = None;
        }
        Act::OnSelection(_) => {
            unreachable!("apply_footprint_primitive_edit unwraps selection rows before routing")
        }
    }
}

impl crate::library::editor::footprint::state::PadClipboardOp {
    /// The message the op's key sends.
    pub(crate) fn message(self) -> FootprintEditorMsg {
        match self {
            Self::Cut => FootprintEditorMsg::CutPad,
            Self::Copy => FootprintEditorMsg::CopyPad,
            Self::Paste => FootprintEditorMsg::PastePad,
        }
    }
}

/// The message a selection row of the menu runs: the same one its
/// active-bar row sends.
pub(super) fn selection_message(
    pick: crate::library::editor::footprint::state::context_menu::SelectionAction,
) -> FootprintEditorMsg {
    use crate::library::editor::footprint::state::context_menu::SelectionAction as Pick;
    use crate::library::editor::footprint::state::{EditorMode, SketchTool};
    match pick {
        Pick::MoveBy => FootprintEditorMsg::MoveByOpen,
        Pick::AlignDialog => FootprintEditorMsg::AlignOpen,
        Pick::Align(op) => FootprintEditorMsg::AlignPads(op),
        Pick::AlignToGrid => FootprintEditorMsg::ActiveBarAlignSelectionToGrid,
        Pick::Rotate => FootprintEditorMsg::ActiveBarRotateSelection,
        Pick::Flip => FootprintEditorMsg::ActiveBarFlipSelection,
        Pick::RectangularPattern => {
            FootprintEditorMsg::ActiveBarSetSketchTool(SketchTool::RectPattern)
        }
        Pick::EditSketch => FootprintEditorMsg::SetMode(EditorMode::Sketch),
        Pick::EditPadInSketch(pad_idx) => FootprintEditorMsg::PadLink(
            crate::library::editor::footprint::state::PadLinkMsg::EditInSketchPressed { pad_idx },
        ),
        Pick::RenumberPads => {
            FootprintEditorMsg::Renumber(crate::library::editor::footprint::RenumberMsg::Started)
        }
    }
}
