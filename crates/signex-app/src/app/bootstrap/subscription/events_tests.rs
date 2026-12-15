//! #3968: the mouse listeners make a message only for what they use. A
//! message that does nothing still costs an update, a view and a frame:
//! every release, wheel step or key used to make one.

use iced::event::Status;
use iced::mouse::{Button, Event as Mouse, ScrollDelta};
use iced::{Event, Point};

use super::{idle_mouse, modal_drag_mouse};
use crate::app::{ContextMenuMsg, Message, OverlayMsg, UiMsg};

fn window() -> iced::window::Id {
    iced::window::Id::unique()
}

fn resized() -> Event {
    Event::Window(iced::window::Event::Resized(iced::Size::new(800.0, 600.0)))
}

fn key() -> Event {
    Event::Keyboard(iced::keyboard::Event::ModifiersChanged(
        iced::keyboard::Modifiers::SHIFT,
    ))
}

#[test]
fn the_idle_mouse_makes_a_message_only_for_a_move_and_a_left_press() {
    let moved = Event::Mouse(Mouse::CursorMoved {
        position: Point::new(12.0, 34.0),
    });
    assert!(matches!(
        idle_mouse(moved.clone(), Status::Ignored, window()),
        Some(Message::Ui(UiMsg::DragMove(x, y))) if (x, y) == (12.0, 34.0)
    ));
    let pressed = Event::Mouse(Mouse::ButtonPressed(Button::Left));
    assert!(matches!(
        idle_mouse(pressed.clone(), Status::Ignored, window()),
        Some(Message::ContextMenu(ContextMenuMsg::Close))
    ));
    for event in [
        Event::Mouse(Mouse::ButtonReleased(Button::Left)),
        Event::Mouse(Mouse::ButtonPressed(Button::Right)),
        Event::Mouse(Mouse::WheelScrolled {
            delta: ScrollDelta::Lines { x: 0.0, y: 1.0 },
        }),
        Event::Mouse(Mouse::CursorLeft),
        resized(),
        key(),
    ] {
        assert!(
            idle_mouse(event.clone(), Status::Ignored, window()).is_none(),
            "{event:?}"
        );
    }
    // What a widget took is not the listener's, as with `event::listen`.
    for event in [moved, pressed] {
        assert!(idle_mouse(event, Status::Captured, window()).is_none());
    }
}

#[test]
fn a_modal_drag_makes_a_message_only_for_a_move_and_the_release() {
    let moved = Event::Mouse(Mouse::CursorMoved {
        position: Point::new(5.0, 6.0),
    });
    assert!(matches!(
        modal_drag_mouse(moved, Status::Ignored, window()),
        Some(Message::Ui(UiMsg::DragMove(x, y))) if (x, y) == (5.0, 6.0)
    ));
    let released = Event::Mouse(Mouse::ButtonReleased(Button::Left));
    assert!(matches!(
        modal_drag_mouse(released.clone(), Status::Ignored, window()),
        Some(Message::Overlay(OverlayMsg::ModalDragEnd))
    ));
    assert!(modal_drag_mouse(released, Status::Captured, window()).is_none());
    for event in [
        Event::Mouse(Mouse::ButtonPressed(Button::Left)),
        resized(),
        key(),
    ] {
        assert!(
            modal_drag_mouse(event.clone(), Status::Ignored, window()).is_none(),
            "{event:?}"
        );
    }
}
