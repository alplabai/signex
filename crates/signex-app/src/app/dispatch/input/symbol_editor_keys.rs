//! The key the symbol editor menu shows beside Move Selection, Rotate
//! Selection, Flip Selection or Select All runs that row while the main
//! window shows a symbol editor (#2602). The key is the one-stroke binding
//! the active keymap gives the row's command, so rebinding it moves both
//! the menu text and the key that runs it. Keys the canvas handles itself
//! (Space, Ctrl+A, Delete) are claimed there first and never reach here.

use iced::keyboard;

use super::{Claim, InputTarget};
use crate::app::{Message, Signex};
use crate::keymap::KeyStroke;
use crate::library::editor::symbol::context_menu::{
    FLIP_SELECTION_COMMAND, MOVE_SELECTION_COMMAND, ROTATE_SELECTION_COMMAND, SELECT_ALL_COMMAND,
};
use crate::library::messages::{
    LibraryMessage, PrimitiveEdit, SymbolEditorMsg, SymbolRotatePivotMsg, SymbolSelectionMsg,
};

/// The row commands a key runs over the symbol editor, and what each runs.
fn row_message(command: &str) -> Option<SymbolEditorMsg> {
    Some(match command {
        MOVE_SELECTION_COMMAND => SymbolEditorMsg::MoveByOpen,
        ROTATE_SELECTION_COMMAND => SymbolEditorMsg::RotateSelected {
            clockwise: false,
            pivot: SymbolRotatePivotMsg::WorldOrigin,
        },
        FLIP_SELECTION_COMMAND => SymbolEditorMsg::FlipSelected,
        SELECT_ALL_COMMAND => SymbolEditorMsg::Select(SymbolSelectionMsg::All),
        _ => return None,
    })
}

const ROW_COMMANDS: [&str; 4] = [
    MOVE_SELECTION_COMMAND,
    ROTATE_SELECTION_COMMAND,
    FLIP_SELECTION_COMMAND,
    SELECT_ALL_COMMAND,
];

impl Signex {
    /// Claim a row's key in the main window while its active tab is a
    /// symbol editor with no Move Selection By dialog open. A held key runs
    /// the row once: its repeats are swallowed.
    pub(super) fn claim_symbol_editor_key(
        &self,
        target: InputTarget,
        event: &keyboard::Event,
    ) -> Claim {
        let keyboard::Event::KeyPressed {
            key,
            physical_key,
            modifiers,
            repeat,
            ..
        } = event
        else {
            return Claim::Pass;
        };
        if target != InputTarget::Main || self.has_blocking_modal() {
            return Claim::Pass;
        }
        // A chord the keymap is half-way through takes the next key: a row
        // key must not run its row and leave the chord pending.
        if !self.ui_state.keymap_pending_sequence.is_empty() {
            return Claim::Pass;
        }
        let docs = &self.document_state;
        let Some(path) = docs
            .tabs
            .get(docs.active_tab)
            .and_then(|tab| tab.kind.as_symbol_editor())
        else {
            return Claim::Pass;
        };
        if docs
            .symbol_editors
            .get(path)
            .is_none_or(|editor| editor.gui.move_by.is_some())
        {
            return Claim::Pass;
        }
        let logical = KeyStroke::from_iced(key, *modifiers);
        let physical = KeyStroke::physical_fallback(key, *physical_key, *modifiers);
        let keymap = &self.ui_state.active_keymap;
        let pressed = |command: &str| match keymap.shown_sequence_for_id(command) {
            Some([hinted]) => logical.as_ref() == Some(hinted) || physical.as_ref() == Some(hinted),
            _ => false,
        };
        let Some(msg) = ROW_COMMANDS
            .into_iter()
            .find(|command| pressed(command))
            .and_then(row_message)
        else {
            return Claim::Pass;
        };
        if *repeat {
            return Claim::Swallow;
        }
        Claim::consume(Message::Library(LibraryMessage::PrimitiveEditorEvent {
            path: path.clone(),
            msg: PrimitiveEdit::Symbol(msg),
        }))
    }
}
