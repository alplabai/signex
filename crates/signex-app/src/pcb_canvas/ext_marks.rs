//! Extension canvas marks on the board (#3068): a canvas layer of their own,
//! stacked above the board and its texts and below the selection layer,
//! drawn with the live camera each frame. Takes no input.

use iced::widget::canvas;
use iced::{Point, Rectangle, Renderer, Theme, mouse};
use pcb_geom::nm_to_mm;
use signex_types::pcb::PcbBoard;

use super::PcbCanvas;
use crate::app::Message;
use crate::canvas_marks::{MarkLayer, ScreenMark, WorldBox};

/// Paints the extension marks of the board `board` over `canvas`'s view.
pub struct BoardMarksLayer<'a> {
    canvas: &'a PcbCanvas,
    board: Option<&'a PcbBoard>,
    marks: Option<MarkLayer>,
}

impl<'a> BoardMarksLayer<'a> {
    pub(crate) fn new(
        canvas: &'a PcbCanvas,
        board: Option<&'a PcbBoard>,
        marks: Option<MarkLayer>,
    ) -> Self {
        Self {
            canvas,
            board,
            marks,
        }
    }

    /// The marks in screen space at the camera now.
    pub(crate) fn placed(&self) -> Vec<ScreenMark> {
        let Some(layer) = &self.marks else {
            return Vec::new();
        };
        let camera = self.canvas.camera_ref();
        let object_box = |id: uuid::Uuid| board_object_box(self.board, id);
        let to_screen = |x: f64, y: f64| camera.world_to_screen(Point::new(x as f32, y as f32));
        crate::canvas_marks::place(&layer.inputs, object_box, to_screen, &layer.ink)
    }
}

/// The box of the board's item `id` in document mm; `None` when the board
/// is not held or does not hold it.
pub(super) fn board_object_box(board: Option<&PcbBoard>, id: uuid::Uuid) -> Option<WorldBox> {
    let rect = pcb_geom::item_box(board?, id)?;
    Some([
        nm_to_mm(rect.min.x),
        nm_to_mm(rect.min.y),
        nm_to_mm(rect.max.x),
        nm_to_mm(rect.max.y),
    ])
}

impl canvas::Program<Message> for BoardMarksLayer<'_> {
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
        crate::canvas_marks::draw(&mut frame, &placed);
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
#[path = "ext_marks_tests.rs"]
mod tests;
