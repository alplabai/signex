//! Row constructors the menu builders share.

use super::{ItemState, Menu, MenuEntry, MenuIcon, MenuItem, Shortcut, TilePreview};
use crate::keymap::AppCommandId;
use crate::menu_bar::{MenuContext, MenuMessage, cmd_label, enabled, shortcut_for};
use signex_i18n::MessageId;

/// A keymap-backed row: the command id, and the shortcut text used when the
/// active keymap binds none. The row's label is the command's catalog menu
/// text.
#[derive(Clone, Copy)]
pub(super) struct Cmd {
    pub id: &'static str,
    pub shortcut: &'static str,
}

pub(super) const fn cmd(id: &'static str, shortcut: &'static str) -> Cmd {
    Cmd { id, shortcut }
}

/// The catalog text of `id` in the menu's message language.
fn text(ctx: &MenuContext, id: MessageId) -> String {
    ctx.i18n.message(id, &[]).into_string()
}

fn plain(label: String, state: ItemState) -> MenuEntry {
    MenuEntry::Item(MenuItem {
        label,
        shortcut: None,
        state,
        checked: None,
        icon: None,
        preview: None,
    })
}

fn live(action: MenuMessage, is_enabled: bool) -> ItemState {
    ItemState::Live { action, is_enabled }
}

/// An always-enabled row.
pub(super) fn item(ctx: &MenuContext, label: MessageId, action: MenuMessage) -> MenuEntry {
    plain(text(ctx, label), live(action, true))
}

/// A toggle row with no command id, greyed unless `is_enabled`, its check
/// mark shown while `checked` (a view setting the row switches).
pub(super) fn item_toggle_if(
    ctx: &MenuContext,
    label: MessageId,
    action: MenuMessage,
    is_enabled: bool,
    checked: bool,
) -> MenuEntry {
    checked_entry(item_if(ctx, label, action, is_enabled), checked)
}

/// An always-enabled row whose label is data, not a message (a file name).
pub(super) fn item_named(label: String, action: MenuMessage) -> MenuEntry {
    plain(label, live(action, true))
}

/// An always-enabled panel row, checked while `kind` is open (the same
/// answer as the status-bar panel list, via [`MenuContext::open_panels`]).
pub(super) fn panel_item(
    ctx: &MenuContext,
    label: MessageId,
    kind: crate::panels::PanelKind,
    action: MenuMessage,
) -> MenuEntry {
    debug_assert!(action.is_panel_row());
    MenuEntry::Item(MenuItem {
        label: text(ctx, label),
        shortcut: None,
        state: live(action, true),
        checked: Some(ctx.open_panels.contains(&kind)),
        icon: None,
        preview: None,
    })
}

/// `is_enabled`, unless the row edits the main window's active document
/// while a full-window surface hides it (#3175).
fn live_unless_hidden(ctx: &MenuContext, action: &MenuMessage, is_enabled: bool) -> bool {
    is_enabled && !(ctx.commands.full_window_shown && action.edits_the_active_document())
}

/// A live row, greyed out unless `is_enabled`.
pub(super) fn item_if(
    ctx: &MenuContext,
    label: MessageId,
    action: MenuMessage,
    is_enabled: bool,
) -> MenuEntry {
    let is_enabled = live_unless_hidden(ctx, &action, is_enabled);
    plain(text(ctx, label), live(action, is_enabled))
}

/// [`item_if`] worded by the catalog's menu text of the command `command_id`.
pub(super) fn item_if_command(
    ctx: &MenuContext,
    command_id: &str,
    action: MenuMessage,
    is_enabled: bool,
) -> MenuEntry {
    let is_enabled = live_unless_hidden(ctx, &action, is_enabled);
    plain(
        cmd_label(&ctx.i18n, command_id, command_id),
        live(action, is_enabled),
    )
}

/// A greyed informational row that is not a missing feature (no tooltip).
pub(super) fn unavailable(ctx: &MenuContext, label: MessageId) -> MenuEntry {
    plain(text(ctx, label), ItemState::Unavailable)
}

/// A section caption over the rows below it: no command, no hover, no
/// click (2026-11-20 decision).
pub(super) fn header(ctx: &MenuContext, label: MessageId) -> MenuEntry {
    plain(text(ctx, label), ItemState::Header)
}

/// A placement tool row (#2415): gated by its command like
/// [`cmd_item_gated`], or greyed with the planned tooltip while the command
/// is a planned placeholder (#1249), so the row and the Active Bar agree.
pub(super) fn tool_item(ctx: &MenuContext, cmd: Cmd) -> MenuEntry {
    let planned = AppCommandId::new(cmd.id)
        .is_ok_and(|id| crate::app::command::enablement::is_planned_command(&id));
    if !planned {
        return cmd_item_gated(ctx, cmd);
    }
    plain(
        cmd_label(&ctx.i18n, cmd.id, cmd.id),
        ItemState::Placeholder {
            reason: Some(text(ctx, signex_i18n::menu_ids::MENU_PLANNED_TOOLTIP)),
        },
    )
}

fn command_row(ctx: &MenuContext, cmd: Cmd, label: String, state: ItemState) -> MenuEntry {
    let shortcut = AppCommandId::new(cmd.id).ok().and_then(|command_id| {
        shortcut_for(ctx, cmd.id, cmd.shortcut).map(|text| Shortcut { command_id, text })
    });
    MenuEntry::Item(MenuItem {
        label,
        shortcut,
        state,
        checked: None,
        icon: None,
        preview: None,
    })
}

/// The state of a row that runs `cmd` through `dispatch_command`.
fn command_state(cmd: Cmd, is_enabled: bool) -> ItemState {
    AppCommandId::new(cmd.id).map_or(ItemState::Unavailable, |id| {
        live(MenuMessage::Command(id), is_enabled)
    })
}

/// A row an extension added (#2495): its catalog label, the shortcut the
/// active keymap binds to its command, and the command run through
/// `dispatch_command`, greyed by the same gate as a built-in row.
pub(super) fn extension_item(
    ctx: &MenuContext,
    row: &crate::extension::points::MenuRow,
) -> MenuEntry {
    let id = row.command.as_str();
    let shortcut = shortcut_for(ctx, id, "").map(|text| Shortcut {
        command_id: row.command.clone(),
        text,
    });
    MenuEntry::Item(MenuItem {
        label: text(ctx, row.label),
        shortcut,
        state: live(MenuMessage::Command(row.command.clone()), enabled(ctx, id)),
        checked: None,
        icon: None,
        preview: None,
    })
}

/// A keymap-backed row that is always enabled and runs its command.
pub(super) fn cmd_item(ctx: &MenuContext, cmd: Cmd) -> MenuEntry {
    command_row(
        ctx,
        cmd,
        cmd_label(&ctx.i18n, cmd.id, cmd.id),
        command_state(cmd, true),
    )
}

/// A keymap-backed row enabled exactly when its command is
/// ([`crate::app::command::CommandGate`]); it runs the command.
pub(super) fn cmd_item_gated(ctx: &MenuContext, cmd: Cmd) -> MenuEntry {
    command_row(
        ctx,
        cmd,
        cmd_label(&ctx.i18n, cmd.id, cmd.id),
        command_state(cmd, enabled(ctx, cmd.id)),
    )
}

/// [`cmd_item_gated`] with a label the context words (a document's name in
/// it), instead of the catalog's.
pub(super) fn cmd_item_gated_as(ctx: &MenuContext, cmd: Cmd, label: String) -> MenuEntry {
    command_row(ctx, cmd, label, command_state(cmd, enabled(ctx, cmd.id)))
}

/// A keymap-backed toggle row, always enabled, with its check mark shown
/// while `checked` (a mode the command switches).
pub(super) fn cmd_toggle(ctx: &MenuContext, cmd: Cmd, checked: bool) -> MenuEntry {
    checked_entry(cmd_item(ctx, cmd), checked)
}

/// [`cmd_toggle`] enabled exactly when its command is, like
/// [`cmd_item_gated`].
pub(super) fn cmd_toggle_gated(ctx: &MenuContext, cmd: Cmd, checked: bool) -> MenuEntry {
    checked_entry(cmd_item_gated(ctx, cmd), checked)
}

fn checked_entry(entry: MenuEntry, checked: bool) -> MenuEntry {
    match entry {
        MenuEntry::Item(item) => MenuEntry::Item(MenuItem {
            checked: Some(checked),
            ..item
        }),
        other => other,
    }
}

/// `entry` with `icon` in its check column.
pub(super) fn with_icon(entry: MenuEntry, icon: MenuIcon) -> MenuEntry {
    match entry {
        MenuEntry::Item(item) => MenuEntry::Item(MenuItem {
            icon: Some(icon),
            ..item
        }),
        other => other,
    }
}

/// `entry` previewing `preview` beside it while hovered (mockup row 207).
pub(super) fn with_preview(entry: MenuEntry, preview: Option<&TilePreview>) -> MenuEntry {
    match entry {
        MenuEntry::Item(item) => MenuEntry::Item(MenuItem {
            preview: preview.cloned(),
            ..item
        }),
        other => other,
    }
}

pub(super) fn submenu(ctx: &MenuContext, title: MessageId, entries: Vec<MenuEntry>) -> MenuEntry {
    MenuEntry::Submenu(Menu {
        title: text(ctx, title),
        entries,
    })
}
