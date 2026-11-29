//! Right-click canvas context menu (VIEW) for the symbol editor.
//!
//! Mounted like `library::editor::footprint::context_menu` (window-absolute
//! coords, dismiss-layer overlay) and drawn by the same shared
//! `signex_widgets::active_bar_dropdown` row renderer, so both editors'
//! menus have one icon column, aligned labels and right-aligned keys.
//! `rows` is the declarative row data; [`flatten`] is the one place it
//! becomes `DropdownEntry`s.

mod rows;

use std::path::Path;

use iced::widget::svg::Handle;
use signex_i18n::I18n;
use signex_types::theme::{ThemeId, ThemeTokens};
use signex_widgets::active_bar_dropdown::{DropdownEntry, DropdownItem};

use crate::app::SymbolDocument;
use crate::icons as ic;
use crate::keymap::CompiledKeymap;
use crate::library::editor::symbol::state::SymbolContextSubmenu;
use crate::library::messages::{
    LibraryMessage, PrimitiveEdit, SymbolContextSubmenuMsg, SymbolEditorMsg,
};

pub use rows::{
    DELETE_COMMAND, FLIP_SELECTION_COMMAND, MOVE_SELECTION_COMMAND, PLACE_TOOLS,
    ROTATE_SELECTION_COMMAND, RowIcon, SELECT_ALL_COMMAND, SymbolMenuRow,
    build_symbol_context_menu_rows,
};

/// Fixed panel width in px, as the mockup's menu: a fixed width keeps
/// every row's shortcut and chevron column aligned.
pub const MENU_WIDTH: f32 = 230.0;

/// Theme the icon handles are built for. The card tints every icon with
/// its own ink, so the handle's theme tint is never seen.
const ICON_THEME: ThemeId = ThemeId::DEFAULT;

/// Build the right-click context menu card for the active symbol
/// editor. Returns `None` when the menu is closed. A command row's key
/// comes from `keymap`.
pub fn view_context_menu<'a>(
    editor: &'a SymbolDocument,
    tokens: &'a ThemeTokens,
    path: &'a Path,
    keymap: &CompiledKeymap,
    i18n: &I18n,
) -> Option<iced::Element<'a, LibraryMessage>> {
    let menu_state = editor.gui.context_menu.as_ref()?;
    let rows =
        build_symbol_context_menu_rows(editor.primitive(), editor.view(), &editor.gui.selected);
    let text = RowText { keymap, i18n };
    let entries = flatten(rows, menu_state.open_submenu, path, false, &text);
    Some(signex_widgets::active_bar_dropdown::view(
        entries,
        tokens,
        Some(MENU_WIDTH),
    ))
}

/// Walk the declarative row tree into the flat `Vec<DropdownEntry>`
/// the generic renderer draws. A submenu's children render directly
/// below their header (indented via a leading marker — the shared
/// widget has no indent slot) only while `open_submenu` names that
/// header: an accordion in place, not a hover flyout.
fn flatten(
    rows: Vec<SymbolMenuRow>,
    open_submenu: Option<SymbolContextSubmenu>,
    path: &Path,
    indented: bool,
    text: &RowText<'_>,
) -> Vec<DropdownEntry<LibraryMessage>> {
    let mut out = Vec::with_capacity(rows.len());
    for mut row in rows {
        if row.divider_before {
            out.push(DropdownEntry::Separator);
        }
        match row.submenu.take() {
            Some(children) => {
                let is_open = submenu_for_id(row.id).is_some_and(|(s, _)| open_submenu == Some(s));
                out.push(submenu_header_entry(&row, is_open, path, text.i18n));
                if is_open {
                    out.extend(flatten(children, open_submenu, path, true, text));
                }
            }
            None => out.push(leaf_entry(row, path, indented, text)),
        }
    }
    out
}

/// What a row's texts are read from: the catalog and the active keymap.
struct RowText<'a> {
    keymap: &'a CompiledKeymap,
    i18n: &'a I18n,
}

impl RowText<'_> {
    /// The key the active keymap binds to `command`, shown only when it is
    /// one stroke: the symbol editor runs a row's command on that stroke
    /// (`dispatch/input/symbol_editor_keys.rs`), not on a chord. Empty
    /// when the keymap binds no such key.
    fn keys(&self, command: &str) -> String {
        match self.keymap.shown_sequence_for_id(command) {
            Some([_]) => self.keymap.shortcut_label_for_id(command),
            _ => String::new(),
        }
    }
}

/// The submenu a header row stands for, as state and as message.
fn submenu_for_id(id: &str) -> Option<(SymbolContextSubmenu, SymbolContextSubmenuMsg)> {
    match id {
        "symbol.place" => Some((SymbolContextSubmenu::Place, SymbolContextSubmenuMsg::Place)),
        "symbol.align" => Some((SymbolContextSubmenu::Align, SymbolContextSubmenuMsg::Align)),
        _ => None,
    }
}

fn icon_handle(icon: RowIcon) -> Handle {
    match icon {
        RowIcon::Place => ic::icon_dd_place_menu(ICON_THEME),
        RowIcon::Move => ic::icon_dd_move_xy(ICON_THEME),
        RowIcon::Rotate => ic::icon_dd_rotate(ICON_THEME),
        RowIcon::Align => ic::icon_dd_align_menu(ICON_THEME),
        RowIcon::SelectAll => ic::icon_dd_select_all(ICON_THEME),
        RowIcon::Delete => ic::icon_dd_delete(ICON_THEME),
    }
}

fn wrap(path: &Path, msg: SymbolEditorMsg) -> LibraryMessage {
    LibraryMessage::PrimitiveEditorEvent {
        path: path.to_path_buf(),
        msg: PrimitiveEdit::Symbol(msg),
    }
}

/// A submenu-launcher row — toggles `open_submenu` on click. Not
/// wrapped in `ContextMenuAction`: opening/closing a submenu must not
/// close the whole popover.
fn submenu_header_entry(
    row: &SymbolMenuRow,
    is_open: bool,
    path: &Path,
    i18n: &I18n,
) -> DropdownEntry<LibraryMessage> {
    let toggle = if is_open {
        SymbolEditorMsg::ContextMenuOpenSubmenu(None)
    } else {
        SymbolEditorMsg::ContextMenuOpenSubmenu(submenu_for_id(row.id).map(|(_, msg)| msg))
    };
    let mut item = DropdownItem::new(i18n.message_plain(row.label, &[]), wrap(path, toggle))
        .submenu()
        .active(is_open);
    if let Some(icon) = row.icon {
        item = item.icon(icon_handle(icon));
    }
    DropdownEntry::Item(item)
}

/// A real-action row — wraps `row.msg` in `ContextMenuAction` so the
/// dispatcher applies it and closes the menu in one step, and
/// disables the row (no `on_press`) when `!row.enabled`.
fn leaf_entry(
    row: SymbolMenuRow,
    path: &Path,
    indented: bool,
    text: &RowText<'_>,
) -> DropdownEntry<LibraryMessage> {
    let name = text.i18n.message_plain(row.label, &[]);
    let label = if indented { format!("  {name}") } else { name };
    // `row.msg` is `None` only for submenu headers, already routed to
    // `submenu_header_entry` by `flatten` before reaching here.
    let inner = row
        .msg
        .expect("leaf row (no submenu) always carries a message");
    let action = wrap(path, SymbolEditorMsg::ContextMenuAction(Box::new(inner)));
    let mut item = DropdownItem::new(label, action).disabled(!row.enabled);
    if let Some(icon) = row.icon {
        item = item.icon(icon_handle(icon));
    }
    if let Some(command) = row.keys {
        item = item.command(command);
        let keys = text.keys(command);
        if !keys.is_empty() {
            item = item.shortcut(keys);
        }
    }
    DropdownEntry::Item(item)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::{
        AppCommandId, Platform, ShortcutBinding, ShortcutBindingAction, ShortcutContext,
        ShortcutProfile, ShortcutProfileKind, ShortcutProfileSet, ShortcutTrigger,
    };
    use crate::library::editor::symbol::state::{PartView, SymbolSelection};

    /// A keymap that binds each `(command, trigger)` and nothing else.
    fn keymap_with(bindings: &[(&str, &str)]) -> CompiledKeymap {
        CompiledKeymap::compile(&ShortcutProfile {
            id: "t".to_string(),
            name: "T".to_string(),
            kind: ShortcutProfileKind::Custom,
            schema_version: 1,
            description: None,
            base_profile: None,
            bindings: bindings
                .iter()
                .map(|(command, trigger)| ShortcutBinding {
                    action: ShortcutBindingAction::Command(AppCommandId::new(*command).unwrap()),
                    context: ShortcutContext::Global,
                    triggers: vec![ShortcutTrigger::parse(trigger).unwrap()],
                    platform: None,
                })
                .collect(),
        })
    }

    /// Each top-level row as (label, command, key), with a graphic selected.
    fn shown_rows(keymap: &CompiledKeymap) -> Vec<(String, Option<&'static str>, String)> {
        let i18n = I18n::en_us();
        let rows = build_symbol_context_menu_rows(
            &signex_library::Symbol::empty("T"),
            PartView::normal(1),
            &Some(SymbolSelection::Graphic(0)),
        );
        let text = RowText {
            keymap,
            i18n: &i18n,
        };
        flatten(rows, None, Path::new("t.snxsym"), false, &text)
            .into_iter()
            .filter_map(|entry| match entry {
                DropdownEntry::Item(item) => Some((
                    item.label,
                    item.command_id,
                    item.shortcut.unwrap_or_default(),
                )),
                _ => None,
            })
            .collect()
    }

    fn key_of(rows: &[(String, Option<&'static str>, String)], label: &str) -> String {
        rows.iter()
            .find(|(l, ..)| l == label)
            .unwrap_or_else(|| panic!("no {label:?} row in {rows:?}"))
            .2
            .clone()
    }

    /// #2602: a row shows the key the active keymap binds to its command,
    /// so rebinding the key changes the menu, and an unbound command shows
    /// no key.
    #[test]
    fn rebinding_a_key_changes_the_menu_text() {
        let before = shown_rows(&keymap_with(&[
            (ROTATE_SELECTION_COMMAND, "Space"),
            (FLIP_SELECTION_COMMAND, "X"),
            (DELETE_COMMAND, "Delete"),
        ]));
        assert_eq!(key_of(&before, "Flip Selection"), "X");
        assert_eq!(key_of(&before, "Move Selection"), "", "nothing binds it");
        let after = shown_rows(&keymap_with(&[
            (ROTATE_SELECTION_COMMAND, "F6"),
            (FLIP_SELECTION_COMMAND, "F7"),
            (MOVE_SELECTION_COMMAND, "F8"),
            (DELETE_COMMAND, "F4"),
        ]));
        assert_eq!(key_of(&after, "Rotate Selection"), "F6");
        assert_eq!(key_of(&after, "Flip Selection"), "F7");
        assert_eq!(key_of(&after, "Move Selection"), "F8");
        assert_eq!(key_of(&after, "Delete"), "F4");
        assert_ne!(
            key_of(&before, "Rotate Selection"),
            key_of(&after, "Rotate Selection")
        );
        let unbound = shown_rows(&keymap_with(&[]));
        for label in ["Rotate Selection", "Flip Selection", "Select All", "Delete"] {
            assert_eq!(key_of(&unbound, label), "", "{label}");
        }
    }

    /// A row the keymap reaches only through a chord shows no key: the
    /// symbol editor runs its rows on one stroke.
    #[test]
    fn a_chord_binding_shows_no_key() {
        let rows = shown_rows(&keymap_with(&[(FLIP_SELECTION_COMMAND, "F X")]));
        assert_eq!(key_of(&rows, "Flip Selection"), "");
    }

    /// #2602: Select All shows the key the keymap binds, Ctrl+A in both
    /// built-in profiles; every keyed row names its command.
    #[test]
    fn select_all_shows_ctrl_a_in_the_built_in_profiles() {
        let set = ShortcutProfileSet::built_ins().expect("the built-in profiles load");
        for profile in set.profiles() {
            let keymap = CompiledKeymap::compile_for(profile, Platform::Windows);
            let rows = shown_rows(&keymap);
            assert_eq!(key_of(&rows, "Select All"), "Ctrl+A", "{}", profile.id);
            assert_eq!(key_of(&rows, "Flip Selection"), "X", "{}", profile.id);
            for (label, command, keys) in &rows {
                if let Some(id) = command {
                    assert_eq!(
                        *keys,
                        keymap.shortcut_label_for_id(id),
                        "{}: {label:?} runs {id}",
                        profile.id
                    );
                }
            }
        }
    }
}
