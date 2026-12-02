//! Zoom and pan of a read-only preview, held in the model per preview: the
//! Components panel previews and the document viewer (#3071). A view is
//! relative to the preview's fit, so it survives a resize and needs no
//! drawing data to update. The canvases only report gestures.

use iced::advanced::mouse::{Click, click::Kind};
use iced::widget::canvas::Action;
use iced::{Point, Rectangle, Vector, mouse};

use crate::canvas::{Camera, WheelMode};

/// Lowest zoom relative to the fit.
const MIN_ZOOM: f32 = 0.125;
/// Highest zoom relative to the fit.
pub(crate) const MAX_ZOOM: f32 = 32.0;
/// Pixels of a smooth-scroll delta that count as one wheel notch.
const PIXELS_PER_NOTCH: f32 = 50.0;

/// What the user did on a preview. Points are in the preview's own box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PreviewGesture {
    WheelScrolled { anchor: Point, notches: f32 },
    Pinched { anchor: Point, delta: f32 },
    Dragged(Vector),
    FitRequested,
}

/// One preview's view on top of its fit: `screen = fitted * zoom + pan`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PreviewView {
    zoom: f32,
    pan: Vector,
}

impl Default for PreviewView {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            pan: Vector::new(0.0, 0.0),
        }
    }
}

impl PreviewView {
    /// Zoom relative to the fit; `1.0` is fitted.
    #[cfg(test)]
    pub(crate) fn zoom(self) -> f32 {
        self.zoom
    }

    /// The camera `(scale, offset)` this view makes of a fitted camera.
    pub fn place(self, scale: f32, offset: Point) -> (f32, Point) {
        (
            scale * self.zoom,
            Point::new(
                offset.x * self.zoom + self.pan.x,
                offset.y * self.zoom + self.pan.y,
            ),
        )
    }

    /// Zoomed by `factor`, keeping the point under `anchor` where it is.
    pub(crate) fn zoomed_about(self, anchor: Point, factor: f32) -> Self {
        if !factor.is_finite() || factor <= 0.0 {
            return self;
        }
        let zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let applied = zoom / self.zoom;
        Self {
            zoom,
            pan: Vector::new(
                anchor.x - (anchor.x - self.pan.x) * applied,
                anchor.y - (anchor.y - self.pan.y) * applied,
            ),
        }
    }

    pub(crate) fn after(self, gesture: PreviewGesture, zoom_step: f32) -> Self {
        match gesture {
            PreviewGesture::WheelScrolled { anchor, notches } => {
                self.zoomed_about(anchor, Camera::zoom_factor_for_scroll(zoom_step, notches))
            }
            PreviewGesture::Pinched { anchor, delta } => {
                self.zoomed_about(anchor, Camera::pinch_factor(delta))
            }
            PreviewGesture::Dragged(delta) => Self {
                pan: self.pan + delta,
                ..self
            },
            PreviewGesture::FitRequested => Self::default(),
        }
    }
}

/// The pointer state of a gesture in progress (widget state: it is input
/// being read, not a view of the part).
#[derive(Default)]
pub(crate) struct GestureInput {
    /// Last cursor position while a drag-pan is running.
    pan_from: Option<Point>,
    /// Ctrl/Cmd state from the last modifiers event.
    is_ctrl_held: bool,
    last_click: Option<Click>,
}

impl GestureInput {
    /// The gesture `event` makes. Under the Scroll wheel preference a plain
    /// wheel is left to the panel around the preview.
    pub(crate) fn read(
        &mut self,
        event: &iced::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        wheel_mode: WheelMode,
    ) -> Option<Action<PreviewGesture>> {
        if let iced::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(mods)) = event {
            self.is_ctrl_held = mods.command();
            return None;
        }
        let iced::Event::Mouse(event) = event else {
            return None;
        };
        match event {
            mouse::Event::WheelScrolled { delta } => {
                if wheel_mode == WheelMode::Scroll && !self.is_ctrl_held {
                    return None;
                }
                let anchor = cursor.position_in(bounds)?;
                let notches = match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => *y / PIXELS_PER_NOTCH,
                };
                if notches == 0.0 || !notches.is_finite() {
                    return None;
                }
                let gesture = PreviewGesture::WheelScrolled { anchor, notches };
                Some(Action::publish(gesture).and_capture())
            }
            mouse::Event::PinchGesture { delta } => {
                let anchor = cursor.position_in(bounds)?;
                let gesture = PreviewGesture::Pinched {
                    anchor,
                    delta: *delta,
                };
                Some(Action::publish(gesture).and_capture())
            }
            mouse::Event::ButtonPressed(mouse::Button::Left) => {
                let at = cursor.position_in(bounds)?;
                let click = Click::new(at, mouse::Button::Left, self.last_click);
                self.last_click = Some(click);
                if click.kind() == Kind::Double {
                    self.pan_from = None;
                    return Some(Action::publish(PreviewGesture::FitRequested).and_capture());
                }
                self.pan_from = cursor.position();
                Some(Action::capture())
            }
            mouse::Event::CursorMoved { .. } => {
                let last = self.pan_from?;
                let position = drag_position(cursor)?;
                self.pan_from = Some(position);
                let delta = Vector::new(position.x - last.x, position.y - last.y);
                Some(Action::publish(PreviewGesture::Dragged(delta)).and_capture())
            }
            mouse::Event::ButtonReleased(_) => {
                self.pan_from.take()?;
                Some(Action::capture())
            }
            mouse::Event::CursorLeft => {
                self.pan_from = None;
                None
            }
            _ => None,
        }
    }

    pub(crate) fn interaction(
        &self,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.pan_from.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::None
        }
    }
}

/// Where a drag-pan's pointer is, in the same space as the press that
/// started it: the widget cursor, which a scrolled pane shifts by its scroll
/// offset, never the event's window position, which it does not. Observed,
/// so a drag over a scrollbar or a layer above keeps going.
pub(crate) fn drag_position(cursor: mouse::Cursor) -> Option<Point> {
    cursor.observe().position()
}
