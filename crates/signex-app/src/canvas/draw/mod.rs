//! Rendering for the schematic canvas, split by draw layer (bottom-to-top):
//! background, scene (content + auto-focus dim + selection), then the Layer-4
//! overlay broken into previews, ghosts, drag guides, and cursor HUD.
//!
//! Each file adds `impl CanvasSlot` methods; `canvas::Program::draw`
//! assembles them in the original z-order.

mod annotation_preview;
pub(crate) use annotation_preview::{AnnotationDraft, AnnotationDraftKind, HintInk};
mod background;
mod drag;
mod drag_points;
mod ghosts;
mod hud_tag;
mod image_handles;
// #1116: the pictures of placed images and their placeholder.
mod images;
mod measure;
mod overlay;
mod previews;
mod retained;
pub(in crate::canvas) use retained::{RetainedBackground, RetainedContent, RetainedLayer};
mod scene;
// #3522: timing diagrams, on a layer above the circuit.
mod timing;
// #3522 W6: the cross-probe marks on a diagram's lanes.
mod timing_lanes;
#[cfg(test)]
mod timing_tests;
// #2128: the outline-text layer reused across a zoom inside one bucket.
mod zoom_reuse;
