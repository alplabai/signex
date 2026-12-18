//! A title bar item's presses as messages (#4039): the body press of a split
//! item, and the keyboard path to both parts. The title bar reaches no item
//! with Tab, so an extension that wants its items on the keyboard adds
//! catalog commands whose handlers return [`TitleBarItemInvoked`]; the host
//! then acts as the matching press would. `docs/EXTENSION_API.md`, "Split
//! items and the keyboard".

use iced::Task;

use super::{ExtensionHost, ExtensionMsg};
use crate::app::Message;

/// A press on a split item's body: the payload its [`TitleBarView::update`]
/// receives (with the item's key as the message's view key).
///
/// [`TitleBarView::update`]: crate::extension::TitleBarView::update
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleBarBodyPressed;

/// The part of a title bar item a [`TitleBarItemInvoked`] presses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TitleBarItemPart {
    /// The body: a split or press-only item's `update` receives
    /// [`TitleBarBodyPressed`]; any other item opens or closes its popover,
    /// as a press on it does.
    Body,
    /// The menu: the popover opens, or closes when it is open. Nothing for
    /// a press-only item, which has no popover.
    Menu,
}

/// What an extension's catalog command handler returns to press one of its
/// own title bar items from the keyboard (or from any surface that runs the
/// command). The host acts on it as on the matching press and does not hand
/// it to the extension's `update`. A key the extension did not add as an
/// item is dropped, with a warning in the log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleBarItemInvoked {
    key: &'static str,
    part: TitleBarItemPart,
}

impl TitleBarItemInvoked {
    /// Press the body of the item `key`.
    pub const fn body(key: &'static str) -> Self {
        Self {
            key,
            part: TitleBarItemPart::Body,
        }
    }

    /// Open or close the menu (the popover) of the item `key`.
    pub const fn menu(key: &'static str) -> Self {
        Self {
            key,
            part: TitleBarItemPart::Menu,
        }
    }

    /// The item's key.
    pub fn key(self) -> &'static str {
        self.key
    }

    /// The part pressed.
    pub fn part(self) -> TitleBarItemPart {
        self.part
    }
}

impl ExtensionHost {
    /// Act on a [`TitleBarItemInvoked`] an installed extension sent itself:
    /// toggle the item's popover, or hand a split item's body press to its
    /// `update`. `None` for any other message, and for one from an id that
    /// is not installed, which `route` then drops.
    pub(super) fn invoke_title_bar_item(
        &mut self,
        message: &ExtensionMsg,
    ) -> Option<Task<Message>> {
        let invoked = *message.payload::<TitleBarItemInvoked>()?;
        let owner = message.extension();
        let entry = self.installed.iter_mut().find(|entry| entry.id == *owner)?;
        let Some(shape) = entry.points.title_bar.shape(invoked.key) else {
            tracing::warn!(
                extension = owner.name(),
                key = invoked.key,
                "dropped a press of a title bar item the extension did not add"
            );
            return Some(Task::none());
        };
        if invoked.part == TitleBarItemPart::Body && shape.presses_update() {
            let pressed = ExtensionMsg::for_view(owner.clone(), invoked.key, TitleBarBodyPressed);
            let item = entry.points.title_bar.view_mut(invoked.key)?;
            return Some(item.update(pressed));
        }
        // A press-only item has no popover to open (#4039).
        if shape.is_press_only() {
            return Some(Task::none());
        }
        self.open_item = (self.open_item != Some(invoked.key)).then_some(invoked.key);
        Some(Task::none())
    }
}
