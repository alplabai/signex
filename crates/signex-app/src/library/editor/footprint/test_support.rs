//! Test-only arming and popups of the footprint editor, for the app's tests
//! that drive an editor tab (#4039): they set and read the tool and open a
//! popup here, so they do not name the slice's `state` (layer ratchet,
//! docs/architecture/layer-ratchet.md).

use super::state::context_menu::{FootprintContextMenuState, FootprintContextTarget};
use super::state::sketch_overlay::{CanvasMenu, MenuTarget};
use super::state::{EditorMode, FootprintEditorState, PadsTool, SketchTool};

/// Arm the Place Pad tool.
pub(crate) fn arm_place_pad(state: &mut FootprintEditorState) {
    state.pads_tool = PadsTool::PlacePad;
}

/// Whether the Place Pad tool is armed.
pub(crate) fn is_place_pad_armed(state: &FootprintEditorState) -> bool {
    state.pads_tool == PadsTool::PlacePad
}

/// Switch the editor to Sketch mode.
pub(crate) fn enter_sketch_mode(state: &mut FootprintEditorState) {
    state.mode = EditorMode::Sketch;
}

/// Switch to Sketch mode and arm the sketch's Line tool.
pub(crate) fn arm_sketch_line(state: &mut FootprintEditorState) {
    enter_sketch_mode(state);
    state.active_tool = SketchTool::Line;
}

/// Whether the sketch's Line tool is armed.
pub(crate) fn is_sketch_line_armed(state: &FootprintEditorState) -> bool {
    state.active_tool == SketchTool::Line
}

/// Open the right-click menu on bare canvas.
pub(crate) fn open_context_menu(state: &mut FootprintEditorState) {
    state.context_menu = Some(FootprintContextMenuState {
        x: 1.0,
        y: 2.0,
        target: FootprintContextTarget::Empty,
        submenu: None,
    });
}

/// Open the sketch canvas's menu on a constraint.
pub(crate) fn open_constraint_menu(state: &mut FootprintEditorState) {
    state.sketch_overlay.menu = Some(CanvasMenu {
        target: MenuTarget::Constraint(signex_sketch::id::ConstraintId::new()),
        x: 10.0,
        y: 10.0,
    });
}
