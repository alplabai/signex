//! What the installed extensions add to the title bar (#3072), the New
//! Project dialog and Project Options (#3073), read by those views. Every
//! list is in install order, then in the order each extension added its
//! entries.

use iced::Element;
use signex_i18n::MessageId;

use super::{ExtensionHost, ExtensionId, ExtensionMsg, ProjectDataView, TitleBarView, ViewContext};
use crate::app::Message;

/// The press of a title bar item's square: opens its popover, or closes it
/// when it is open. Private, so no extension can send it.
#[derive(Debug)]
struct ItemPressed;

/// A press outside the open popover, or Esc: closes it.
#[derive(Debug)]
struct PopoverDismissed;

/// One installed title bar item.
#[derive(Clone, Copy)]
pub(crate) struct TitleBarItem<'a> {
    owner: &'a ExtensionId,
    pub key: &'static str,
    /// The control's tooltip.
    pub label: MessageId,
    view: &'a dyn TitleBarView,
}

impl<'a> TitleBarItem<'a> {
    /// The inside of the control's square.
    pub fn control(self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        self.view.control(cx)
    }

    /// The popover.
    pub fn popover(self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        self.view.popover(cx)
    }

    /// What a press of the square sends.
    pub fn pressed(self) -> Message {
        Message::Extension(ExtensionMsg::for_view(
            self.owner.clone(),
            self.key,
            ItemPressed,
        ))
    }

    /// What a press outside the open popover sends.
    pub fn dismissed(self) -> Message {
        Message::Extension(ExtensionMsg::for_view(
            self.owner.clone(),
            self.key,
            PopoverDismissed,
        ))
    }
}

/// One New Project step or Project Options section.
#[derive(Clone, Copy)]
pub(crate) struct ProjectDataSurface<'a> {
    /// The extension's name: the key of its value under `extensions`.
    pub extension: &'a str,
    pub key: &'static str,
    pub title: MessageId,
    view: &'a dyn ProjectDataView,
}

impl<'a> ProjectDataSurface<'a> {
    /// Draw it for `value`; it sends the whole new value.
    pub fn view(
        self,
        cx: ViewContext<'a>,
        value: Option<&serde_json::Value>,
    ) -> Element<'a, serde_json::Value> {
        self.view.view(cx, value)
    }
}

impl ExtensionHost {
    /// Every title bar item, in install order, then in the order each
    /// extension added its items (#3892). Empty with no extension, so the
    /// title bar is the built-in one.
    pub(crate) fn title_bar_items(&self) -> Vec<TitleBarItem<'_>> {
        self.installed
            .iter()
            .flat_map(|entry| {
                entry
                    .points
                    .title_bar
                    .items()
                    .map(|(key, label, view)| TitleBarItem {
                        owner: &entry.id,
                        key,
                        label,
                        view,
                    })
            })
            .collect()
    }

    /// The key of the item whose popover is open.
    pub(crate) fn open_title_bar_item(&self) -> Option<&'static str> {
        self.open_item
    }

    /// The open item and what closes its popover, for the Esc ladder.
    pub(crate) fn open_title_bar_dismissal(&self) -> Option<Message> {
        let open = self.open_item?;
        self.title_bar_items()
            .into_iter()
            .find(|item| item.key == open)
            .map(TitleBarItem::dismissed)
    }

    /// Handle the title bar's own messages for an item: a press toggles its
    /// popover, a dismissal closes it. `false` for any other message.
    pub(super) fn toggle_title_bar_item(&mut self, message: &ExtensionMsg) -> bool {
        let Some(key) = message.view() else {
            return false;
        };
        if message.payload::<ItemPressed>().is_some() {
            self.open_item = (self.open_item != Some(key)).then_some(key);
            return true;
        }
        if message.payload::<PopoverDismissed>().is_some() {
            self.open_item = None;
            return true;
        }
        false
    }

    /// Every New Project step, in order.
    pub(crate) fn new_project_steps(&self) -> Vec<ProjectDataSurface<'_>> {
        self.installed
            .iter()
            .flat_map(|entry| {
                entry
                    .points
                    .new_project
                    .iter()
                    .map(|(key, title, view)| ProjectDataSurface {
                        extension: entry.id.name(),
                        key,
                        title,
                        view,
                    })
            })
            .collect()
    }

    /// Every Project Options section, in order.
    pub(crate) fn project_options_sections(&self) -> Vec<ProjectDataSurface<'_>> {
        self.installed
            .iter()
            .flat_map(|entry| {
                entry
                    .points
                    .project_options
                    .iter()
                    .map(|(key, title, view)| ProjectDataSurface {
                        extension: entry.id.name(),
                        key,
                        title,
                        view,
                    })
            })
            .collect()
    }

    /// The Project Options section `key`.
    pub(crate) fn project_options_section(&self, key: &str) -> Option<ProjectDataSurface<'_>> {
        self.project_options_sections()
            .into_iter()
            .find(|section| section.key == key)
    }
}
