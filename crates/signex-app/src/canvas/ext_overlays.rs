//! Extension canvas overlays on the schematic: their own layer, above the
//! marks and below the selection, drawn with the live camera each frame.
//! The overlays come from the view (`crate::canvas_overlays`).

use super::*;
use crate::canvas_overlays::{OverlayLayer, ScreenOverlay};

impl<'a> SchematicCanvas<'a> {
    /// This canvas, drawing `overlays` (none when `None`).
    #[must_use]
    pub(crate) fn with_overlays(mut self, overlays: Option<OverlayLayer>) -> Self {
        self.overlays = overlays;
        self
    }

    /// The overlays layer of this frame; `None` with nothing to draw.
    pub(in crate::canvas) fn draw_overlays(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
    ) -> Option<canvas::Geometry> {
        let layer = self.overlays.as_ref()?;
        let placed = self.place_overlays(layer, snapshot);
        if placed.is_empty() {
            return None;
        }
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        crate::canvas_overlays::draw(&mut frame, &placed);
        Some(frame.into_geometry())
    }

    /// `layer`'s overlays in screen space at the camera now.
    pub(in crate::canvas) fn place_overlays(
        &self,
        layer: &OverlayLayer,
        snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
    ) -> Vec<ScreenOverlay> {
        let cam = self.camera().clone();
        let object_box = |id: uuid::Uuid| self.object_world_box(id, snapshot);
        let to_screen = |x: f64, y: f64| {
            cam.world_to_screen(iced::Point::new(x as f32, y as f32), Rectangle::default())
        };
        crate::canvas_overlays::place(&layer.inputs, object_box, to_screen, &layer.ink)
    }
}

#[cfg(test)]
#[path = "ext_overlays_tests.rs"]
mod tests;
