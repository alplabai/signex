//! What the installed extensions add to the title bar (#3072), the New
//! Project dialog and Project Options (#3073), read by those views. Every
//! list is in install order, then in the order each extension added its
//! entries.

use iced::{Element, Task};
use signex_i18n::{Localized, MessageId};

use super::points::{NewProjectClosed, NewProjectDraft};
use super::shown::ShownChrome;
use super::{
    ExtensionHost, ExtensionId, ExtensionMsg, ProjectDataView, TitleBarBodyPressed,
    TitleBarItemInvoked, TitleBarItemShape, TitleBarView, ViewContext,
};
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
    /// How the title bar draws it (#4039).
    pub shape: TitleBarItemShape,
    view: &'a dyn TitleBarView,
    /// What of the extensions' chrome is on screen, as last read (#4039).
    shown: &'a ShownChrome,
    /// Whether its popover is open.
    open: bool,
}

impl<'a> TitleBarItem<'a> {
    /// `cx` reading what is on screen, of the panels only the owner's own,
    /// the page the main window shows and whether this item is open.
    fn cx(self, cx: ViewContext<'a>) -> ViewContext<'a> {
        cx.with_shown(self.shown, self.owner)
            .with_page(self.shown.page)
            .with_item_open(self.open)
    }

    /// Whether the item's popover is open: the one source the title bar's
    /// ring, fill and the control's `item_open` all read.
    pub fn is_open(self) -> bool {
        self.open
    }

    /// The tooltip and name of a split item's menu arrow (#4039): its own
    /// label, else the item's.
    pub fn menu_label(self) -> MessageId {
        self.shape.menu_label().unwrap_or(self.label)
    }

    /// The inside of the control's square.
    pub fn control(self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        self.view.control(self.cx(cx))
    }

    /// The popover.
    pub fn popover(self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        self.view.popover(self.cx(cx))
    }

    /// The text after the control now (#4039): the view's own, else the
    /// one the item was added with; `None` for an item without a text.
    pub fn text(self, cx: ViewContext<'a>) -> Option<Localized> {
        let added = self.shape.text()?;
        let own = self.view.text(self.cx(cx));
        Some(own.unwrap_or_else(|| cx.i18n.message(added, &[])))
    }

    /// The tooltip of the control or body now: the view's own, else the
    /// catalog label the item was added with.
    pub fn tooltip(self, cx: ViewContext<'a>) -> Localized {
        self.view
            .tooltip(self.cx(cx))
            .unwrap_or_else(|| cx.i18n.message(self.label, &[]))
    }

    /// Whether the view hides the item now (#4039).
    pub fn is_hidden(self, cx: ViewContext<'a>) -> bool {
        self.view.is_hidden(self.cx(cx))
    }

    /// Whether the view draws the item on now (#4039).
    pub fn is_on(self, cx: ViewContext<'a>) -> bool {
        self.view.is_on(self.cx(cx))
    }

    /// What a press of the square sends.
    pub fn pressed(self) -> Message {
        Message::Extension(ExtensionMsg::for_view(
            self.owner.clone(),
            self.key,
            ItemPressed,
        ))
    }

    /// What a press on a split item's body sends: [`TitleBarBodyPressed`]
    /// to the item's `update`.
    pub fn body_pressed(self) -> Message {
        Message::Extension(ExtensionMsg::for_view(
            self.owner.clone(),
            self.key,
            TitleBarBodyPressed,
        ))
    }

    /// What a press on the item's body sends (#4039): for a split or a
    /// press-only item [`Self::body_pressed`], for any other the press of
    /// its square.
    pub fn body_press(self) -> Message {
        if self.shape.presses_update() {
            self.body_pressed()
        } else {
            self.pressed()
        }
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
    /// A New Project step's visibility hook (#3889); `None` for a step
    /// without one and for every section.
    visible: Option<&'a (dyn Fn(&NewProjectDraft) -> bool + Send + 'static)>,
}

impl<'a> ProjectDataSurface<'a> {
    /// Is it shown for `draft`? Always, without a visibility hook.
    pub fn is_shown(self, draft: &NewProjectDraft) -> bool {
        self.visible.is_none_or(|visible| visible(draft))
    }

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
                    .map(|(key, label, shape, view)| TitleBarItem {
                        owner: &entry.id,
                        key,
                        label,
                        shape,
                        view,
                        shown: &self.shown,
                        open: self.open_item == Some(key),
                    })
            })
            .collect()
    }

    /// The title bar items drawn now: every item but those hidden, as read
    /// after the last update (#4039).
    pub(crate) fn visible_title_bar_items(&self) -> Vec<TitleBarItem<'_>> {
        let mut items = self.title_bar_items();
        items.retain(|item| !self.shown.hidden_items.contains(&item.key));
        items
    }

    /// Whether `message` presses a title bar item hidden now (#4039): the
    /// press of its square, arrow or body, or a command's press of it. The
    /// host drops it.
    pub(super) fn presses_hidden_title_bar_item(&self, message: &ExtensionMsg) -> bool {
        let key = if let Some(invoked) = message.payload::<TitleBarItemInvoked>() {
            Some(invoked.key())
        } else if message.payload::<ItemPressed>().is_some()
            || message.payload::<TitleBarBodyPressed>().is_some()
        {
            message.view()
        } else {
            None
        };
        key.is_some_and(|key| self.shown.hidden_items.contains(&key))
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

    /// Every New Project step, hidden or not, in order.
    pub(crate) fn new_project_steps(&self) -> Vec<ProjectDataSurface<'_>> {
        self.installed
            .iter()
            .flat_map(|entry| {
                entry
                    .points
                    .new_project
                    .iter()
                    .map(|step| ProjectDataSurface {
                        extension: entry.id.name(),
                        key: step.key,
                        title: step.title,
                        view: step.view,
                        visible: step.visible,
                    })
            })
            .collect()
    }

    /// Tell each extension that added a New Project step how the flow ended
    /// (#3889), through its own `update`.
    pub(crate) fn new_project_closed(&mut self, closed: &NewProjectClosed) -> Task<Message> {
        let from_agent = self.agent_origin;
        let tasks: Vec<_> = self
            .installed
            .iter_mut()
            .filter(|entry| !entry.points.new_project.is_empty())
            .map(|entry| {
                let message = ExtensionMsg::new(entry.id.clone(), closed.clone());
                super::task_guard::guard(entry.extension.update(message), from_agent, &entry.id)
            })
            .collect();
        Task::batch(tasks)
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
                        visible: None,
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
