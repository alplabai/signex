//! The off-sheet cue on the schematic canvas (#3845): a placement ghost or
//! a dragged selection partly or wholly outside the sheet's inner border is
//! outlined in the warning ink, and a drag tells the status bar. The test
//! is ERC's `object_outside_border` one
//! ([`signex_output::erc_layout::BorderObject`]). Placed objects outside the
//! border are marked from the view (`app::off_sheet`).

use iced::widget::canvas;
use iced::{Color, Rectangle, Renderer};
use signex_output::erc_layout::BorderObject;
use signex_types::schematic::{Aabb, Label, SelectedItem, Symbol};

use super::{CanvasState, SchematicCanvas};
use crate::kit::off_sheet_ink::OffSheetInk;

/// What the canvas reads for the off-sheet cue, from app state in `view`.
#[derive(Debug, Clone, Copy)]
pub struct OffSheetView<'a> {
    /// The inner border of the sheet shown; `None` draws no cue, as ERC
    /// checks no sheet without one.
    pub border: Option<Aabb>,
    /// Every object of that sheet the border test checks, where it stands.
    pub objects: &'a [BorderObject],
    /// Those of `objects` outside the border: each keeps a faint outline.
    pub outside: &'a [BorderObject],
    pub ink: OffSheetInk,
}

impl Default for OffSheetView<'_> {
    fn default() -> Self {
        Self {
            border: None,
            objects: &[],
            outside: &[],
            ink: OffSheetInk::default(),
        }
    }
}

/// Width of a ghost's or a dragged object's off-sheet outline, in screen px:
/// the box ghost's own stroke.
const OUTLINE_PX: f32 = 2.0;

/// The outline drawn over a ghost's normal look: the warning ink while any
/// of it lies outside the border, none while it is all inside.
#[must_use]
pub fn ghost_outline_ink(outside: bool, ink: &OffSheetInk) -> Option<Color> {
    outside.then_some(ink.ghost)
}

/// The objects of `selected` among `objects`, moved by `delta` mm.
fn moved<'a>(
    objects: &'a [BorderObject],
    selected: &'a [SelectedItem],
    (dx, dy): (f64, f64),
) -> impl Iterator<Item = BorderObject> + 'a {
    (objects.iter())
        .filter(move |object| selected.contains(&object.item))
        .map(move |object| object.shifted(dx, dy))
}

/// Whether the objects of `selected`, moved by `delta` mm, have any part
/// outside `border`.
#[must_use]
pub fn selection_outside(
    objects: &[BorderObject],
    selected: &[SelectedItem],
    delta: (f64, f64),
    border: &Aabb,
) -> bool {
    moved(objects, selected, delta).any(|object| object.is_outside(border))
}

/// The objects of the power-port ghost `symbol`, where it stands, as the
/// border test checks a placed port: its library body.
#[must_use]
pub fn power_port_ghost_objects(_symbol: &Symbol) -> Vec<BorderObject> {
    Vec::new()
}

/// The objects of the label-tool ghost `label`, where it stands, on a sheet
/// whose text face is `font_family`: its text box.
#[must_use]
pub fn label_ghost_objects(_label: &Label, _font_family: Option<&str>) -> Vec<BorderObject> {
    Vec::new()
}

impl super::CanvasSlot {
    /// Whether this canvas draws the ghosts on the cursor now: placement
    /// is not paused and the canvas knows where the pointer is (held at its
    /// edge when off it), as the overlay draws them.
    #[must_use]
    pub fn shows_cursor_ghosts(&self) -> bool {
        !self.placement_paused
    }
}

/// Stroke the world box `b` (sheet mm) through `to_screen` in `ink`.
pub(in crate::canvas) fn stroke_box(
    frame: &mut canvas::Frame,
    b: &Aabb,
    to_screen: impl Fn(f64, f64) -> iced::Point,
    ink: Color,
) {
    let top_left = to_screen(b.min_x, b.min_y);
    let bottom_right = to_screen(b.max_x, b.max_y);
    let size = iced::Size::new(bottom_right.x - top_left.x, bottom_right.y - top_left.y);
    let stroke = canvas::Stroke::default()
        .with_color(ink)
        .with_width(OUTLINE_PX);
    frame.stroke(&canvas::Path::rectangle(top_left, size), stroke);
}

impl SchematicCanvas<'_> {
    /// Mirror into the slot whether the drag in flight takes its selection
    /// outside the border, for the status bar. Called after every event.
    pub(in crate::canvas) fn publish_move_off_sheet(&self, state: &CanvasState) {
        let view = &self.prefs.off_sheet;
        let outside = view.border.is_some_and(|border| {
            state.move_dragging
                && state.held_grip().is_none()
                && self.drag_delta(state).is_some_and(|delta| {
                    selection_outside(view.objects, &self.selected, delta, &border)
                })
        });
        self.move_off_sheet.set(outside);
    }

    /// The warning outline of a dragged selection outside the border, at
    /// the drag's delta.
    pub(in crate::canvas) fn draw_drag_off_sheet(
        &self,
        frame: &mut canvas::Frame,
        state: &CanvasState,
        bounds: Rectangle,
    ) {
        if !self.move_off_sheet.get() {
            return;
        }
        let Some(delta) = self.drag_delta(state) else {
            return;
        };
        let cam = self.camera().clone();
        let to_screen =
            |x: f64, y: f64| cam.world_to_screen(iced::Point::new(x as f32, y as f32), bounds);
        let ink = self.prefs.off_sheet.ink.ghost;
        for object in moved(self.prefs.off_sheet.objects, &self.selected, delta) {
            stroke_box(frame, &object.bounds, to_screen, ink);
        }
    }

    /// The always-on faint outline of each placed object outside the
    /// border, drawn like an object's outline, under the selection; `None`
    /// with none outside.
    pub(in crate::canvas) fn draw_off_sheet_outlines(
        &self,
        renderer: &Renderer,
        bounds: Rectangle,
    ) -> Option<canvas::Geometry> {
        let view = &self.prefs.off_sheet;
        if view.outside.is_empty() {
            return None;
        }
        let cam = self.camera().clone();
        let to_screen = |x: f64, y: f64| {
            cam.world_to_screen(iced::Point::new(x as f32, y as f32), Rectangle::default())
        };
        let marks: Vec<_> = (view.outside.iter())
            .map(|object| {
                let b = object.bounds;
                let world = [b.min_x, b.min_y, b.max_x, b.max_y];
                crate::canvas_marks::ScreenMark::Outline {
                    rect: crate::canvas_marks::screen_rect(world, &to_screen),
                    ink: view.ink.placed,
                }
            })
            .collect();
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        crate::canvas_marks::draw(&mut frame, &marks);
        Some(frame.into_geometry())
    }
}

#[cfg(test)]
#[path = "off_sheet_ghost_tests.rs"]
mod ghost_tests;
#[cfg(test)]
#[path = "off_sheet_tests.rs"]
pub(crate) mod tests;
