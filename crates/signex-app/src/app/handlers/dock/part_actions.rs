//! A placed part's Properties messages (mockup rows 42, 50): the ⋯ menu, Copy Library
//! ID, Show net of a focused pin, the illustration hover, and the part
//! sections that fold while a pin is focused.

use iced::Task;

use super::super::super::*;
use crate::app::sheet_in_view::engine_in_view;
use crate::library::{LibraryMessage, PlacedPartMsg};
use crate::panels::net_inspector::NetInspectorTab;
use crate::panels::{PanelKind, PartPanelEffect, PartPanelMsg};

/// Where the open ⋯ menu is (#3063): the window that paints it, the one
/// showing the Properties panel that holds it, and the document window
/// whose panel state holds it (`None` for the main window's).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PartMenuSite {
    pub window: iced::window::Id,
    pub owner: Option<iced::window::Id>,
}

impl Signex {
    /// The open ⋯ menu's site, if one is open for the selected part. A
    /// Properties panel in a window of its own paints the menu there.
    pub(crate) fn part_menu_site(&self) -> Option<PartMenuSite> {
        part_menu_site(self)
    }

    /// A ⋯ menu message for the panel state of `owner`'s window.
    pub(crate) fn part_menu_message(
        &self,
        owner: Option<iced::window::Id>,
        msg: PartPanelMsg,
    ) -> Message {
        part_menu_message(self, owner, msg)
    }

    /// What closes the ⋯ menu held by `owner`'s panel state: a press
    /// outside it or Esc.
    pub(crate) fn part_menu_dismissed(&self, owner: Option<iced::window::Id>) -> Message {
        part_menu_dismissed(self, owner)
    }

    /// Esc typed in `window`: the close of the ⋯ menu that window shows,
    /// if it shows one (#3251).
    pub(crate) fn part_menu_escape_in(&self, window: Option<iced::window::Id>) -> Option<Message> {
        part_menu_escape_in(self, window)
    }

    pub(super) fn handle_dock_part_message(&mut self, msg: &PartPanelMsg) -> Task<Message> {
        handle_dock_part_message(self, msg)
    }

    /// Open the Net Inspector on `net`: its by-net list filtered to it, the
    /// net's row expanded.
    fn show_net_in_inspector(&mut self, net: String) -> Task<Message> {
        show_net_in_inspector(self, net)
    }

    /// Esc closes the part's open ⋯ menu in Properties, and nothing behind
    /// it (#2640). A menu another window shows, a detached Properties or an
    /// undocked document, is that window's Esc, not the main window's
    /// (#3251, #3275).
    pub(crate) fn part_menu_escape(&self) -> Option<Message> {
        part_menu_escape(self)
    }

    /// Fold the part sections while a pin of the selected part is focused,
    /// and give the user's state back when the focus ends.
    pub(crate) fn sync_pin_focus_sections(&mut self, is_pin_focused: bool) {
        sync_pin_focus_sections(self, is_pin_focused)
    }

    /// Whether a pin focus on `symbol` folds the part sections. A power
    /// port's panel shows no pin facts in exchange, so its Location stays
    /// open (mockup row 45).
    pub(crate) fn pin_focus_folds(&self, symbol: Option<uuid::Uuid>) -> bool {
        pin_focus_folds(self, symbol)
    }
}

fn part_menu_site(app: &Signex) -> Option<PartMenuSite> {
    let is_open = |owner: Option<iced::window::Id>| {
        let ctx = owner.map_or(&app.document_view.panel_ctx, |w| app.panel_ctx_for(w));
        crate::panels::open_part_menu(ctx).is_some()
    };
    let detached = app.ui_state.windows.iter().find_map(|(id, kind)| {
        matches!(
            kind,
            crate::app::state::WindowKind::DetachedPanel(PanelKind::Properties)
        )
        .then_some(*id)
    });
    if let Some(window) = detached {
        let owner = app.detached_properties_owner(PanelKind::Properties);
        return is_open(owner).then_some(PartMenuSite { window, owner });
    }
    if is_open(None) {
        let window = app.ui_state.main_window_id?;
        return Some(PartMenuSite {
            window,
            owner: None,
        });
    }
    // One menu is open at a time: a press outside one closes it.
    (app.document_view.window_panel_ctx.keys().copied())
        .find(|w| app.is_document_window(*w) && is_open(Some(*w)))
        .map(|window| PartMenuSite {
            window,
            owner: Some(window),
        })
}

fn part_menu_message(app: &Signex, owner: Option<iced::window::Id>, msg: PartPanelMsg) -> Message {
    let message = Message::Dock(crate::dock::DockMessage::Panel(
        crate::panels::PanelMsg::Part(msg),
    ));
    match owner {
        None => message,
        Some(window) => app.scope_dock_message(window, message),
    }
}

fn part_menu_dismissed(app: &Signex, owner: Option<iced::window::Id>) -> Message {
    app.part_menu_message(owner, PartPanelMsg::MenuDismissed)
}

fn part_menu_escape_in(app: &Signex, window: Option<iced::window::Id>) -> Option<Message> {
    let site = app
        .part_menu_site()
        .filter(|site| Some(site.window) == window)?;
    Some(app.part_menu_dismissed(site.owner))
}

fn handle_dock_part_message(app: &mut Signex, msg: &PartPanelMsg) -> Task<Message> {
    // Opening the ⋯ menu closes every other menu first, as each menu's
    // open handler does; a toggle that closes it closes nothing else.
    if let PartPanelMsg::MenuToggled(part) = msg
        && app.document_view.panel_ctx.part_panel.menu_for != Some(*part)
    {
        app.close_all_context_menus();
    }
    let part_panel = &mut app.document_view.panel_ctx.part_panel;
    let effect = part_panel.update(msg.clone());
    // The ⋯ menu opens level with the press (#3063).
    if matches!(msg, PartPanelMsg::MenuToggled(_)) && part_panel.menu_for.is_some() {
        part_panel.menu_at = app.interaction_state.last_mouse_pos;
    }
    match effect {
        PartPanelEffect::None => Task::none(),
        PartPanelEffect::Action(action) => app.dispatch_library_message(
            LibraryMessage::PlacedPart(PlacedPartMsg::ActionRequested(action)),
        ),
        PartPanelEffect::CopyToClipboard(text) => crate::io_ports::copy_text(text),
        PartPanelEffect::ShowNet(net) => app.show_net_in_inspector(net),
        PartPanelEffect::SetNetTie(part, on) => {
            // The `set_net_tie` command's path: one undo step, a power
            // port and a locked part refused (#3145).
            let item = signex_types::schematic::SelectedItem::new(
                part,
                signex_types::schematic::SelectedKind::Symbol,
            );
            if let Err(refusal) = app.set_net_tie(item, on)
                && !refusal.logged
            {
                crate::diagnostics::log_warning(format!("Properties: {}", refusal.reason));
            }
            Task::none()
        }
    }
}

fn show_net_in_inspector(app: &mut Signex, net: String) -> Task<Message> {
    let inspector = &mut app.ui_state.net_inspector;
    inspector.tab = NetInspectorTab::ByNet;
    inspector.filter = net.clone();
    inspector.expanded.insert(net);
    app.show_panel(PanelKind::NetInspector)
}

fn part_menu_escape(app: &Signex) -> Option<Message> {
    let elsewhere = app
        .part_menu_site()
        .is_some_and(|site| Some(site.window) != app.ui_state.main_window_id);
    let shows = app.document_view.panel_ctx.part_panel.menu_for.is_some()
        && app.document_view.dock.is_frontmost(PanelKind::Properties)
        && !elsewhere;
    shows.then(|| {
        Message::Dock(crate::dock::DockMessage::Panel(
            crate::panels::PanelMsg::Part(PartPanelMsg::MenuDismissed),
        ))
    })
}

fn sync_pin_focus_sections(app: &mut Signex, is_pin_focused: bool) {
    let ctx = &mut app.document_view.panel_ctx;
    ctx.part_panel
        .sync_pin_focus(&mut ctx.collapsed_sections, is_pin_focused);
}

fn pin_focus_folds(app: &Signex, symbol: Option<uuid::Uuid>) -> bool {
    symbol.is_some_and(|id| {
        let is_power = engine_in_view(app).is_some_and(|engine| {
            (engine.document().symbols.iter()).any(|s| s.uuid == id && s.is_power)
        });
        !is_power
    })
}
