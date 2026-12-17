//! Subscriptions about windows and the app: which window has focus, files
//! dropped on a window, the macOS system menu bar's build failures, and
//! quit requests.

use iced::Subscription;

use crate::app::handlers::canvas::ends_held_resume_esc;
use crate::app::handlers::editing_commands::net_color_palette::is_pointer_press;
use crate::app::{ContextMenuMsg, GerberViewerMsg, InputMsg, Message, NetColorMsg, WindowMsg};

/// Which window has focus: the system menu bar acts on it.
pub(super) fn window_focus() -> Subscription<Message> {
    iced::event::listen_with(|event, _status, window| match event {
        iced::Event::Window(iced::window::Event::Focused) => {
            Some(Message::Window(WindowMsg::WindowFocused(window)))
        }
        iced::Event::Window(iced::window::Event::Unfocused) => {
            Some(Message::Window(WindowMsg::WindowUnfocused(window)))
        }
        _ => None,
    })
}

/// Per-window events, each with its window id: moved, OS scale changed
/// (another screen, or the system setting, #1887), and the fullscreen flag
/// changed (the fork's `ModeChanged`, one per change, #2256).
pub(super) fn window_events() -> Subscription<Message> {
    iced::window::events().filter_map(|(id, event)| window_event_message(id, event))
}

/// The message one [`window_events`] event becomes, if any.
fn window_event_message(id: iced::window::Id, event: iced::window::Event) -> Option<Message> {
    match event {
        iced::window::Event::Moved(_) => Some(Message::Window(WindowMsg::WindowMoved(id))),
        iced::window::Event::Rescaled(scale) => {
            Some(Message::Window(WindowMsg::WindowScaleChanged(id, scale)))
        }
        iced::window::Event::ModeChanged { fullscreen, .. } => Some(Message::Window(
            WindowMsg::WindowFullscreenChanged(id, fullscreen),
        )),
        _ => None,
    }
}

/// Presses in any window while a net colour chooser is open, so one outside
/// the palette window closes it. Captured presses count.
pub(super) fn net_color_chooser_presses(is_open: bool) -> Subscription<Message> {
    if !is_open {
        return Subscription::none();
    }
    iced::event::listen_with(|event, _status, window| {
        is_pointer_press(&event).then_some(Message::NetColor(NetColorMsg::PressedInWindow(window)))
    })
}

/// The end of a Components panel column resize, while one is in progress:
/// a release anywhere, captured or not, or the window losing the pointer
/// (#3236). The table's own `on_release` only sees releases over the
/// table.
pub(super) fn column_resize_end(is_resizing: bool) -> Subscription<Message> {
    if !is_resizing {
        return Subscription::none();
    }
    iced::event::listen_with(|event, _status, _window| {
        crate::panels::components_panel::table::ends_column_resize(&event).then_some(
            Message::Library(crate::library::LibraryMessage::ComponentsTable(
                crate::library::messages::ComponentsTableMsg::ResizeEnded,
            )),
        )
    })
}

/// The end of a header or group chip press, while one is held: the same
/// events that end a resize, since the release may land anywhere.
pub(super) fn table_drag_end(is_dragging: bool) -> Subscription<Message> {
    if !is_dragging {
        return Subscription::none();
    }
    iced::event::listen_with(|event, _status, _window| {
        crate::panels::components_panel::table::ends_column_resize(&event).then_some(
            Message::Library(crate::library::LibraryMessage::ComponentsTable(
                crate::library::messages::ComponentsTableMsg::DragEnded,
            )),
        )
    })
}

/// The end of the Esc press that resumed a dimension, while it is held.
/// Captured events count: a widget taking the release must not leave it held.
pub(super) fn held_escape_end(is_held: bool) -> Subscription<Message> {
    if !is_held {
        return Subscription::none();
    }
    iced::event::listen_with(|event, _status, _window| {
        ends_held_resume_esc(&event).then_some(Message::Input(InputMsg::HeldEscapeEnded))
    })
}

/// The tick that opens and closes a right-click menu's submenu on hover,
/// while a menu that has one is open.
pub(super) fn submenu_hover_tick(is_menu_open: bool) -> Subscription<Message> {
    if !is_menu_open {
        return Subscription::none();
    }
    iced::time::every(std::time::Duration::from_millis(50))
        .map(|_| Message::ContextMenu(ContextMenuMsg::SubmenuTickHover))
}

/// Files dragged over and dropped on any window (mockup rows 193 and 193f):
/// the Gerber Viewer counts them while they hover and opens them once they
/// land. Captured events count: a widget under the pointer must not keep a
/// drop from the app.
pub(super) fn file_drops() -> Subscription<Message> {
    iced::event::listen_with(|event, _status, window| {
        let iced::Event::Window(event) = event else {
            return None;
        };
        let msg = match event {
            iced::window::Event::FileHovered(path) => GerberViewerMsg::FileHovered(path),
            iced::window::Event::FileDropped(path) => GerberViewerMsg::FileDropped { window, path },
            iced::window::Event::FilesHoveredLeft => GerberViewerMsg::FilesHoverLeft,
            _ => return None,
        };
        Some(Message::GerberViewer(msg))
    })
}

/// A system menu bar that could not be built, with the reason; never fires
/// off macOS.
pub(super) fn native_menu_failures() -> Subscription<Message> {
    iced::system::menu_failures().map(|reason| Message::Window(WindowMsg::NativeMenuFailed(reason)))
}

/// Quit requests from the system (macOS only). Always subscribed: with no
/// listener the runtime answers a request "quit" at once, which would skip
/// the unsaved-changes guard.
pub(super) fn quit_requests() -> Subscription<Message> {
    iced::system::quit_requests().map(|()| Message::Window(WindowMsg::QuitRequested))
}

/// One subscription that runs while a branch switch's checkout runs (#3076).
/// The checkout's subscription is built from [`CHECKOUT_INPUTS`] only, so
/// what it listens to is this list: none is a keyboard, pointer, timer or
/// poll input, and a test pins the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CheckoutInput {
    /// The agent listener: its requests are answered with a refusal.
    AgentListener,
    /// Which window has focus.
    WindowFocus,
    /// The system's quit request (held until the checkout reports back).
    QuitRequests,
    /// A window's close button (held until the checkout reports back).
    CloseRequests,
    /// A window that closed.
    ClosedWindows,
    /// A window's new size.
    Resizes,
    /// A window moved, its scale changed or its fullscreen flag changed.
    WindowEvents,
}

/// Everything the app listens to while a checkout runs, in order.
pub(super) const CHECKOUT_INPUTS: [CheckoutInput; 7] = [
    CheckoutInput::AgentListener,
    CheckoutInput::WindowFocus,
    CheckoutInput::QuitRequests,
    CheckoutInput::CloseRequests,
    CheckoutInput::ClosedWindows,
    CheckoutInput::Resizes,
    CheckoutInput::WindowEvents,
];

/// The only subscriptions while a branch switch's checkout runs: one per
/// entry of [`CHECKOUT_INPUTS`], so nothing the person types or points at,
/// and no timer or poll, reaches the app until the checkout reports back
/// (`app::branch_checkout`).
pub(super) fn during_checkout(agent_listener: Subscription<Message>) -> Subscription<Message> {
    let mut agent = Some(agent_listener);
    Subscription::batch(CHECKOUT_INPUTS.map(|input| checkout_input(input, &mut agent)))
}

fn checkout_input(
    input: CheckoutInput,
    agent: &mut Option<Subscription<Message>>,
) -> Subscription<Message> {
    match input {
        CheckoutInput::AgentListener => agent.take().unwrap_or_else(Subscription::none),
        CheckoutInput::WindowFocus => window_focus(),
        CheckoutInput::QuitRequests => quit_requests(),
        CheckoutInput::CloseRequests => iced::window::close_requests()
            .map(|id| Message::Window(WindowMsg::WindowCloseRequested(id))),
        CheckoutInput::ClosedWindows => iced::window::close_events()
            .map(|id| Message::Window(WindowMsg::SecondaryWindowClosed(id))),
        CheckoutInput::Resizes => iced::window::resize_events().map(|(id, size)| {
            Message::Window(WindowMsg::WindowResizedFor(id, size.width, size.height))
        }),
        CheckoutInput::WindowEvents => window_events(),
    }
}

#[cfg(test)]
mod checkout_input_tests {
    use super::{CHECKOUT_INPUTS, CheckoutInput};

    /// The checkout's subscriptions are exactly these: the agent listener
    /// and window events. A new entry (a keyboard, pointer, timer or poll
    /// input) fails this test until it is added here, on purpose; the kinds
    /// a checkout must never listen to are not variants of `CheckoutInput`.
    #[test]
    fn the_checkout_listens_to_the_agent_and_window_events_only() {
        assert_eq!(
            CHECKOUT_INPUTS,
            [
                CheckoutInput::AgentListener,
                CheckoutInput::WindowFocus,
                CheckoutInput::QuitRequests,
                CheckoutInput::CloseRequests,
                CheckoutInput::ClosedWindows,
                CheckoutInput::Resizes,
                CheckoutInput::WindowEvents,
            ]
        );
    }
}

#[cfg(test)]
mod window_event_message_tests {
    use iced::window::{Event, Id};

    use super::window_event_message;
    use crate::app::{Message, WindowMsg};

    fn mode_changed(maximized: bool, fullscreen: bool) -> Event {
        Event::ModeChanged {
            maximized,
            minimized: None,
            fullscreen,
        }
    }

    #[test]
    fn a_fullscreen_mode_change_becomes_the_fullscreen_flag() {
        let id = Id::unique();
        assert!(matches!(
            window_event_message(id, mode_changed(false, true)),
            Some(Message::Window(WindowMsg::WindowFullscreenChanged(got, true))) if got == id
        ));
    }

    #[test]
    fn a_maximize_without_fullscreen_reports_the_flag_cleared() {
        let id = Id::unique();
        assert!(matches!(
            window_event_message(id, mode_changed(true, false)),
            Some(Message::Window(WindowMsg::WindowFullscreenChanged(got, false))) if got == id
        ));
    }

    #[test]
    fn moves_and_rescales_still_map() {
        let id = Id::unique();
        assert!(matches!(
            window_event_message(id, Event::Moved(iced::Point::ORIGIN)),
            Some(Message::Window(WindowMsg::WindowMoved(got))) if got == id
        ));
        assert!(matches!(
            window_event_message(id, Event::Rescaled(2.0)),
            Some(Message::Window(WindowMsg::WindowScaleChanged(got, scale))) if got == id && scale == 2.0
        ));
    }

    #[test]
    fn an_unrelated_window_event_maps_to_nothing() {
        assert!(window_event_message(Id::unique(), Event::Focused).is_none());
    }
}
