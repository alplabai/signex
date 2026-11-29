//! The cells' keys on the notebook tab (DECISIONS 2026-11-27, Q68, as
//! drawn): Shift+Enter runs the cell under the cursor, Ctrl+Shift+Enter
//! runs all, Esc stops a run. Shift+Enter is a run key only while the
//! cursor is in a cell (its `#python` line and closing fence included);
//! anywhere else it types a line break, as before (Caner, 2026-11-28).
//! The editor leaves a run key alone, so it types no line break.

use iced::keyboard::{Key, Modifiers, key::Named};

/// What a cell key does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CellKey {
    RunCell,
    RunAll,
    Stop,
}

/// The cell key for `key` with `modifiers`; `running` says a run is going,
/// `in_cell` that the cursor is in a cell (Shift+Enter outside one is no
/// cell key: it types a line break).
pub(crate) fn cell_key(
    key: &Key,
    modifiers: Modifiers,
    running: bool,
    in_cell: bool,
) -> Option<CellKey> {
    match key.as_ref() {
        Key::Named(Named::Enter) if modifiers.shift() && !modifiers.alt() => {
            if modifiers.command() {
                Some(CellKey::RunAll)
            } else {
                in_cell.then_some(CellKey::RunCell)
            }
        }
        Key::Named(Named::Escape) if running && modifiers.is_empty() => Some(CellKey::Stop),
        _ => None,
    }
}

/// Whether the editor must not type `key`: a run key, not a line break.
/// Where cells do not run this holds too: Shift+Enter in a cell types no
/// line break there either, and the tab says why nothing ran (the key
/// means the same on every platform).
pub(crate) fn editor_skips(key: &Key, modifiers: Modifiers, in_cell: bool) -> bool {
    matches!(
        cell_key(key, modifiers, false, in_cell),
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
            cell_key(&enter, Modifiers::SHIFT, false, true),
            Some(CellKey::RunCell)
        );
        assert_eq!(
            cell_key(&enter, Modifiers::SHIFT | Modifiers::COMMAND, false, true),
            Some(CellKey::RunAll)
        );
        assert_eq!(
            cell_key(&enter, Modifiers::empty(), false, true),
            None,
            "a line break"
        );
        assert_eq!(
            cell_key(&esc, Modifiers::empty(), true, false),
            Some(CellKey::Stop)
        );
        assert_eq!(
            cell_key(&esc, Modifiers::empty(), false, false),
            None,
            "Esc is the tab's"
        );
        assert!(editor_skips(&enter, Modifiers::SHIFT, true));
        assert!(!editor_skips(&enter, Modifiers::empty(), true));
    }

    /// Caner, 2026-11-28: Shift+Enter runs the cell only with the cursor in
    /// one, and then types no line break; outside a cell it is no run key
    /// and the editor types the line break. Ctrl+Shift+Enter runs all
    /// anywhere.
    #[test]
    fn shift_enter_runs_a_cell_only_in_one() {
        let enter = Key::Named(Named::Enter);
        let shift = Modifiers::SHIFT;
        assert_eq!(cell_key(&enter, shift, false, true), Some(CellKey::RunCell));
        assert!(
            editor_skips(&enter, shift, true),
            "in a cell: no line break"
        );
        assert_eq!(cell_key(&enter, shift, false, false), None, "runs nothing");
        assert!(
            !editor_skips(&enter, shift, false),
            "outside a cell: the line break"
        );
        let all = shift | Modifiers::COMMAND;
        assert_eq!(cell_key(&enter, all, false, false), Some(CellKey::RunAll));
        assert!(editor_skips(&enter, all, false));
    }
}
