//! Extension canvas overlays on the board: a canvas layer of their own,
//! stacked above the marks and below the selection layer, drawn with the
//! live camera each frame. Takes no input.

use iced::widget::canvas;
use iced::{Point, Rectangle, Renderer, Theme, mouse};
use signex_types::pcb::PcbBoard;

use super::PcbCanvas;
use super::ext_marks::board_object_box;
use crate::app::Message;
use crate::canvas_overlays::{OverlayLayer, ScreenOverlay};

/// Paints the extension overlays of the board `board` over `canvas`'s view.
pub struct BoardOverlaysLayer<'a> {
    canvas: &'a PcbCanvas,
    board: Option<&'a PcbBoard>,
    overlays: Option<OverlayLayer>,
}

impl<'a> BoardOverlaysLayer<'a> {
    pub(crate) fn new(
        canvas: &'a PcbCanvas,
        board: Option<&'a PcbBoard>,
        overlays: Option<OverlayLayer>,
    ) -> Self {
        Self {
            canvas,
            board,
            overlays,
        }
    }

    /// The overlays in screen space at the camera now.
    pub(crate) fn placed(&self) -> Vec<ScreenOverlay> {
        let Some(layer) = &self.overlays else {
            return Vec::new();
        };
        let camera = self.canvas.camera_ref();
        let object_box = |id: uuid::Uuid| board_object_box(self.board, id);
        let to_screen = |x: f64, y: f64| camera.world_to_screen(Point::new(x as f32, y as f32));
        crate::canvas_overlays::place(&layer.inputs, object_box, to_screen, &layer.ink)
    }
}

impl canvas::Program<Message> for BoardOverlaysLayer<'_> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let placed = self.placed();
        if placed.is_empty() {
            return Vec::new();
        }
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        crate::canvas_overlays::draw(&mut frame, &placed);
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
#[path = "ext_overlays_tests.rs"]
mod tests;
