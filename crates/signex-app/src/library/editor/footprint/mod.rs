//! Footprint editor module — submodule re-exports only.
//!
//! Footprint editing happens via the standalone `.snxfpt` document
//! editor in [`crate::library::editor::standalone`], which re-uses
//! [`canvas`] / [`layers`] / [`state`] verbatim.
//!
//! `step_attach` holds the STEP model flow that Tools ▸ Attach STEP Model…
//! and the Properties panel's 3D model section drive (#3132).
//!
//! There is no Body 3D editing pane today (the unwired `body3d` view and its
//! `EditorMsg::SetBody*` messages were deleted in #3268: nothing handled
//! them). A future Body 3D pane edits the footprint through the footprint
//! tab the way STEP attach does: it sends a `FootprintEditorMsg` (as
//! `StepModelMsg` is sent, via `step_attach::step_model_msg`) in a
//! `LibraryMessage::PrimitiveEditorEvent` for that tab's path, so the edit
//! lands on the footprint document as an undo step, and the library
//! delete guard covers it. It does not send `EditorMsg`: that is the
//! Component Preview's row-edit stream, which holds no footprint.

pub mod active_bar_dropdowns;
pub mod align_modal;
pub mod body3d_mint;
pub mod canvas;
mod canvas_text;
pub mod context_menu;
pub(crate) mod custom_shape_prompt;
pub mod cutout_depth;
pub mod filter_presets;
pub(crate) mod grid_store;
pub mod layers;
pub mod layers_panel;
pub(crate) mod legacy_silk;
pub mod length_literal;
pub mod move_by_modal;
pub(crate) mod pad_scope_prompt;
pub(crate) mod pad_shape_warnings;
pub mod pad_stack_check;
pub mod pad_to_sketch;
pub mod pads_active_bar;
pub mod parameters_table;
#[cfg(test)]
mod pending_step_restore_tests;
pub mod preview3d;
pub mod renumber;
#[cfg(test)]
mod restore_refusal_tests;
#[cfg(test)]
mod silk_ownership_tests;
mod sketch_bake;
mod sketch_bake_fields;
#[cfg(test)]
mod sketch_bake_tests;
mod sketch_conflict;
#[cfg(test)]
mod sketch_conflict_tests;
pub mod sketch_dispatch;
#[cfg(test)]
mod sketch_dispatch_tests;
mod sketch_import;
pub mod sketch_mode;
pub mod sketch_redundancy_task;
#[cfg(test)]
mod sketch_redundancy_task_tests;
#[cfg(test)]
mod sketch_revision_tests;
pub mod sketch_solve_task;
#[cfg(test)]
mod sketch_solve_task_tests;
#[cfg(test)]
mod sketch_unsolved_tests;
pub mod sketch_warning;
pub mod snap;
pub mod snap_board;
#[cfg(test)]
mod snap_board_grid_tests;
#[cfg(test)]
mod snap_board_tests;
#[cfg(test)]
mod snap_grid_origin_tests;
pub mod snap_menu;
pub mod snap_objects;
pub mod state;
pub(crate) mod status;
pub mod step_attach;
#[cfg(test)]
mod swallowed_input_tests;
#[cfg(test)]
pub(crate) mod test_support;
pub mod text_frame;
pub mod unified_active_bar;
pub(crate) mod updates;

// The footprint preview the rest of the app draws (component details and
// the Properties footprint card), named here so callers outside the slice do
// not reach into `canvas`.
pub use canvas::{FootprintCanvas, FootprintCanvasState, PreviewFootprint};
pub(crate) use canvas::{SketchInk, graphite_look_for};

// What board sketch mode (#2234) hosts the sketch tool with: the tool and
// mode its messages name, the board backdrop, and the edit router.
pub use state::{BoardBackdrop, EditorMode, FpActiveBarMenu, SketchTool, ToolPending};

// What the app's Esc handling, placement pause and Custom Selection Filter
// dialog name: the pad tool, the next-pad defaults and the filter kinds; and
// the context menu rows the app dispatcher routes (clipboard, grid picker,
// Properties; #2599).
pub use state::{FootprintContextAction, NextPadDefaults, PadsTool, SelectionFilterKind};
pub(crate) use updates::apply_footprint_primitive_edit;

// The Renumber Pads tool (mockup row 220): what the menu, the canvas and the
// Properties panel name.
pub use renumber::{
    EnumerateOrder, PinNames, PinsNote, Preview as RenumberPreview, RenumberMode, RenumberMsg,
    RenumberSession, StartCorner,
};

// What the footprint Properties panel, the Grid Properties dialog, the pad
// edit handlers, the board sketch host and the regression tests read, named
// here so they do not reach into `state` or `updates` (layer ratchet,
// docs/architecture/layer-ratchet.md). FootprintEditorState is not
// re-exported: name it as footprint::state::FootprintEditorState so the layer
// ratchet counts the reach-in (#2736).
pub use canvas_text::{ConflictSources, SketchCanvasText};
pub use sketch_import::land_sketch_import;
pub(crate) use state::COURTYARD_SLACK_MM;
pub use state::board_checks::GapOffer;
pub(crate) use state::board_checks::mm as format_check_mm;
pub use state::mode::ModeSwitch;
pub use state::pad_link::driving_profile;
pub use state::pad_scope::PadScope;
pub use state::sketch_overlay::{
    CanvasMenu, MenuTarget, PatternField, RefusalGapMarker, ValueEdit, ValueTarget,
};
pub use state::{
    COURTYARD_LINE_WIDTH_BUFFER, CheckLine, CheckStatus, EditorPad, FOOTPRINT_HEIGHT_BUFFER,
    FootprintContent, GridDef, GridDisplay, GridManagerView, PAD_CLEARANCE_BUFFER, PadInstance,
    PadLinkMsg, PadLinkOffer, PadPatternKind, PadSide, PadSketchSource, PadStackTab,
    SILK_LINE_WIDTH_BUFFER, SketchOverlay, SnapOptions, SnappingMode, check_lines,
    check_lines_against, pad_field, pad_field_buffer_key, sketch_pad_field_buffer_key,
};
pub use state::{
    InstanceOverrides, LinkedPad, MoveByModal, PadAttribute, PadThermalField, ScopeMargin,
    ScopeNumber, ScopeValue, ScopeValues,
};
pub(crate) use updates::drop_stale_centre_pick;
pub(crate) use updates::hold_custom_shape_change;
pub(crate) use updates::pattern_kind_picked;
pub(crate) use updates::reset_overrides;

// What `footprint_move_pads` and `footprint_align_pads` (#3013) name.
pub use state::AlignOp;
pub(crate) use updates::pads_needed;

#[cfg(test)]
mod tests;
