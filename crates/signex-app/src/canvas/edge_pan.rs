//! Edge pan (#2872, #3496): while a tool is armed or a drag or move is in
//! progress, the pointer in the band at a canvas edge, or anywhere past it
//! (over a panel, outside the window), pans the view, faster further out.
//! This module holds the link a canvas shares with the app and the band;
//! the speed is in `speed`, the timer and the pan in `crate::app::edge_pan`.
//! The rule is in docs/DECISIONS.md, 2026-12-03.

mod speed;

use std::borrow::Cow;
use std::cell::Cell;

use iced::event::Event;
use iced::{Point, Rectangle, Size, mouse};

pub use speed::edge_step;

/// The pointer relative to one canvas, in canvas pixels (outside `size`
/// when it is past an edge), and that canvas's size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgePointer {
    pub at: Point,
    pub size: Size,
}

impl EdgePointer {
    /// The pointer held inside the canvas: what follows the pointer (a
    /// ghost, a route, a dragged object) stops at the edge, never past it.
    pub fn clamped(self) -> Point {
        clamp_into(Rectangle::with_size(self.size), self.at)
    }
}

/// `at` moved to the nearest point of `bounds` a hit test still counts as
/// inside (`Rectangle::contains` leaves out the right and bottom edges).
fn clamp_into(bounds: Rectangle, at: Point) -> Point {
    let x_max = bounds.x + (bounds.width - 1.0).max(0.0);
    let y_max = bounds.y + (bounds.height - 1.0).max(0.0);
    Point::new(at.x.clamp(bounds.x, x_max), at.y.clamp(bounds.y, y_max))
}

/// What a canvas and the app share about edge panning. The canvas writes
/// its window-space bounds and the pointer on every event, the app's raw
/// pointer listener writes the pointer wherever it is in the window; the
/// app reads both on each tick and marks the view moved, so the canvas
/// replays the pointer, held at its edge, at its next redraw. A canvas
/// whose camera lives in the widget takes the pan it is owed.
#[derive(Debug, Default)]
pub struct EdgePanLink {
    /// The pointer, in window coordinates.
    pointer: Cell<Option<Point>>,
    /// The canvas, in window coordinates.
    bounds: Cell<Option<Rectangle>>,
    /// The pointer left the window: the last pointer stands for it.
    left_window: Cell<bool>,
    view_moved: Cell<bool>,
    owed_pan: Cell<(f32, f32)>,
    dragging: Cell<bool>,
    /// The left button came up since the last press on this canvas.
    drag_released: Cell<bool>,
}

/// A copy is a fresh link: what one canvas saw is not another's.
impl Clone for EdgePanLink {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl EdgePanLink {
    /// The pointer at `at` on a canvas `size` big at the window's origin, or
    /// none (`None`). Tests stand in for a canvas event with this.
    pub fn observe(&self, at: Option<Point>, size: Size) {
        self.bounds.set(Some(Rectangle::with_size(size)));
        self.pointer.set(at);
        self.left_window.set(false);
    }

    /// Record what a canvas event over `bounds` tells: the bounds, the
    /// pointer wherever the cursor is, over the canvas or not, and a press
    /// or left release for the drag. The focus
    /// leaving forgets the pointer; the pointer leaving the window keeps
    /// the last one, so the pan goes on at the speed it had.
    pub fn observe_event(&self, event: &Event, cursor: mouse::Cursor, bounds: Rectangle) {
        self.bounds.set(Some(bounds));
        match event {
            Event::Window(iced::window::Event::Unfocused) => self.forget_pointer(),
            Event::Mouse(mouse::Event::CursorLeft) => self.left_window.set(true),
            _ => {
                if let Some(at) = cursor.position() {
                    self.window_pointer_moved(at);
                }
                match event {
                    Event::Mouse(mouse::Event::ButtonPressed(_)) if cursor.is_over(bounds) => {
                        self.drag_released.set(false);
                    }
                    // Over the canvas or not; the app's listener then skips
                    // a release that reached the canvas (#3976).
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                        self.mark_drag_released();
                    }
                    _ => {}
                }
            }
        }
    }

    /// Record `event`, then return the event and cursor the canvas handles
    /// in its place: once the view moved, the next redraw is a move of the
    /// pointer held inside the canvas.
    pub fn intake<'e>(
        &self,
        event: &'e Event,
        cursor: mouse::Cursor,
        bounds: Rectangle,
    ) -> (Cow<'e, Event>, mouse::Cursor) {
        self.observe_event(event, cursor, bounds);
        match self.replayed(event, cursor, bounds) {
            Some((replayed, cursor)) => (Cow::Owned(replayed), cursor),
            None => (Cow::Borrowed(event), cursor),
        }
    }

    /// The pointer moved to `at` (window coordinates).
    pub fn window_pointer_moved(&self, at: Point) {
        self.pointer.set(Some(at));
        self.left_window.set(false);
    }

    /// The pointer left the window; the last pointer stays.
    pub fn window_left(&self) {
        self.left_window.set(true);
    }

    /// A click or Esc with the pointer outside the window stops the pan
    /// that pointer left running.
    pub fn stop_outside_window(&self) {
        if self.left_window.get() {
            self.forget_pointer();
        }
    }

    /// Forget the pointer: the focus left or a dialog covers the canvas.
    pub fn forget_pointer(&self) {
        self.pointer.set(None);
        self.left_window.set(false);
    }

    /// Where the pointer is relative to the canvas, from its last event and
    /// the pointer listener.
    pub fn pointer(&self) -> Option<EdgePointer> {
        let (at, bounds) = (self.pointer.get()?, self.bounds.get()?);
        Some(EdgePointer {
            at: Point::new(at.x - bounds.x, at.y - bounds.y),
            size: bounds.size(),
        })
    }

    pub fn has_left_window(&self) -> bool {
        self.left_window.get()
    }

    /// The app moved the view under the pointer.
    pub fn mark_view_moved(&self) {
        self.view_moved.set(true);
    }

    /// The app moved a widget-held camera by `(dx, dy)` canvas pixels; the
    /// canvas applies it at its next event.
    pub fn owe_pan(&self, dx: f32, dy: f32) {
        let (x, y) = self.owed_pan.get();
        self.owed_pan.set((x + dx, y + dy));
        self.view_moved.set(true);
    }

    /// The pan owed and not yet taken.
    pub fn owed_pan(&self) -> (f32, f32) {
        self.owed_pan.get()
    }

    /// Take the owed pan; `None` when nothing is owed.
    pub fn take_owed_pan(&self) -> Option<(f32, f32)> {
        let owed = self.owed_pan.replace((0.0, 0.0));
        (owed != (0.0, 0.0)).then_some(owed)
    }

    /// A widget-held drag is in flight (a box select, a footprint drag).
    pub fn set_dragging(&self, dragging: bool) {
        self.dragging.set(dragging);
    }

    /// The left button came up, wherever the pointer was: a drag this
    /// canvas may not have seen end no longer pans.
    pub fn mark_drag_released(&self) {
        self.drag_released.set(true);
    }

    /// Whether a drag `live` by the app's reading, or one the canvas
    /// writes, is held with no release seen since its press.
    pub fn drag_held(&self, live: bool) -> bool {
        (live || self.dragging.get()) && !self.drag_released.get()
    }

    pub fn is_dragging(&self) -> bool {
        self.drag_held(false)
    }

    /// The cursor what follows the pointer is drawn at: while `armed`, a
    /// pointer off the canvas is held at its edge.
    pub fn drawn_cursor(
        &self,
        cursor: mouse::Cursor,
        bounds: Rectangle,
        armed: bool,
    ) -> mouse::Cursor {
        if !armed {
            return cursor;
        }
        match cursor.position().or(self.pointer.get()) {
            Some(at) if !bounds.contains(at) => mouse::Cursor::Available(clamp_into(bounds, at)),
            _ => cursor,
        }
    }

    /// The pointer move a redraw stands for once the view moved under the
    /// pointer, held inside `bounds`, and the cursor it is at.
    fn replayed(
        &self,
        event: &Event,
        cursor: mouse::Cursor,
        bounds: Rectangle,
    ) -> Option<(Event, mouse::Cursor)> {
        if !matches!(
            event,
            Event::Window(iced::window::Event::RedrawRequested(_))
        ) || !self.view_moved.get()
        {
            return None;
        }
        self.view_moved.set(false);
        let at = self.pointer.get().or(cursor.position())?;
        let position = clamp_into(bounds, at);
        Some((
            Event::Mouse(mouse::Event::CursorMoved { position }),
            mouse::Cursor::Available(position),
        ))
    }
}

/// The width of the band at each edge, in logical pixels: two lines of body
/// text, so it follows the type scale rather than a fixed size. Every
/// canvas (sheet, board, symbol, footprint) reads this one value.
pub fn band_px() -> f32 {
    crate::styles::TypeScale::DEFAULT.body * 2.0
}

impl super::CanvasSlot {
    /// Move the sheet on screen by `(dx, dy)` canvas pixels, as a
    /// right-button drag does.
    pub fn pan_view(&self, dx: f32, dy: f32) {
        self.camera_mut().pan(dx, dy);
    }
}

impl super::CanvasState {
    /// A box select is being dragged out.
    pub(in crate::canvas) fn is_box_selecting(&self) -> bool {
        self.select_drag_start.is_some()
            && self.select_drag_end.is_some()
            && !self.click_on_selected
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: Size = Size {
        width: 800.0,
        height: 600.0,
    };

    fn redraw() -> Event {
        Event::Window(iced::window::Event::RedrawRequested(
            iced::time::Instant::now(),
        ))
    }

    #[test]
    fn a_moved_view_replays_the_pointer_once_at_the_next_redraw() {
        let link = EdgePanLink::default();
        let bounds = Rectangle::with_size(SIZE);
        let cursor = mouse::Cursor::Available(Point::new(5.0, 6.0));
        assert!(link.replayed(&redraw(), cursor, bounds).is_none());
        link.mark_view_moved();
        let moved = Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(5.0, 6.0),
        });
        assert!(
            link.replayed(&moved, cursor, bounds).is_none(),
            "only a redraw replays"
        );
        assert!(matches!(
            link.replayed(&redraw(), cursor, bounds),
            Some((Event::Mouse(mouse::Event::CursorMoved { position }), _)) if position == Point::new(5.0, 6.0)
        ));
        assert!(link.replayed(&redraw(), cursor, bounds).is_none());
    }

    /// #3496: a pointer past the edge is replayed held at the edge, so a
    /// ghost never lands off the canvas.
    #[test]
    fn a_replayed_pointer_past_the_edge_is_held_inside_the_canvas() {
        let link = EdgePanLink::default();
        let bounds = Rectangle::new(Point::new(100.0, 50.0), SIZE);
        let over_the_dock = Point::new(1_100.0, 300.0);
        let cursor = mouse::Cursor::Available(over_the_dock);
        link.mark_view_moved();
        let redraw = redraw();
        let (event, cursor) = link.intake(&redraw, cursor, bounds);
        let held = Point::new(899.0, 300.0);
        assert!(matches!(
            &*event,
            Event::Mouse(mouse::Event::CursorMoved { position }) if *position == held
        ));
        assert_eq!(cursor, mouse::Cursor::Available(held));
        assert!(cursor.is_over(bounds), "the canvas reads it as its own");
        let pointer = link.pointer().expect("the pointer");
        assert_eq!(pointer.at, Point::new(1_000.0, 250.0), "canvas pixels");
        assert_eq!(pointer.clamped(), Point::new(799.0, 250.0));
    }

    #[test]
    fn an_owed_pan_adds_up_and_is_taken_once() {
        let link = EdgePanLink::default();
        assert_eq!(link.take_owed_pan(), None);
        link.owe_pan(-3.0, 0.0);
        link.owe_pan(-2.0, 1.0);
        assert_eq!(link.take_owed_pan(), Some((-5.0, 1.0)));
        assert_eq!(link.take_owed_pan(), None);
    }

    /// The focus leaving drops the pointer, though the cursor still reads
    /// where it last was.
    #[test]
    fn losing_the_focus_forgets_the_pointer() {
        let link = EdgePanLink::default();
        let bounds = Rectangle::with_size(SIZE);
        let cursor = mouse::Cursor::Available(Point::new(799.0, 300.0));
        let moved = Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(799.0, 300.0),
        });
        link.observe_event(&moved, cursor, bounds);
        assert_eq!(link.pointer().map(|p| p.at), Some(Point::new(799.0, 300.0)));
        link.observe_event(
            &Event::Window(iced::window::Event::Unfocused),
            cursor,
            bounds,
        );
        assert_eq!(link.pointer(), None);
    }

    /// #3496 (Caner, 2026-12-03): the pointer leaving the window keeps the
    /// last pointer, so the pan goes on at the speed it had, until the
    /// pointer comes back or a click or Esc outside stops it.
    #[test]
    fn leaving_the_window_keeps_the_last_pointer_until_a_click_outside() {
        let link = EdgePanLink::default();
        let bounds = Rectangle::with_size(SIZE);
        let at_the_edge = Point::new(820.0, 300.0);
        let moved = Event::Mouse(mouse::Event::CursorMoved {
            position: at_the_edge,
        });
        link.observe_event(&moved, mouse::Cursor::Available(at_the_edge), bounds);
        link.observe_event(
            &Event::Mouse(mouse::Event::CursorLeft),
            mouse::Cursor::Unavailable,
            bounds,
        );
        assert!(link.has_left_window());
        assert_eq!(link.pointer().map(|p| p.at), Some(at_the_edge));
        link.stop_outside_window();
        assert_eq!(link.pointer(), None, "a click outside stops it");

        link.window_pointer_moved(at_the_edge);
        link.window_left();
        link.window_pointer_moved(Point::new(400.0, 300.0));
        link.stop_outside_window();
        assert!(
            link.pointer().is_some(),
            "back in the window: a click is a click"
        );
    }

    /// A pointer over a dock panel next to the canvas is still the pointer.
    #[test]
    fn a_pointer_off_the_canvas_is_kept_in_canvas_pixels() {
        let link = EdgePanLink::default();
        let bounds = Rectangle::new(Point::new(200.0, 40.0), SIZE);
        let over_the_dock = Point::new(1_200.0, 300.0);
        let moved = Event::Mouse(mouse::Event::CursorMoved {
            position: over_the_dock,
        });
        link.observe_event(&moved, mouse::Cursor::Available(over_the_dock), bounds);
        let pointer = link.pointer().expect("kept off the canvas");
        assert_eq!(pointer.at, Point::new(1_000.0, 260.0));
        assert_eq!(pointer.size, SIZE);
    }

    /// A release seen anywhere ends a drag; the next press on the canvas
    /// starts a new one.
    #[test]
    fn a_release_ends_a_drag_until_the_next_press_on_the_canvas() {
        let link = EdgePanLink::default();
        let bounds = Rectangle::with_size(SIZE);
        link.set_dragging(true);
        assert!(link.is_dragging());
        link.mark_drag_released();
        assert!(!link.is_dragging());
        assert!(!link.drag_held(true), "a drag the app reads ends too");
        let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let off = mouse::Cursor::Available(Point::new(900.0, 10.0));
        link.observe_event(&press, off, bounds);
        assert!(
            !link.is_dragging(),
            "a press off the canvas is not its drag"
        );
        let on = mouse::Cursor::Available(Point::new(100.0, 10.0));
        link.observe_event(&press, on, bounds);
        assert!(link.is_dragging());
    }

    #[test]
    fn an_armed_canvas_draws_a_pointer_past_its_edge_at_the_edge() {
        let link = EdgePanLink::default();
        let bounds = Rectangle::with_size(SIZE);
        let off = mouse::Cursor::Available(Point::new(950.0, -20.0));
        assert_eq!(link.drawn_cursor(off, bounds, false), off, "nothing armed");
        assert_eq!(
            link.drawn_cursor(off, bounds, true),
            mouse::Cursor::Available(Point::new(799.0, 0.0))
        );
        let on = mouse::Cursor::Available(Point::new(10.0, 10.0));
        assert_eq!(link.drawn_cursor(on, bounds, true), on);
    }
}
