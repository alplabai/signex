//! Zoom and pan of the Components panel previews, held in the model per
//! preview. A view is relative to the preview's fit, so it survives a resize
//! and needs no drawing data to update. The canvases only report gestures.

pub(crate) use crate::preview_gesture::GestureInput;
pub use crate::preview_gesture::{PreviewGesture, PreviewView};

/// Which preview of the details card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewPane {
    Symbol,
    Footprint,
}

/// The views of the card's two previews.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PreviewViews {
    pub symbol: PreviewView,
    pub footprint: PreviewView,
}

impl PreviewViews {
    pub fn of(&self, pane: PreviewPane) -> PreviewView {
        match pane {
            PreviewPane::Symbol => self.symbol,
            PreviewPane::Footprint => self.footprint,
        }
    }

    /// Apply `gesture` to `pane`'s view alone.
    pub fn apply(&mut self, pane: PreviewPane, gesture: PreviewGesture, zoom_step: f32) {
        let view = match pane {
            PreviewPane::Symbol => &mut self.symbol,
            PreviewPane::Footprint => &mut self.footprint,
        };
        *view = view.after(gesture, zoom_step);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{Message, Signex};
    use crate::canvas::WheelMode;
    use crate::library::messages::LibraryMessage;
    use crate::preview_gesture::MAX_ZOOM;
    use iced::widget::canvas::Action;
    use iced::{Point, Rectangle, mouse};

    const BOX: Rectangle = Rectangle {
        x: 0.0,
        y: 0.0,
        width: 200.0,
        height: 120.0,
    };
    const ANCHOR: Point = Point::new(40.0, 30.0);

    fn send(app: &mut Signex, pane: PreviewPane, gesture: PreviewGesture) {
        let _ = app.update(Message::Library(
            LibraryMessage::ComponentsPanelPreviewMoved(pane, gesture),
        ));
    }

    fn views(app: &Signex) -> PreviewViews {
        app.library.components_panel.preview_views
    }

    fn tick() -> PreviewGesture {
        PreviewGesture::WheelScrolled {
            anchor: ANCHOR,
            notches: 1.0,
        }
    }

    #[test]
    fn a_wheel_tick_over_the_footprint_preview_changes_its_zoom() {
        let (mut app, _boot) = Signex::new();
        send(&mut app, PreviewPane::Footprint, tick());
        assert!(views(&app).footprint.zoom() > 1.0);
    }

    #[test]
    fn each_preview_keeps_its_own_zoom() {
        let (mut app, _boot) = Signex::new();
        send(&mut app, PreviewPane::Footprint, tick());
        let footprint = views(&app).footprint;
        assert_eq!(views(&app).symbol, PreviewView::default());
        send(&mut app, PreviewPane::Symbol, tick());
        send(&mut app, PreviewPane::Symbol, tick());
        assert!(views(&app).symbol.zoom() > footprint.zoom());
        assert_eq!(views(&app).footprint, footprint);
    }

    #[test]
    fn fit_resets_only_its_own_preview() {
        let (mut app, _boot) = Signex::new();
        send(&mut app, PreviewPane::Footprint, tick());
        send(&mut app, PreviewPane::Symbol, tick());
        let symbol = views(&app).symbol;
        send(
            &mut app,
            PreviewPane::Footprint,
            PreviewGesture::FitRequested,
        );
        assert_eq!(views(&app).footprint, PreviewView::default());
        assert_eq!(views(&app).symbol, symbol);
    }

    #[test]
    fn a_zoom_keeps_the_point_under_the_cursor() {
        let (scale, offset) = (10.0, Point::new(25.0, 15.0));
        let world = Point::new((ANCHOR.x - offset.x) / scale, (ANCHOR.y - offset.y) / scale);
        let view = PreviewView::default().zoomed_about(ANCHOR, 1.5);
        let (zoomed, moved) = view.place(scale, offset);
        assert!((world.x * zoomed + moved.x - ANCHOR.x).abs() < 1e-3);
        assert!((world.y * zoomed + moved.y - ANCHOR.y).abs() < 1e-3);
    }

    #[test]
    fn the_zoom_stays_in_range_and_ignores_a_bad_factor() {
        let mut view = PreviewView::default();
        for _ in 0..40 {
            view = view.zoomed_about(ANCHOR, 2.0);
        }
        assert_eq!(view.zoom(), MAX_ZOOM);
        assert_eq!(view.zoomed_about(ANCHOR, f32::NAN), view);
        assert_eq!(view.zoomed_about(ANCHOR, 0.0), view);
    }

    fn wheel() -> iced::Event {
        iced::Event::Mouse(mouse::Event::WheelScrolled {
            delta: mouse::ScrollDelta::Lines { x: 0.0, y: 1.0 },
        })
    }

    fn published(action: Option<Action<PreviewGesture>>) -> Option<PreviewGesture> {
        action?.into_inner().0
    }

    #[test]
    fn the_wheel_follows_the_mouse_wheel_preference() {
        let over = mouse::Cursor::Available(ANCHOR);
        let mut input = GestureInput::default();
        assert!(matches!(
            published(input.read(&wheel(), BOX, over, WheelMode::Zoom)),
            Some(PreviewGesture::WheelScrolled { .. })
        ));
        assert!(
            input.read(&wheel(), BOX, over, WheelMode::Scroll).is_none(),
            "a plain wheel scrolls the panel"
        );
        let ctrl = if cfg!(target_os = "macos") {
            iced::keyboard::Modifiers::LOGO
        } else {
            iced::keyboard::Modifiers::CTRL
        };
        let held = iced::Event::Keyboard(iced::keyboard::Event::ModifiersChanged(ctrl));
        let _ = input.read(&held, BOX, over, WheelMode::Scroll);
        assert!(matches!(
            published(input.read(&wheel(), BOX, over, WheelMode::Scroll)),
            Some(PreviewGesture::WheelScrolled { .. })
        ));
    }

    #[test]
    fn a_double_click_asks_for_the_fit() {
        let over = mouse::Cursor::Available(ANCHOR);
        let press = iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        let release = iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        let mut input = GestureInput::default();
        assert_eq!(
            published(input.read(&press, BOX, over, WheelMode::Zoom)),
            None
        );
        let _ = input.read(&release, BOX, over, WheelMode::Zoom);
        assert_eq!(
            published(input.read(&press, BOX, over, WheelMode::Zoom)),
            Some(PreviewGesture::FitRequested)
        );
    }
}
