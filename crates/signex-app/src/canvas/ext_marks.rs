//! Extension canvas marks on the schematic (#3068): their own layer, above
//! the content and below the selection, drawn with the live camera each
//! frame; the group marks' washes on a layer under the content (#4189).
//! The marks come from the view (`crate::canvas_marks`).

use signex_types::schematic::{SelectedItem, SelectedKind};

use super::*;
use crate::canvas_marks::{MarkInk, MarkInput, MarkKind, MarkLayer, WorldBox};

/// Every kind an object of a sheet is drawn and selected as, its two symbol
/// fields left out: a uuid alone names the symbol. A parameter text has its
/// own id (#4070), so a mark on it (a stand-in font) outlines the text.
const OBJECT_KINDS: [SelectedKind; 17] = [
    SelectedKind::SymbolParamField,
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

    /// The group marks' washes of this frame, drawn under the content
    /// (#4189); `None` when no group mark is placed.
    pub(in crate::canvas) fn draw_mark_washes(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
        snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
    ) -> Option<canvas::Geometry> {
        let layer = self.marks.as_ref()?;
        // Only a group mark has a wash: the other marks are placed once, by
        // `draw_marks`, not a second time here.
        let groups: Vec<MarkInput> = (layer.inputs.iter())
            .filter(|mark| matches!(mark.kind, MarkKind::Group))
            .cloned()
            .collect();
        if groups.is_empty() {
            return None;
        }
        let placed = self.place_inputs(&groups, &layer.ink, snapshot);
        let grouped = |mark: &crate::canvas_marks::ScreenMark| {
            matches!(mark, crate::canvas_marks::ScreenMark::Group { .. })
        };
        placed.iter().any(grouped).then(|| {
            let mut frame = canvas::Frame::new(renderer, bounds.size());
            crate::canvas_mark_groups::draw_group_washes(&mut frame, &placed);
            frame.into_geometry()
        })
    }

    /// `layer`'s marks in screen space at the camera now.
    pub(in crate::canvas) fn place_marks(
        &self,
        layer: &MarkLayer,
        snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
    ) -> Vec<crate::canvas_marks::ScreenMark> {
        self.place_inputs(&layer.inputs, &layer.ink, snapshot)
    }

    /// `inputs` in screen space at the camera now, in `ink`.
    fn place_inputs(
        &self,
        inputs: &[MarkInput],
        ink: &MarkInk,
        snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
    ) -> Vec<crate::canvas_marks::ScreenMark> {
        let cam = self.camera().clone();
        let object_box = |id: uuid::Uuid| self.object_world_box(id, snapshot);
        let group_box = |id: uuid::Uuid| self.object_group_box(id, snapshot);
        let to_screen = |x: f64, y: f64| {
            cam.world_to_screen(iced::Point::new(x as f32, y as f32), Rectangle::default())
        };
        crate::canvas_marks::place_with_group_boxes(inputs, object_box, group_box, to_screen, ink)
    }

    /// The box a group mark frames for the sheet object `id`, in document
    /// mm: a part's body with its shown designator, value and parameter
    /// texts; any other object's own box.
    pub(in crate::canvas) fn object_group_box(
        &self,
        id: uuid::Uuid,
        snapshot: Option<&crate::schematic_runtime::SchematicRenderSnapshot>,
    ) -> Option<WorldBox> {
        let sheet = snapshot?;
        let Some(part) = sheet.symbols.iter().find(|symbol| symbol.uuid == id) else {
            return self.object_world_box(id, snapshot);
        };
        let mut items = vec![
            SelectedItem::new(id, SelectedKind::Symbol),
            SelectedItem::new(id, SelectedKind::SymbolRefField),
            SelectedItem::new(id, SelectedKind::SymbolValField),
        ];
        let parameters = part.drawn_field_texts();
        items.extend(
            parameters.map(|text| SelectedItem::new(text.uuid, SelectedKind::SymbolParamField)),
        );
        let found = crate::schematic_runtime::selection::selection_bounds(
            sheet,
            &items,
            &self.designators,
            self.wire_widths(),
        )?;
        Some([found.min_x, found.min_y, found.max_x, found.max_y])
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
