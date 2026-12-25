//! A row or context menu opened in a detached panel window belongs to that
//! window, as one opened in an undocked document window does (#1910, #2037):
//! only that window paints it, and it closes when the window closes or the
//! panel docks back. The panel shows the document it follows (the main
//! window's), so the opening message and the picks run as that document's
//! window sends them (#3693).

use iced::Task;

use crate::app::{Message, Signex};
use crate::dock::DockMessage;
use crate::panels::PanelKind;

/// The menus a detached panel window opens and paints itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DetachedPanelMenu {
    /// The Components panel's row menu.
    ComponentsRow,
    /// The Projects panel's menu: a right-click, or its + (Add New).
    ProjectTree,
    /// A row menu of the Modules, Net Classes or ERC panel (#3666).
    LayoutRow,
}

impl DetachedPanelMenu {
    /// The menu `message` opens, if it opens one.
    fn opened_by(message: &DockMessage) -> Option<Self> {
        use crate::app::schematic_layout::{LayoutRulesMsg, PanelLayoutMsg};
        use crate::library::LibraryMessage;
        use crate::panels::{PanelMsg, ProjectsMsg};
        use signex_widgets::tree_view::TreeMsg;
        match message {
            DockMessage::Library(LibraryMessage::ComponentsPanelRowRightClicked(_)) => {
                Some(Self::ComponentsRow)
            }
            DockMessage::Panel(
                PanelMsg::Tree(TreeMsg::ContextMenu(_) | TreeMsg::BackgroundContextMenu)
                | PanelMsg::Projects(ProjectsMsg::AddNewPressed),
            ) => Some(Self::ProjectTree),
            DockMessage::Panel(PanelMsg::Layout(PanelLayoutMsg::RuleOpened(
                LayoutRulesMsg::RowMenuOpened(_),
            ))) => Some(Self::LayoutRow),
            _ => None,
        }
    }
}

/// `message` from the panel in the detached panel window `window`, tagged
/// with the window when it opens a menu there; `None` for any other message.
pub(in crate::app) fn detached_panel_menu_message(
    window: iced::window::Id,
    message: &DockMessage,
) -> Option<Message> {
    DetachedPanelMenu::opened_by(message).map(|_| {
        Message::Dock(DockMessage::ScopedToWindow(
            window,
            Box::new(message.clone()),
        ))
    })
}

impl Signex {
    /// Run `message`, sent from the detached panel window `window` showing
    /// `kind`, against the document the panel follows; a menu it opened then
    /// belongs to `window`.
    pub(in crate::app) fn handle_dock_message_in_detached_panel(
        &mut self,
        window: iced::window::Id,
        kind: PanelKind,
        message: DockMessage,
    ) -> Task<Message> {
        handle_dock_message_in_detached_panel(self, window, kind, message)
    }

    /// Esc typed in the detached panel window `window`: the close of the
    /// menu that window paints, if it paints one. A menu another window
    /// paints stays.
    pub(super) fn detached_panel_menu_escape(
        &self,
        window: Option<iced::window::Id>,
    ) -> Option<Message> {
        detached_panel_menu_escape(self, window)
    }
}

fn handle_dock_message_in_detached_panel(
    app: &mut Signex,
    window: iced::window::Id,
    kind: PanelKind,
    message: DockMessage,
) -> Task<Message> {
    let opened = DetachedPanelMenu::opened_by(&message);
    let task = match app.detached_properties_owner(kind) {
        Some(owner) => app.handle_dock_message_in_window(owner, message),
        None => app.handle_dock_message(message),
    };
    match opened {
        Some(DetachedPanelMenu::ComponentsRow) => {
            if let Some(menu) = app.library.components_panel.row_menu.as_mut() {
                menu.window = Some(window);
            }
        }
        Some(DetachedPanelMenu::ProjectTree) => {
            let menu = app.interaction_state.project_tree_context_menu.as_mut();
            if let Some(menu) = menu {
                menu.window = Some(window);
            }
        }
        Some(DetachedPanelMenu::LayoutRow) => {
            if let Some(menu) = app.ui_state.schematic_layout.row_menu.as_mut() {
                menu.window = Some(window);
            }
        }
        None => {}
    }
    task
}

fn detached_panel_menu_escape(app: &Signex, window: Option<iced::window::Id>) -> Option<Message> {
    let paints = |owner: Option<iced::window::Id>| owner.is_some() && owner == window;
    let row_menu = app.library.components_panel.row_menu.as_ref();
    if row_menu.is_some_and(|menu| paints(menu.window)) {
        return app.components_row_menu_escape();
    }
    let tree_menu = app.interaction_state.project_tree_context_menu.as_ref();
    if tree_menu.is_some_and(|menu| paints(menu.window)) {
        return Some(Message::ContextMenu(
            crate::app::ContextMenuMsg::CloseProjectTree,
        ));
    }
    app.layout_row_menu_escape_in(window)
        .or_else(|| app.part_menu_escape_in(window))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a message that opens a menu is tagged with the detached window;
    /// a row press still goes as the followed document's.
    #[test]
    fn only_a_menu_opener_is_tagged_with_the_detached_window() {
        use crate::library::LibraryMessage;
        use crate::library::state::ComponentsPanelRowKey;
        let window = iced::window::Id::unique();
        let key = ComponentsPanelRowKey {
            library_path: "lib.snxlib".into(),
            table: "t".into(),
            row_id: signex_library::RowId::from_uuid(uuid::Uuid::from_u128(1)),
        };
        let right =
            DockMessage::Library(LibraryMessage::ComponentsPanelRowRightClicked(key.clone()));
        assert!(matches!(
            detached_panel_menu_message(window, &right),
            Some(Message::Dock(DockMessage::ScopedToWindow(w, _))) if w == window
        ));
        let tree = DockMessage::Panel(crate::panels::PanelMsg::Tree(
            signex_widgets::tree_view::TreeMsg::BackgroundContextMenu,
        ));
        assert!(detached_panel_menu_message(window, &tree).is_some());
        let press = DockMessage::Library(LibraryMessage::ComponentsPanelRowPressed(key));
        assert!(detached_panel_menu_message(window, &press).is_none());
    }
}
