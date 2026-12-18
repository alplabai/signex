//! The right-click menus of the schematic layout slice's dock panel rows
//! (#3666, mockup rows m232, m234, m235): a module of the Modules panel
//! (the foot's actions), a class of the Net Classes panel (Drawing Policy
//! ›) and a finding of the ERC panel (its row actions and the way to its
//! layout rule). Each row runs the message its button or canvas row sends,
//! so each edit is still one undo step; the menu closes first
//! (`LayoutRulesMsg::RowMenuPicked`).

use signex_i18n::{I18n, MessageId, ids, menu_ids};
use signex_types::project::{NetPolicy, PolicyTarget};
use signex_types::theme::ThemeId;
use signex_widgets::active_bar_dropdown::DropdownEntry;

use super::*;

use super::items::{dd_msg, submenu_launcher, text};
use super::layout_rows::policy_label;
use crate::app::schematic_layout::{LayoutRulesMsg, ModulesMsg, PolicyChoice, RowMenuTarget};
use crate::app::{EditMsg, ErcMsg};

/// `message`, run once the row menu has closed.
fn picked(message: Message) -> Message {
    Message::Erc(ErcMsg::Layout(LayoutRulesMsg::RowMenuPicked(Box::new(
        message,
    ))))
}

fn dismissed() -> Message {
    Message::Erc(ErcMsg::Layout(LayoutRulesMsg::RowMenuDismissed))
}

/// A module's menu: the Modules panel foot's actions, in its order.
pub(super) fn module_menu_entries(i18n: &I18n, id: &str) -> Vec<DropdownEntry<Message>> {
    let row = |label: MessageId, msg: ModulesMsg| {
        let message = picked(Message::Edit(EditMsg::Modules(msg)));
        dd_msg(None, &text(i18n, label), "", message)
    };
    let id = || id.to_string();
    vec![
        row(ids::PANELS_MODULES_RENAME, ModulesMsg::RenameStarted(id())),
        DropdownEntry::Separator,
        row(
            ids::PANELS_MODULES_SET_CORE,
            ModulesMsg::CoreFromSelectionRequested(id()),
        ),
        row(
            ids::PANELS_MODULES_ADD_SELECTED,
            ModulesMsg::SelectedAddedTo(id()),
        ),
        row(
            ids::PANELS_MODULES_REMOVE_SELECTED,
            ModulesMsg::SelectedRemovedFrom(id()),
        ),
        DropdownEntry::Separator,
        row(
            ids::PANELS_MODULES_SELECT_MEMBERS,
            ModulesMsg::MembersSelected(id()),
        ),
        DropdownEntry::Separator,
        row(
            ids::PANELS_MODULES_DELETE,
            ModulesMsg::DeleteRequested(id()),
        ),
    ]
}

/// A net class's menu: the Drawing Policy launcher.
pub(super) fn net_class_menu_entries(
    i18n: &I18n,
    tid: ThemeId,
    active: Option<ContextSubmenu>,
) -> Vec<DropdownEntry<Message>> {
    let kind = ContextSubmenu::ClassPolicy;
    vec![submenu_launcher(
        Some(crate::icons::icon_dd_net_color_custom(tid)),
        &text(i18n, menu_ids::CTX_DRAWING_POLICY),
        kind,
        active == Some(kind),
    )]
}

/// Drawing Policy of the class `class`: the four policies, then Use
/// default, which takes the class's row out.
pub(super) fn class_policy_entries(i18n: &I18n, class: &str) -> Vec<DropdownEntry<Message>> {
    let target = PolicyTarget::Class(class.to_string());
    let pick = |choice| {
        picked(Message::Erc(ErcMsg::Layout(LayoutRulesMsg::PolicyChosen {
            target: target.clone(),
            choice,
        })))
    };
    let mut rows: Vec<DropdownEntry<Message>> = [
        NetPolicy::Direct,
        NetPolicy::Label,
        NetPolicy::Power,
        NetPolicy::Port,
    ]
    .into_iter()
    .map(|policy| {
        let label = text(i18n, policy_label(policy));
        dd_msg(None, &label, "", pick(PolicyChoice::Set(policy)))
    })
    .collect();
    rows.push(DropdownEntry::Separator);
    rows.push(dd_msg(
        None,
        &text(i18n, menu_ids::CTX_POLICY_USE_DEFAULT),
        "",
        pick(PolicyChoice::UseDefault),
    ));
    rows
}

/// A finding's menu: the rows of [`crate::panels::finding_menu`], each
/// sending its panel message.
pub(super) fn finding_menu_entries(
    i18n: &I18n,
    rows: Vec<(MessageId, crate::panels::PanelMsg)>,
) -> Vec<DropdownEntry<Message>> {
    rows.into_iter()
        .map(|(label, msg)| {
            let message = Message::Dock(crate::dock::DockMessage::Panel(msg));
            dd_msg(None, &text(i18n, label), "", picked(message))
        })
        .collect()
}

impl Signex {
    /// The class a Net Classes row menu is open on.
    pub(super) fn row_menu_class(&self) -> Option<&str> {
        row_menu_class(self)
    }

    /// The rows of the open row menu; empty when none is open or its row
    /// is gone.
    pub(super) fn row_menu_entries(&self) -> Vec<DropdownEntry<Message>> {
        row_menu_entries(self)
    }

    /// The open row menu with its click-outside layer, at the press, in the
    /// window whose panel opened it; empty in every other window (#1910).
    pub(in crate::app::view) fn layout_row_menu_overlay(
        &self,
        window_id: iced::window::Id,
    ) -> Vec<Element<'_, Message>> {
        layout_row_menu_overlay(self, window_id)
    }

    /// Esc while a row menu is open: it closes.
    pub(crate) fn layout_row_menu_escape(&self) -> Option<Message> {
        layout_row_menu_escape(self)
    }

    /// Esc typed in the undocked or detached `window`: the close of the row
    /// menu that window paints, if it paints one. One another window paints
    /// stays (#3705).
    pub(crate) fn layout_row_menu_escape_in(
        &self,
        window: Option<iced::window::Id>,
    ) -> Option<Message> {
        layout_row_menu_escape_in(self, window)
    }
}

fn row_menu_class(app: &Signex) -> Option<&str> {
    match &app.ui_state.schematic_layout.row_menu.as_ref()?.target {
        RowMenuTarget::NetClass(name) => Some(name.as_str()),
        _ => None,
    }
}

fn row_menu_entries(app: &Signex) -> Vec<DropdownEntry<Message>> {
    let Some(menu) = app.ui_state.schematic_layout.row_menu.as_ref() else {
        return Vec::new();
    };
    let i18n = &app.ui_state.i18n;
    match &menu.target {
        RowMenuTarget::Module(id) => module_menu_entries(i18n, id),
        RowMenuTarget::NetClass(_) => net_class_menu_entries(
            i18n,
            app.ui_state.effective_theme_id(),
            app.interaction_state.context_submenu,
        ),
        RowMenuTarget::ErcFinding(index) => {
            // The ERC panel of the window that opened the menu.
            let ctx = (menu.window).map_or(&app.document_view.panel_ctx, |w| app.panel_ctx_for(w));
            let findings = &ctx.erc_diagnostics;
            findings
                .iter()
                .find(|entry| entry.global_index == *index)
                .map(|entry| finding_menu_entries(i18n, crate::panels::finding_menu(entry)))
                .unwrap_or_default()
        }
    }
}

fn layout_row_menu_overlay(app: &Signex, window_id: iced::window::Id) -> Vec<Element<'_, Message>> {
    let Some(menu) = app.ui_state.schematic_layout.row_menu.as_ref() else {
        return Vec::new();
    };
    if !app.overlay_belongs_to(menu.window, window_id) {
        return Vec::new();
    }
    let entries = app.row_menu_entries();
    if entries.is_empty() {
        return Vec::new();
    }
    let panel_ctx = &app.document_view.panel_ctx;
    let card = super::placement::menu_card(entries, &panel_ctx.tokens, &panel_ctx.ui_font_name);
    let mut anchored = super::anchored::AnchoredMenu::new(card.element, menu.at);
    let kind = ContextSubmenu::ClassPolicy;
    if let (Some(open), Some(offset)) = (app.interaction_state.context_submenu, card.flyout_offset)
        && open == kind
    {
        let submenu = app.view_context_submenu(kind, window_id);
        anchored = anchored.flyout(Signex::submenu_panel(submenu), offset);
    }
    Signex::anchored_layers(dismissed(), anchored)
}

fn layout_row_menu_escape(app: &Signex) -> Option<Message> {
    app.ui_state
        .schematic_layout
        .row_menu
        .is_some()
        .then(dismissed)
}

fn layout_row_menu_escape_in(app: &Signex, window: Option<iced::window::Id>) -> Option<Message> {
    let owner = app.ui_state.schematic_layout.row_menu.as_ref()?.window;
    (owner.is_some() && owner == window).then(dismissed)
}

#[cfg(test)]
#[path = "layout_row_menu_tests.rs"]
mod tests;
