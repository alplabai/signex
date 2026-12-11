//! The off-sheet cue on the schematic canvas (#3845): a placement ghost, a
//! power-port or label-tool ghost, or a dragged selection partly or wholly
//! outside the sheet's inner border is outlined in the warning ink, and a
//! drag tells the status bar. The wire being drawn, grip drags and the
//! stretch of rubber-banded wires have no live cue. The test
//! is ERC's `object_outside_border` one
//! ([`signex_output::erc_layout::BorderObject`]). Placed objects outside the
//! border are marked from the view (`app::off_sheet`).

use std::collections::HashSet;

use iced::widget::canvas;
use iced::{Color, Rectangle, Renderer};
use signex_output::erc_layout::{BorderObject, border_objects};
use signex_types::schematic::{
    Aabb, Label, SchematicSheet, SelectedItem, Symbol, power_port_lib_symbol,
};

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

/// The objects of `selected` among `objects`, moved by `delta` mm. The
/// selection is looked up through a set built once, not walked per object.
fn moved<'a>(
    objects: &'a [BorderObject],
    selected: &[SelectedItem],
    (dx, dy): (f64, f64),
) -> impl Iterator<Item = BorderObject> + 'a {
    let selected: HashSet<SelectedItem> = selected.iter().copied().collect();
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
pub fn power_port_ghost_objects(symbol: &Symbol) -> Vec<BorderObject> {
    let mut fragment = SchematicSheet::default();
    let body = power_port_lib_symbol(&symbol.lib_id);
    fragment.lib_symbols.insert(symbol.lib_id.clone(), body);
    fragment.symbols.push(symbol.clone());
    border_objects(&fragment)
}

/// The objects of the label-tool ghost `label`, where it stands, on a sheet
/// whose text face is `font_family`: its text box.
#[must_use]
pub fn label_ghost_objects(label: &Label, font_family: Option<&str>) -> Vec<BorderObject> {
    let fragment = SchematicSheet {
        labels: vec![label.clone()],
        font_family: font_family.map(str::to_string),
        ..SchematicSheet::default()
    };
    border_objects(&fragment)
}

impl super::CanvasSlot {
    /// Whether this canvas draws the ghosts on the cursor now: placement
    /// is not paused and the canvas knows where the pointer is (held at its
    /// edge when off it, `EdgePanLink::drawn_cursor`), as the overlay
    /// draws them.
    #[must_use]
    pub fn shows_cursor_ghosts(&self) -> bool {
        !self.placement_paused && self.edge_pan.pointer().is_some()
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

    /// The warning outline over a power-port or label-tool ghost, around
    /// each of its `objects` (where the ghost stands), while any of it lies
    /// outside the border. `objects` is only measured with a border to test.
    pub(in crate::canvas) fn draw_ghost_off_sheet(
        &self,
        frame: &mut canvas::Frame,
        bounds: Rectangle,
        objects: impl FnOnce() -> Vec<BorderObject>,
    ) {
        let view = &self.prefs.off_sheet;
        let Some(border) = view.border else {
            return;
        };
        let objects = objects();
        let outside = objects.iter().any(|object| object.is_outside(&border));
        let Some(ink) = ghost_outline_ink(outside, &view.ink) else {
            return;
        };
        let cam = self.camera().clone();
        let to_screen =
            |x: f64, y: f64| cam.world_to_screen(iced::Point::new(x as f32, y as f32), bounds);
        for object in &objects {
            stroke_box(frame, &object.bounds, to_screen, ink);
        }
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
