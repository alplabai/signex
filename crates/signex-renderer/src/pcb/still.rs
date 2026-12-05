//! A board drawn once, as a still image (`render_view`, #3513).
//!
//! The canvases draw the overlay buckets in a pass of their own, over the
//! copper. A still image is replayed in one pass of the base buckets, so the
//! board's drawings move to the front drawings, which replay after the pads,
//! in the canvas's overlay order. The ratsnest and DRC markers are editing
//! aids and are not drawn. Rules: `docs/CLI.md`, "Rendering a view".
//!
//! CLEAN ROOM DECLARATION
//! This module was written without reference to GPL-licensed software.
//! Sources: wgpu/WGSL public docs.

use signex_gfx::primitive::ordered::OrderedItem;
use signex_gfx::scene::{CPU_PCB_DRAW_ORDER, DirtyFlags, Scene, SceneBucket};

use super::{PcbRenderer, PcbSnapshot};
use crate::schematic::ViewRenderer;
use crate::theme::ResolvedTheme;

/// The scene of `snapshot` as one still image: the copper, the board area
/// with its outline stroke, cutouts and mounting holes drawn open, and the
/// silkscreen, fab and board drawings and not-fitted crosses over it.
pub fn still_scene(mut snapshot: PcbSnapshot, theme: &ResolvedTheme) -> Scene {
    snapshot.ratsnest_lines.clear();
    snapshot.drc_markers.clear();
    let mut scene = Scene::default();
    let every =
        DirtyFlags::LINES | DirtyFlags::CIRCLES | DirtyFlags::POLYGONS | DirtyFlags::OVERLAY;
    PcbRenderer::build_scene(&snapshot, theme, every, &mut scene);
    for bucket in CPU_PCB_DRAW_ORDER {
        let moved: Vec<OrderedItem> = match bucket {
            SceneBucket::OverlayLines => (scene.overlay_lines.drain(..))
                .map(OrderedItem::Line)
                .collect(),
            SceneBucket::OverlayCircles => (scene.overlay_circles.drain(..))
                .map(OrderedItem::Circle)
                .collect(),
            SceneBucket::OverlayPolygons => (scene.overlay_polygons.drain(..))
                .map(OrderedItem::Polygon)
                .collect(),
            _ => continue,
        };
        scene.drawings_front.extend(moved);
    }
    scene
}

#[cfg(test)]
#[path = "still_tests.rs"]
mod tests;
