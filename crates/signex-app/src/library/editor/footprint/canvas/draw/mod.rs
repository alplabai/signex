//! Canvas draw layers — the `Program::draw` body decomposed by layer
//! into `impl FootprintCanvas` methods, plus the free-function
//! renderers those layer methods call. The trait `draw` (in the parent
//! `canvas` module) stays a thin sequence that calls the layer methods
//! in the ORIGINAL z-order (order is load-bearing). Behaviour is
//! byte-identical.
//!
//! Layer-method modules (`impl FootprintCanvas`):
//! - [`background`] — background fill + grid, guides, origin crosshair.
//! - [`graphite`] — Graphite paper / charcoal ground and dot grid.
//! - [`scene`] — editor wrappers over [`layers`], array badges.
//! - [`ghosts`] — PlacePad / PlaceVia placement ghosts.
//! - [`overlays`] — sketch reticle, select cursor mark, touching-line
//!   / lasso ghosts, rubber-band rectangle, sketch-entity overlay.
//!
//! Free-function renderers (called by the layer methods above and, for
//! a few items, by the parent `canvas` / `input` modules through the
//! re-exports below):
//! - [`layers`] — silk, courtyard, pads over a read-only `LayerInput`
//!   (shared with the Components-panel preview).
//! - [`grid`] — fine + coarse grid rendering.
//! - [`pad`] — pad copper / number + Pads-mode tool preview.
//! - [`pad_hole`] — a pad's round or slotted hole.
//! - [`silk`] — silk-front + silk-back graphics renderer.
//! - [`sketch`] — sketch entity overlay, DOF arrows, snap glyph,
//!   constraint icons, filled closed loops, and the multi-click ghost
//!   preview for sketch drawing tools.

mod background;
mod board_backdrop;
mod cursor_ink;
mod ghosts;
mod graphite;
mod grid;
mod grid_marks;
#[cfg(test)]
mod grid_marks_tests;
mod layers;
mod overlays;
mod pad;
mod pad_hole;
mod renumber;
mod scene;
#[cfg(test)]
mod scene_tests;
mod silk;
mod sketch;

// Items reached from outside `draw/`: the parent `canvas` module
// imports `draw_pads_tool_preview`, and the `canvas::input` submodule
// imports the closed-loop helpers. They were `pub(super)` on the flat
// siblings and widen to `pub(in …canvas)` now that they sit one level
// deeper, re-exported here so consumers name `draw::<item>` rather than
// reaching into the private renderer submodules.
pub(crate) use background::{BACKDROP_BG, BackdropLook, backdrop_grid, draw_backdrop, draw_origin};
pub(crate) use graphite::look_for as graphite_look_for;
#[cfg(test)]
pub(crate) use layers::draw_pads;
pub(crate) use layers::{
    LayerInput, draw_back_layers, draw_courtyard, draw_fab, draw_layer_graphics, draw_pad_bodies,
    draw_pad_numbers, draw_silk,
};
pub(crate) use pad::PadLabels;
pub(in crate::library::editor::footprint::canvas) use pad::draw_pads_tool_preview;
pub(in crate::library::editor::footprint::canvas) use sketch::{
    ClosedLoop, PAD_GHOST_RADIUS_MM, find_closed_loops, rest_label_rects, source_slots,
};
pub(crate) use sketch::{SketchInk, footprint_bake_layers};
