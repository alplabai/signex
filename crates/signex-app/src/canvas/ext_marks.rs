//! Extension canvas marks on the schematic (#3068): their own layer, above
//! the content and below the selection, drawn with the live camera each
//! frame. The marks come from the view (`crate::canvas_marks`).

use signex_types::schematic::{SelectedItem, SelectedKind};

use super::*;
use crate::canvas_marks::{MarkLayer, WorldBox};

/// Every kind an object of a sheet is drawn and selected as, its two symbol
/// fields left out: a uuid alone names the symbol.
const OBJECT_KINDS: [SelectedKind; 16] = [
    SelectedKind::Symbol,
    SelectedKind::Wire,
    SelectedKind::Bus,
    SelectedKind::BusEntry,
    SelectedKind::Junction,
    SelectedKind::NoConnect,
    SelectedKind::NoErcDirective,
    SelectedKind::Label,
    SelectedKind::SheetPin,
    SelectedKind::TextNote,
    SelectedKind::ChildSheet,
    SelectedKind::Drawing,
    SelectedKind::Directive,
    SelectedKind::HarnessConnector,
    SelectedKind::HarnessEntry,
    SelectedKind::HarnessWire,
];

impl<'a> SchematicCanvas<'a> {
    /// This canvas, drawing `marks` (none when `None`).
    #[must_use]
    pub(crate) fn with_marks(mut self, marks: Option<MarkLayer>) -> Self {
        self.marks = marks;
        self
    }

    /// The marks layer of this frame, then the edit preview's ghost over it;
    /// each `None` with nothing to draw.
    pub(in crate::canvas) fn draw_marks(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
    ) -> [Option<canvas::Geometry>; 2] {
        let Some(layer) = self.marks.as_ref() else {
            return [None, None];
        };
        let placed = self.place_marks(layer, snapshot);
        let marks = (!placed.is_empty()).then(|| {
            let mut frame = canvas::Frame::new(renderer, bounds.size());
            crate::canvas_marks::draw(&mut frame, &placed);
            frame.into_geometry()
        });
        [marks, self.draw_pending_ghost(renderer, bounds, layer)]
    }

    /// `layer`'s marks in screen space at the camera now.
    pub(in crate::canvas) fn place_marks(
        &self,
        layer: &MarkLayer,
        snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
    ) -> Vec<crate::canvas_marks::ScreenMark> {
        let cam = self.camera().clone();
        let object_box = |id: uuid::Uuid| self.object_world_box(id, snapshot);
        let to_screen = |x: f64, y: f64| {
            cam.world_to_screen(iced::Point::new(x as f32, y as f32), Rectangle::default())
        };
        crate::canvas_marks::place(&layer.inputs, object_box, to_screen, &layer.ink)
    }

    /// The box of the sheet object `id` in document mm; `None` when the
    /// sheet does not hold it.
    pub(in crate::canvas) fn object_world_box(
        &self,
        id: uuid::Uuid,
        snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
    ) -> Option<WorldBox> {
        let snapshot = snapshot?;
        let items = OBJECT_KINDS.map(|kind| SelectedItem::new(id, kind));
        let boxes = crate::schematic_runtime::selection::selection_boxes(
            snapshot,
            &items,
            &self.designators,
            self.wire_widths(),
        );
        let found = boxes.into_iter().flatten().next()?;
        Some([found.min_x, found.min_y, found.max_x, found.max_y])
    }
}

#[cfg(test)]
#[path = "ext_marks_tests.rs"]
mod tests;
