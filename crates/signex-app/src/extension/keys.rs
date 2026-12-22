//! Keys for the extension view that has the keyboard (#4151): the
//! full-window surface on screen, the extension panel under the pointer in
//! the main window, or the panel of the panel window a key was typed in.
//! The input router asks after the host's own key claims and before the
//! keymap; `docs/EXTENSION_API.md`, "Keys in a view", has the order.

use iced::keyboard;

use super::escape::{detached_key, escape_cx, shown_in_main};
use super::{DocumentReader, ExtensionHost, ExtensionMsg};
use crate::app::dispatch::input::InputTarget;
use crate::app::{Message, Signex};

/// A key press offered to [`ExtensionView::key_pressed`](super::ExtensionView::key_pressed).
/// Marked `#[non_exhaustive]` so it can grow; build one with [`Self::new`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct KeyPress {
    /// The key, with the keyboard layout applied: `Key::Named(Named::F2)`,
    /// `Key::Character("r")`.
    pub key: keyboard::Key,
    /// The modifiers held with it.
    pub modifiers: keyboard::Modifiers,
    /// Whether the press is the auto-repeat of a held key.
    pub repeat: bool,
}

impl KeyPress {
    /// A press of `key` with `modifiers` held, not a repeat.
    pub fn new(key: keyboard::Key, modifiers: keyboard::Modifiers) -> Self {
        Self {
            key,
            modifiers,
            repeat: false,
        }
    }

    /// The same press, as the auto-repeat of a held key when `repeat`.
    #[must_use]
    pub fn with_repeat(self, repeat: bool) -> Self {
        Self { repeat, ..self }
    }
}

impl ExtensionHost {
    /// The pointer entered the body of the extension panel `key`.
    pub(crate) fn pointer_entered(&mut self, key: &'static str) {
        self.pointer_panel = Some(key);
    }

    /// The pointer left the body of the extension panel `key`. An enter of
    /// another panel that came first stands.
    pub(crate) fn pointer_left(&mut self, key: &'static str) {
        if self.pointer_panel == Some(key) {
            self.pointer_panel = None;
        }
    }

    /// The extension panel whose body the pointer is over, by key.
    pub(crate) fn pointer_panel(&self) -> Option<&'static str> {
        self.pointer_panel
    }

    /// Forget the panel under the pointer once it is off screen: a panel
    /// hidden, closed or covered under the pointer sends no exit, and a
    /// later open must not take the keys the pointer left there. A docked
    /// panel under a full-window surface is not shown, so it is forgotten;
    /// a floating card stays shown over the surface and keeps its hover
    /// (the surface still takes the keys first).
    pub(super) fn forget_pointer_off_screen(&mut self) {
        let on_screen = self
            .pointer_panel
            .is_some_and(|key| self.shown.panels.contains(&key));
        if !on_screen {
            self.pointer_panel = None;
        }
    }
}

impl Signex {
    /// The message the extension view that has the keyboard in `target`
    /// sends for `press`; `None` when no view has it or the view leaves the
    /// key to the keymap.
    pub(crate) fn extension_view_key(
        &self,
        target: InputTarget,
        window: iced::window::Id,
        press: &KeyPress,
    ) -> Option<Message> {
        extension_view_key(self, target, window, press)
    }
}

fn extension_view_key(
    app: &Signex,
    target: InputTarget,
    window: iced::window::Id,
    press: &KeyPress,
) -> Option<Message> {
    let answer = match target {
        InputTarget::Main => main_window_key(app, press),
        InputTarget::DetachedPanel => detached_panel_key(app, window, press),
        InputTarget::UndockedTab | InputTarget::DetachedModal(_) | InputTarget::ComponentEditor => {
            None
        }
    };
    answer.map(Message::Extension)
}

/// The answer of the full-window surface on screen, or, with none, of the
/// shown panel under the pointer. A dialog, card or menu open over the
/// window keeps the key from both.
fn main_window_key(app: &Signex, press: &KeyPress) -> Option<ExtensionMsg> {
    if app.escape_overlay_message().is_some() {
        return None;
    }
    if let Some(kind) = app.full_window_surface() {
        // The surface reads the open documents, as it does when drawn.
        let cx = escape_cx(app).with_documents(DocumentReader::of(app));
        return app
            .extensions
            .full_window_answer(kind, cx, |view, cx| view.key_pressed(cx, press));
    }
    let key = app.extensions.pointer_panel()?;
    if !shown_in_main(app)(key) {
        return None;
    }
    app.extensions.panel_answer(
        escape_cx(app),
        |asked| asked == key,
        |view, cx| view.key_pressed(cx, press),
    )
}

/// The answer of the extension panel detached into `window`.
fn detached_panel_key(
    app: &Signex,
    window: iced::window::Id,
    press: &KeyPress,
) -> Option<ExtensionMsg> {
    let key = detached_key(app.ui_state.windows.get(&window)?)?;
    app.extensions.panel_answer(
        escape_cx(app),
        |asked| asked == key,
        |view, cx| view.key_pressed(cx, press),
    )
}
