//! The notebook tab's keys (mockup row 195, "Keyboard"): Ctrl+S saves the
//! notebook, Ctrl+\ cycles Source, Split and Preview, F8 goes to the next
//! problem, Ctrl+Shift+M inserts a measurement; while the reference picker
//! is open Up and Down move its highlight and Esc closes it (Esc closes the
//! Block menu, the page's menu, the find bar, the side panel open over the
//! editor and the badge banner too). Ctrl+F opens the find bar, F3 /
//! Shift+F3 and Shift+Enter step it while it is open. Typing `@` in the
//! editor opens the picker (`edit::act`). The Python cells' keys
//! (Shift+Enter, Ctrl+Shift+Enter, Esc while cells run) are
//! `notebook_cells::keys`'; the open find bar takes Shift+Enter first. Each
//! is claimed only while the tab is the one shown.

use iced::keyboard::{self, Key, Modifiers, key::Named};
use signex_notebook::{AnnotationKind, Insertion};

use super::NotebookMsg;
use crate::app::notebook_cells::keys::CellKey;
use crate::app::state::ProjectId;
use crate::app::{Message, Signex};

/// What a key on the tab does, before it names its project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum TabKey {
    Save,
    CycleView,
    NextProblem,
    InsertMeasurement,
    PickerUp,
    PickerDown,
    Escape,
    Find,
    FindNext,
    FindPrevious,
}

/// The find bar's keys (#3101, Q29): Ctrl+F opens it; while it is open F3
/// and Shift+F3, and Shift+Enter, step through the matches (Enter in its
/// field is the field's own submit).
pub(super) fn find_key(key: &Key, modifiers: Modifiers, open: bool) -> Option<TabKey> {
    let command = modifiers.command() && !modifiers.alt();
    let shift_only = modifiers == Modifiers::SHIFT;
    match key.as_ref() {
        Key::Character(c) if command && !modifiers.shift() && c.eq_ignore_ascii_case("f") => {
            Some(TabKey::Find)
        }
        Key::Named(Named::F3) if open && modifiers.is_empty() => Some(TabKey::FindNext),
        Key::Named(Named::F3) if open && shift_only => Some(TabKey::FindPrevious),
        Key::Named(Named::Enter) if open && shift_only => Some(TabKey::FindPrevious),
        _ => None,
    }
}

/// The tab's key for `key` with `modifiers`; `picker` and `menu` say what
/// is open over the editor.
pub(super) fn tab_key(key: &Key, modifiers: Modifiers, picker: bool, menu: bool) -> Option<TabKey> {
    let command = modifiers.command() && !modifiers.alt();
    match key.as_ref() {
        Key::Named(Named::Escape) if modifiers.is_empty() && (picker || menu) => {
            Some(TabKey::Escape)
        }
        Key::Named(Named::ArrowUp) if picker && modifiers.is_empty() => Some(TabKey::PickerUp),
        Key::Named(Named::ArrowDown) if picker && modifiers.is_empty() => Some(TabKey::PickerDown),
        Key::Named(Named::F8) if modifiers.is_empty() => Some(TabKey::NextProblem),
        Key::Character(c) if command && !modifiers.shift() && c.eq_ignore_ascii_case("s") => {
            Some(TabKey::Save)
        }
        Key::Character("\\") if command && !modifiers.shift() => Some(TabKey::CycleView),
        Key::Character(c) if command && modifiers.shift() && c.eq_ignore_ascii_case("m") => {
            Some(TabKey::InsertMeasurement)
        }
        _ => None,
    }
}

impl TabKey {
    fn message(self, project_id: ProjectId) -> NotebookMsg {
        match self {
            TabKey::Save => NotebookMsg::SavePressed { project_id },
            TabKey::CycleView => NotebookMsg::ViewCycled { project_id },
            TabKey::NextProblem => NotebookMsg::NextProblemRequested { project_id },
            TabKey::InsertMeasurement => NotebookMsg::InsertPressed {
                project_id,
                insertion: Insertion::Block(AnnotationKind::Measurement),
            },
            TabKey::PickerUp => NotebookMsg::PickerMoved {
                project_id,
                down: false,
            },
            TabKey::PickerDown => NotebookMsg::PickerMoved {
                project_id,
                down: true,
            },
            TabKey::Escape => NotebookMsg::EscapePressed { project_id },
            TabKey::Find => NotebookMsg::FindOpened { project_id },
            TabKey::FindNext => NotebookMsg::FindStepped {
                project_id,
                forward: true,
            },
            TabKey::FindPrevious => NotebookMsg::FindStepped {
                project_id,
                forward: false,
            },
        }
    }
}

impl Signex {
    /// The notebook tab's key for `event` in `window`, when the window
    /// shows a notebook tab and no overlay over it takes the key first.
    pub(crate) fn notebook_key(
        &self,
        window: iced::window::Id,
        event: &keyboard::Event,
    ) -> Option<Message> {
        let keyboard::Event::KeyPressed { key, modifiers, .. } = event else {
            return None;
        };
        let shown = self
            .document_state
            .tab_shown_in_window(window, &self.ui_state)?;
        let id = shown.kind.as_notebook()?;
        let tab = self.ui_state.notebook_tabs.get(&id)?;
        // Esc also closes the page's menu, the find bar, the side panel
        // open over the editor and the badge banner (decision Q12).
        let closable = tab.block_menu
            || tab.preview.menu.is_some()
            || tab.find.is_some()
            || tab.panes.side_open
            || tab.from_schematic.origin.is_some();
        // The open find bar's steps (Shift+Enter among them) come first.
        if let Some(found) = find_key(key, *modifiers, tab.find.is_some()) {
            return Some(Message::from(found.message(id)));
        }
        // #2977: Shift+Enter (in a cell only: elsewhere the editor types a
        // line break, Caner 2026-11-28), Ctrl+Shift+Enter, and Esc while
        // cells run; the picker and the Block menu take their keys first,
        // and Esc closes what is open over the editor before it stops cells.
        let in_cell = self
            .document_state
            .notebooks
            .get(&id)
            .is_some_and(|doc| tab.cursor_in_cell(doc));
        if tab.picker.is_none()
            && !tab.block_menu
            && let Some(found) = crate::app::notebook_cells::keys::cell_key(
                key,
                *modifiers,
                tab.cells.is_running(),
                in_cell,
            )
            && (found != CellKey::Stop
                || (!closable && self.escape_overlay_message().is_none()))
        {
            use crate::app::notebook_cells::NotebookCellsMsg as C;
            let project_id = id;
            return Some(Message::from(match found {
                CellKey::RunCell => C::RunCellPressed { project_id },
                CellKey::RunAll => C::RunAllPressed { project_id },
                CellKey::Stop => C::StopPressed { project_id },
            }));
        }
        let found = tab_key(key, *modifiers, tab.picker.is_some(), closable)?;
        if found == TabKey::Escape && self.escape_overlay_message().is_some() {
            return None;
        }
        Some(Message::from(found.message(id)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(c: &str) -> Key {
        Key::Character(c.into())
    }

    #[test]
    fn the_drawn_keys_are_read() {
        let ctrl = Modifiers::COMMAND;
        let ctrl_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        assert_eq!(tab_key(&ch("s"), ctrl, false, false), Some(TabKey::Save));
        assert_eq!(
            tab_key(&ch("\\"), ctrl, false, false),
            Some(TabKey::CycleView)
        );
        assert_eq!(
            tab_key(&ch("M"), ctrl_shift, false, false),
            Some(TabKey::InsertMeasurement)
        );
        assert_eq!(
            tab_key(&Key::Named(Named::F8), Modifiers::empty(), false, false),
            Some(TabKey::NextProblem)
        );
        assert_eq!(tab_key(&ch("s"), Modifiers::empty(), false, false), None);
    }

    #[test]
    fn arrows_and_escape_are_the_pickers_only_while_it_is_open() {
        let none = Modifiers::empty();
        let up = Key::Named(Named::ArrowUp);
        let esc = Key::Named(Named::Escape);
        assert_eq!(tab_key(&up, none, true, false), Some(TabKey::PickerUp));
        assert_eq!(tab_key(&up, none, false, false), None, "the editor's own");
        assert_eq!(tab_key(&esc, none, false, true), Some(TabKey::Escape));
        assert_eq!(tab_key(&esc, none, false, false), None);
    }

    #[test]
    fn ctrl_f_opens_find_and_its_steps_are_its_only_while_it_is_open() {
        let (none, shift) = (Modifiers::empty(), Modifiers::SHIFT);
        let (f3, enter) = (Key::Named(Named::F3), Key::Named(Named::Enter));
        assert_eq!(
            find_key(&ch("f"), Modifiers::COMMAND, false),
            Some(TabKey::Find)
        );
        assert_eq!(find_key(&ch("f"), none, false), None, "typing an f");
        assert_eq!(find_key(&f3, none, true), Some(TabKey::FindNext));
        assert_eq!(find_key(&f3, shift, true), Some(TabKey::FindPrevious));
        assert_eq!(find_key(&enter, shift, true), Some(TabKey::FindPrevious));
        assert_eq!(find_key(&f3, none, false), None);
        assert_eq!(find_key(&enter, shift, false), None, "the editor's own");
        assert_eq!(find_key(&enter, none, true), None, "the field's submit");
    }
}
