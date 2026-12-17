//! The edge pan's pointer listener (#3496): while panning is possible, the
//! main window's pointer moves, its leaving, button presses, key presses
//! and the left releases the canvas may not see reach the app whatever
//! widget is under the pointer.
//! A dock panel or an overlay may take a move from the canvas; this
//! listener still sees it, so the pan carries on over them, with no change
//! to the widget toolkit.

use iced::keyboard::{self, key::Named};
use iced::{Event, Point, Subscription, Task, mouse};

use super::text_focus;
use crate::app::{Message, Signex};
use crate::canvas::CanvasEvent;

/// What the listener passes on from one window event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindowInput {
    /// The pointer moved to this point, in window coordinates.
    PointerMoved(Point),
    /// The pointer left the window.
    PointerLeft,
    /// Any mouse button went down.
    ButtonPressed,
    /// The left button came up.
    LeftButtonReleased,
    EscapePressed,
    /// Any other key went down.
    KeyPressed,
}

impl WindowInput {
    /// The input `event` is to the edge pan, if any.
    pub fn from_event(event: &Event) -> Option<Self> {
        match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                Some(Self::PointerMoved(*position))
            }
            Event::Mouse(mouse::Event::CursorLeft) => Some(Self::PointerLeft),
            Event::Mouse(mouse::Event::ButtonPressed(_)) => Some(Self::ButtonPressed),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                Some(Self::LeftButtonReleased)
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, .. }) => {
                Some(if *key == keyboard::Key::Named(Named::Escape) {
                    Self::EscapePressed
                } else {
                    Self::KeyPressed
                })
            }
            _ => None,
        }
    }

    /// Whether the listener passes this input on, seen in `window` with
    /// `status`. The canvas marks every left release it sees, and a release
    /// no widget took in the main window reached the canvas there, so only
    /// a release taken first or seen in another window is passed on (#3976).
    pub fn is_passed_on(
        self,
        status: iced::event::Status,
        window: iced::window::Id,
        main: Option<iced::window::Id>,
    ) -> bool {
        match self {
            Self::LeftButtonReleased => {
                status == iced::event::Status::Captured || main != Some(window)
            }
            _ => true,
        }
    }
}

/// The edge pan's messages from outside a canvas.
#[derive(Debug, Clone)]
pub enum EdgePanMsg {
    /// The listener saw `input` in `window`.
    WindowInputSeen {
        window: iced::window::Id,
        input: WindowInput,
    },
    /// The focus probe ran: whether a text input has the keyboard.
    TextFocusProbed(bool),
}

impl Signex {
    /// The pointer listener, only while panning is possible.
    pub(crate) fn edge_pan_pointer_subscription(&self) -> Subscription<Message> {
        if self.edge_pan_armed_surface().is_none() {
            return Subscription::none();
        }
        iced::event::listen_raw(|event, status, window| {
            Some((WindowInput::from_event(&event)?, status, window))
        })
        .with(self.ui_state.main_window_id)
        .filter_map(|(main, (input, status, window))| {
            input
                .is_passed_on(status, window, main)
                .then_some(Message::CanvasEvent(CanvasEvent::EdgePan(
                    EdgePanMsg::WindowInputSeen { window, input },
                )))
        })
    }

    pub(crate) fn dispatch_edge_pan_message(&mut self, msg: EdgePanMsg) -> Task<Message> {
        match msg {
            EdgePanMsg::WindowInputSeen { window, input } => {
                self.edge_pan_window_input(window, input)
            }
            EdgePanMsg::TextFocusProbed(focused) => {
                self.interaction_state.edge_pan_text_focused = focused;
                Task::none()
            }
        }
    }

    /// Pass `input` from `window` to the link of the canvas the edge pan
    /// works on. Only the main window's canvases pan, so only its pointer
    /// counts; a click or Esc in any window stops a pan the pointer left
    /// running outside the main one.
    fn edge_pan_window_input(&self, window: iced::window::Id, input: WindowInput) -> Task<Message> {
        let in_main = self.ui_state.main_window_id == Some(window);
        let Some(link) = self
            .edge_pan_surface()
            .and_then(|surface| self.edge_pan_link(surface))
        else {
            return Task::none();
        };
        match input {
            WindowInput::PointerMoved(at) if in_main => link.window_pointer_moved(at),
            WindowInput::PointerLeft if in_main => link.window_left(),
            WindowInput::PointerMoved(_) | WindowInput::PointerLeft => {}
            WindowInput::LeftButtonReleased => link.mark_drag_released(),
            // A click or Esc may move the keyboard focus too.
            WindowInput::ButtonPressed | WindowInput::EscapePressed => {
                link.stop_outside_window();
                return text_focus::probe();
            }
            WindowInput::KeyPressed => return text_focus::probe(),
        }
        Task::none()
    }
}
