//! Drift guard (#272): every `AppCommandId` a menu surface names must
//! resolve in the command catalog (`CommandMetadata`). The menu surfaces
//! reference commands by string id — `menu_bar` via `cmd(..)` in
//! `model/menus.rs` (which resolves `shortcut_for` / `cmd_label`), the
//! context menu via `keymap_shortcut_label` — and derive the row's shortcut
//! (and, since #282, its label) from that id. If a menu adds a row keyed on an id with no catalog entry, the shortcut/label
//! lookup silently falls back to the literal and the command never reaches
//! the Keyboard Shortcuts pane / palette. This test scans the menu source
//! files and fails on any such orphan id, so the catalog stays the single
//! source of truth as menus evolve.
//!
//! Source-scanning keeps the guard automatic: a new menu row written with
//! any of the tracked call shapes is checked without editing this test.
//! `active_bar` is intentionally out of scope — its dropdown rows dispatch
//! `ActiveBarAction` enum variants, not `AppCommandId` strings, so there is
//! no id to drift.

use super::AppCommandId;
use crate::command::catalog::metadata_for;

/// Menu source files scanned for command-id references, relative to the
/// crate root (`CARGO_MANIFEST_DIR`).
const MENU_SOURCES: &[&str] = &[
    "src/menu_bar/model/menus.rs",
    "src/menu_bar/model/sheet_place.rs",
    "src/app/view/context_menu/menus.rs",
    "src/app/view/context_menu/tab_menu.rs",
    "src/app/view/context_menu/project_tree/mod.rs",
    "src/app/view/context_menu/project_tree/root.rs",
    "src/app/view/context_menu/project_tree/leaf.rs",
    "src/app/view/context_menu/project_tree/library.rs",
    "src/app/view/context_menu/project_tree/planned.rs",
    "src/app/view/context_menu/submenu.rs",
    "src/app/view/context_menu/items.rs",
];

/// Call shapes that take a command id as their first string argument.
/// Each menu row keyed on a command names it through one of these. A match
/// only counts when the char before it is not an identifier char, so `cmd(`
/// cannot match inside a longer name such as `ccmd(`. (`fn cmd(` itself lives
/// in `model/items.rs`, which is not scanned.)
const ID_CALLS: &[&str] = &["cmd(", "cmd_label(", "keymap_shortcut_label("];

/// Pull the first `"..."` string-literal argument that follows `call` in
/// `src`, collecting one id per call site. Deliberately tiny (no regex
/// dependency): it walks to each occurrence of `call`, skips to the next
/// double-quote, and reads to the closing quote.
fn ids_from_call(src: &str, call: &str) -> Vec<String> {
    let mut ids = Vec::new();
    let mut rest = src;
    while let Some(pos) = rest.find(call) {
        let after = &rest[pos + call.len()..];
        let starts_identifier = rest[..pos]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_');
        // A call whose id is not a literal (`cmd(id, "")` over a table of
        // tools) has no literal to read; reading on would take the next
        // argument's `""` as an id.
        if starts_identifier || !after.trim_start().starts_with('"') {
            rest = after;
            continue;
        }
        if let Some(open) = after.find('"') {
            let tail = &after[open + 1..];
            if let Some(close) = tail.find('"') {
                ids.push(tail[..close].to_string());
            }
            rest = tail;
        } else {
            rest = after;
        }
    }
    ids
}

#[test]
fn every_menu_command_id_resolves_in_the_catalog() {
    let manifest = env!("CARGO_MANIFEST_DIR");
    let mut orphans: Vec<(String, String)> = Vec::new();
    let mut checked = 0usize;

    for rel in MENU_SOURCES {
        let path = format!("{manifest}/{rel}");
        let src = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read menu source {rel}: {e}"));
        for call in ID_CALLS {
            for id in ids_from_call(&src, call) {
                checked += 1;
                // The literal must be a well-formed id AND have catalog
                // metadata; either failure is an orphan menu row.
                let resolved = AppCommandId::new(&id)
                    .ok()
                    .and_then(|command| metadata_for(&command))
                    .is_some();
                if !resolved {
                    orphans.push((rel.to_string(), id));
                }
            }
        }
    }

    // Guard against the scan silently matching nothing (e.g. a call-shape
    // rename): the menus reference dozens of ids today.
    assert!(
        checked >= 30,
        "menu-command scan found only {checked} id references — the call \
         shapes in ID_CALLS may have drifted from the menu source"
    );
    assert!(
        orphans.is_empty(),
        "menu rows reference command ids with no CommandMetadata entry \
         (add them to signex-commands/src/catalog): {orphans:?}"
    );
}
