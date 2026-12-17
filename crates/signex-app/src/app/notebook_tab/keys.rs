//! The notebook tab's keys (mockup row 195, "Keyboard"): Ctrl+S saves the
//! notebook, Ctrl+\ cycles Source, Split and Preview, F8 goes to the next
//! problem, Ctrl+Shift+M inserts a measurement; while the reference picker
//! is open Up and Down move its highlight and Esc closes it (Esc closes the
//! Block menu, the page's menu, the find bar, the side panel open over the
//! editor and the badge banner too). Ctrl+F opens the find bar and F3 /
//! Shift+F3 step it while it is open; Enter and Shift+Enter step it only in
//! its field, which takes them itself (`view::find`). Typing `@` in the
//! editor opens the picker (`edit::act`). The Python cells' keys
//! (Shift+Enter, Ctrl+Shift+Enter, Esc while cells run) are
//! `notebook_cells::keys`': Shift+Enter in a cell runs it even with the
//! find bar open, and Esc closes what is open over the editor before it
//! stops a run (DECISIONS 2026-11-29). With the page holding the keyboard
//! (#3212), Tab and Shift+Tab move through its references, Enter
//! cross-probes the focused one and the context-menu key opens its menu.
//! Each is claimed only while the tab is the one shown.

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
    ReferenceNext,
    ReferencePrevious,
    ReferenceActivated,
    ReferenceMenu,
    CompletionUp,
    CompletionDown,
    CompletionAccept,
}

/// The `#wav…` completion's keys (#3522) while it is open: Up and Down move
/// its highlight, Enter and Tab write the highlighted block. The editor
/// leaves these keys to it then (`view::editor`); Esc closes it as it
/// closes the picker.
pub(super) fn completion_key(key: &Key, modifiers: Modifiers, open: bool) -> Option<TabKey> {
    if !open || !modifiers.is_empty() {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::ArrowUp) => Some(TabKey::CompletionUp),
        Key::Named(Named::ArrowDown) => Some(TabKey::CompletionDown),
        Key::Named(Named::Enter | Named::Tab) => Some(TabKey::CompletionAccept),
        _ => None,
    }
}

/// The page's keys (#3212): Tab and Shift+Tab while the page holds the
/// keyboard, Enter and the context-menu key on its focused reference.
/// Nothing while the picker or the find bar has the keys.
pub(super) fn page_key(key: &Key, modifiers: Modifiers, at: KeySituation) -> Option<TabKey> {
    if !at.page_keys || at.picker || at.find_open {
        return None;
    }
    match key.as_ref() {
        Key::Named(Named::Tab) if modifiers.is_empty() => Some(TabKey::ReferenceNext),
        Key::Named(Named::Tab) if modifiers == Modifiers::SHIFT => Some(TabKey::ReferencePrevious),
        Key::Named(Named::Enter) if modifiers.is_empty() && at.focused => {
            Some(TabKey::ReferenceActivated)
        }
        Key::Named(Named::ContextMenu) if modifiers.is_empty() && at.focused => {
            Some(TabKey::ReferenceMenu)
        }
        _ => None,
    }
}

/// The find bar's keys (#3101, Q29): Ctrl+F opens it; while it is open F3
/// and Shift+F3 step through the matches. Enter and Shift+Enter are the
/// field's own (`FindSubmitted`); outside it Shift+Enter is the editor's
/// or a cell's (DECISIONS 2026-11-29).
pub(super) fn find_key(key: &Key, modifiers: Modifiers, open: bool) -> Option<TabKey> {
    let command = modifiers.command() && !modifiers.alt();
    let shift_only = modifiers == Modifiers::SHIFT;
    match key.as_ref() {
        Key::Character(c) if command && !modifiers.shift() && c.eq_ignore_ascii_case("f") => {
            Some(TabKey::Find)
        }
        Key::Named(Named::F3) if open && modifiers.is_empty() => Some(TabKey::FindNext),
        Key::Named(Named::F3) if open && shift_only => Some(TabKey::FindPrevious),
        _ => None,
    }
}

/// What the tab's keys read of the tab: what is open over the editor and
/// where the cursor is.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct KeySituation {
    pub picker: bool,
    pub block_menu: bool,
    /// Something Esc closes is open: the Block menu, the page's menu, the
    /// find bar, the side panel over the editor or the badge banner.
    pub closable: bool,
    pub find_open: bool,
    /// The editor's cursor is in a Python cell.
    pub in_cell: bool,
    /// Cells are running.
    pub running: bool,
    /// An app overlay over the tab takes Esc first.
    pub overlay: bool,
    /// The preview's page holds the keyboard (#3212).
    pub page_keys: bool,
    /// A reference on the page has the focus.
    pub focused: bool,
    /// The `#wav…` completion is open (#3522).
    pub completion: bool,
}

/// What a key on the tab is routed to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RoutedKey {
    Tab(TabKey),
    Cell(CellKey),
}

/// The key `key` with `modifiers` routed in `at`: the find bar's keys,
/// then the cells' (the picker and the Block menu take theirs first; Esc
/// stops a run only when nothing is open to close), then the tab's.
pub(super) fn route_key(key: &Key, modifiers: Modifiers, at: KeySituation) -> Option<RoutedKey> {
    if let Some(found) = completion_key(key, modifiers, at.completion) {
        return Some(RoutedKey::Tab(found));
    }
    if let Some(found) = find_key(key, modifiers, at.find_open) {
        return Some(RoutedKey::Tab(found));
    }
    if let Some(found) = page_key(key, modifiers, at) {
        return Some(RoutedKey::Tab(found));
    }
    if !at.picker
        && !at.block_menu
        && let Some(found) =
            crate::app::notebook_cells::keys::cell_key(key, modifiers, at.running, at.in_cell)
        && (found != CellKey::Stop || (!at.closable && !at.overlay))
    {
        return Some(RoutedKey::Cell(found));
    }
    let found = tab_key(key, modifiers, at.picker, at.closable)?;
    if found == TabKey::Escape && at.overlay {
        return None;
    }
    Some(RoutedKey::Tab(found))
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
            TabKey::ReferenceNext => NotebookMsg::ReferenceFocusStepped {
                project_id,
                forward: true,
            },
            TabKey::ReferencePrevious => NotebookMsg::ReferenceFocusStepped {
                project_id,
                forward: false,
            },
            TabKey::ReferenceActivated => NotebookMsg::FocusedReferenceActivated { project_id },
            TabKey::ReferenceMenu => NotebookMsg::FocusedReferenceMenuRequested { project_id },
            TabKey::CompletionUp | TabKey::CompletionDown => {
                NotebookMsg::Timing(super::TimingMsg::CompletionMoved {
                    project_id,
                    down: self == TabKey::CompletionDown,
                })
            }
            TabKey::CompletionAccept => NotebookMsg::Timing(super::TimingMsg::CompletionAccepted {
                project_id,
                row: None,
            }),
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
        let at = KeySituation {
            picker: tab.picker.is_some(),
            block_menu: tab.block_menu,
            closable: tab.block_menu
                || tab.timing.completion.is_some()
                || tab.timing.figure_menu.is_some()
                || tab.preview.menu.is_some()
                || tab.find.is_some()
                || tab.panes.side_open
                || tab.from_schematic.origin.is_some(),
            find_open: tab.find.is_some(),
            // #2977: Shift+Enter runs a cell only with the cursor in one;
            // elsewhere the editor types a line break (Caner 2026-11-28).
            in_cell: self
                .document_state
                .notebooks
                .get(&id)
                .is_some_and(|doc| tab.cursor_in_cell(doc)),
            running: tab.cells.is_running(),
            overlay: self.escape_overlay_message().is_some(),
            page_keys: tab.preview.has_keys && tab.view.shows_preview(),
            focused: tab.preview.focus.is_some(),
            completion: tab.timing.completion.is_some(),
        };
        let project_id = id;
        Some(match route_key(key, *modifiers, at)? {
            RoutedKey::Tab(found) => Message::from(found.message(project_id)),
            RoutedKey::Cell(found) => {
                use crate::app::notebook_cells::NotebookCellsMsg as C;
                Message::from(match found {
                    CellKey::RunCell => C::RunCellPressed { project_id },
                    CellKey::RunAll => C::RunAllPressed { project_id },
                    CellKey::Stop => C::StopPressed { project_id },
                })
            }
        })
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
        assert_eq!(find_key(&f3, none, false), None);
        // Enter and Shift+Enter step only in the field, which takes them
        // itself; outside it they are the editor's or a cell's
        // (DECISIONS 2026-11-29).
        assert_eq!(
            find_key(&enter, shift, true),
            None,
            "a cell's or the editor's"
        );
        assert_eq!(find_key(&enter, shift, false), None, "the editor's own");
        assert_eq!(find_key(&enter, none, true), None, "the field's submit");
    }

    /// #3212: Tab and Shift+Tab are the page's while it holds the keys;
    /// Enter and the context-menu key only with a reference focused.
    #[test]
    fn the_page_takes_tab_enter_and_the_menu_key_only_while_it_has_the_keys() {
        let (none, shift) = (Modifiers::empty(), Modifiers::SHIFT);
        let tab = Key::Named(Named::Tab);
        let (enter, menu) = (Key::Named(Named::Enter), Key::Named(Named::ContextMenu));
        let page = KeySituation {
            page_keys: true,
            ..KeySituation::default()
        };
        assert_eq!(page_key(&tab, none, page), Some(TabKey::ReferenceNext));
        assert_eq!(page_key(&tab, shift, page), Some(TabKey::ReferencePrevious));
        assert_eq!(page_key(&enter, none, page), None, "nothing focused");
        let focused = KeySituation {
            focused: true,
            ..page
        };
        assert_eq!(
            page_key(&enter, none, focused),
            Some(TabKey::ReferenceActivated)
        );
        assert_eq!(page_key(&menu, none, focused), Some(TabKey::ReferenceMenu));
        assert_eq!(page_key(&enter, shift, focused), None);
        let editor = KeySituation {
            page_keys: false,
            ..focused
        };
        assert_eq!(page_key(&tab, none, editor), None, "the editor's own");
        let find = KeySituation {
            find_open: true,
            ..focused
        };
        assert_eq!(page_key(&tab, none, find), None, "the find bar's");
        assert_eq!(
            route_key(&tab, none, page),
            Some(RoutedKey::Tab(TabKey::ReferenceNext))
        );
    }

    /// DECISIONS 2026-11-29: Shift+Enter in a Python cell runs the cell,
    /// the find bar open or not.
    #[test]
    fn shift_enter_in_a_cell_runs_it_with_the_find_bar_open() {
        let enter = Key::Named(Named::Enter);
        let find_open = KeySituation {
            closable: true,
            find_open: true,
            in_cell: true,
            ..KeySituation::default()
        };
        assert_eq!(
            route_key(&enter, Modifiers::SHIFT, find_open),
            Some(RoutedKey::Cell(CellKey::RunCell))
        );
        let outside = KeySituation {
            in_cell: false,
            ..find_open
        };
        assert_eq!(
            route_key(&enter, Modifiers::SHIFT, outside),
            None,
            "outside a cell the editor types a line break"
        );
    }

    /// DECISIONS 2026-11-29: with something open over the editor, Esc
    /// closes it and does not stop the running cells; with nothing open it
    /// stops them.
    #[test]
    fn esc_closes_what_is_open_before_it_stops_running_cells() {
        let esc = Key::Named(Named::Escape);
        let none = Modifiers::empty();
        let running = KeySituation {
            running: true,
            ..KeySituation::default()
        };
        assert_eq!(
            route_key(&esc, none, running),
            Some(RoutedKey::Cell(CellKey::Stop))
        );
        let find_open = KeySituation {
            closable: true,
            find_open: true,
            ..running
        };
        assert_eq!(
            route_key(&esc, none, find_open),
            Some(RoutedKey::Tab(TabKey::Escape))
        );
        let menu_open = KeySituation {
            closable: true,
            block_menu: true,
            ..running
        };
        assert_eq!(
            route_key(&esc, none, menu_open),
            Some(RoutedKey::Tab(TabKey::Escape))
        );
        let overlay = KeySituation {
            overlay: true,
            ..find_open
        };
        assert_eq!(
            route_key(&esc, none, overlay),
            None,
            "the app overlay takes Esc"
        );
    }
}
