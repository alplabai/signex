//! The cells' keys on the notebook tab (DECISIONS 2026-11-27, Q68, as
//! drawn): Shift+Enter runs the cell under the cursor, Ctrl+Shift+Enter
//! runs all, Esc stops a run. The editor leaves Shift+Enter alone so it
//! types no line break.

use iced::keyboard::{Key, Modifiers, key::Named};

/// What a cell key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CellKey {
    RunCell,
    RunAll,
    Stop,
}

/// The cell key for `key` with `modifiers`; `running` says a run is going.
pub(crate) fn cell_key(key: &Key, modifiers: Modifiers, running: bool) -> Option<CellKey> {
    match key.as_ref() {
        Key::Named(Named::Enter) if modifiers.shift() && !modifiers.alt() => {
            Some(if modifiers.command() {
                CellKey::RunAll
            } else {
                CellKey::RunCell
            })
        }
        Key::Named(Named::Escape) if running && modifiers.is_empty() => Some(CellKey::Stop),
        _ => None,
    }
}

/// Whether the editor must not type `key`: a run key, not a line break.
pub(crate) fn editor_skips(key: &Key, modifiers: Modifiers) -> bool {
    matches!(
        cell_key(key, modifiers, false),
        Some(CellKey::RunCell | CellKey::RunAll)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drawn_keys_are_read() {
        let enter = Key::Named(Named::Enter);
        let esc = Key::Named(Named::Escape);
        assert_eq!(
            cell_key(&enter, Modifiers::SHIFT, false),
            Some(CellKey::RunCell)
        );
        assert_eq!(
            cell_key(&enter, Modifiers::SHIFT | Modifiers::COMMAND, false),
            Some(CellKey::RunAll)
        );
        assert_eq!(
            cell_key(&enter, Modifiers::empty(), false),
            None,
            "a line break"
        );
        assert_eq!(
            cell_key(&esc, Modifiers::empty(), true),
            Some(CellKey::Stop)
        );
        assert_eq!(
            cell_key(&esc, Modifiers::empty(), false),
            None,
            "Esc is the tab's"
        );
        assert!(editor_skips(&enter, Modifiers::SHIFT));
        assert!(!editor_skips(&enter, Modifiers::empty()));
    }
}
