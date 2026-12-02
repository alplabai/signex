//! The key the symbol editor menu shows beside Move Selection, Rotate
//! Selection, Flip Selection, Select All or Delete runs that row while a
//! window shows a symbol editor: the main window's active tab (#2602) or an
//! undocked symbol window (#3230). The key is the one-stroke binding the
//! active keymap gives the row's command, so rebinding it moves both the
//! menu text and the key that runs it, and an unbound command has no key.
//! The symbol canvas handles none of these itself.

use iced::keyboard;

use super::{Claim, InputTarget};
use crate::app::state::WindowKind;
use crate::app::{Message, Signex};
use crate::keymap::{KeyStroke, ShortcutContext};
use crate::library::editor::symbol::context_menu::{
    DELETE_COMMAND, FLIP_SELECTION_COMMAND, MOVE_SELECTION_COMMAND, ROTATE_SELECTION_COMMAND,
    SELECT_ALL_COMMAND,
};
use crate::library::messages::{
    LibraryMessage, PrimitiveEdit, SymbolEditorMsg, SymbolRotatePivotMsg, SymbolSelectionMsg,
};

/// Rotate Selection's clockwise twin; it has no menu row of its own.
const ROTATE_CLOCKWISE_COMMAND: &str = "rotate_clockwise";

/// The commands a key runs over the symbol editor.
const ROW_COMMANDS: [&str; 6] = [
    MOVE_SELECTION_COMMAND,
    ROTATE_SELECTION_COMMAND,
    ROTATE_CLOCKWISE_COMMAND,
    FLIP_SELECTION_COMMAND,
    SELECT_ALL_COMMAND,
    DELETE_COMMAND,
];

/// What a command runs. Alt held on a rotate key turns about each item's
/// own centre instead of the world origin.
fn row_message(command: &str, alt_held: bool) -> Option<SymbolEditorMsg> {
    let pivot = if alt_held {
        SymbolRotatePivotMsg::GeometryCenter
    } else {
        SymbolRotatePivotMsg::WorldOrigin
    };
    Some(match command {
        MOVE_SELECTION_COMMAND => SymbolEditorMsg::MoveByOpen,
        ROTATE_SELECTION_COMMAND => SymbolEditorMsg::RotateSelected {
            clockwise: false,
            pivot,
        },
        ROTATE_CLOCKWISE_COMMAND => SymbolEditorMsg::RotateSelected {
            clockwise: true,
            pivot,
        },
        FLIP_SELECTION_COMMAND => SymbolEditorMsg::FlipSelected,
        SELECT_ALL_COMMAND => SymbolEditorMsg::Select(SymbolSelectionMsg::All),
        DELETE_COMMAND => SymbolEditorMsg::DeleteSelected,
        _ => return None,
    })
}

fn is_rotate(command: &str) -> bool {
    command == ROTATE_SELECTION_COMMAND || command == ROTATE_CLOCKWISE_COMMAND
}

impl Signex {
    /// The symbol document the window shows, if it shows one: the main
    /// window's active tab, or an undocked window's own tab.
    fn symbol_editor_path(
        &self,
        target: InputTarget,
        window: iced::window::Id,
    ) -> Option<&std::path::PathBuf> {
        let docs = &self.document_state;
        match target {
            InputTarget::Main => docs
                .tabs
                .get(docs.active_tab)
                .and_then(|tab| tab.kind.as_symbol_editor()),
            InputTarget::UndockedTab => match self.ui_state.windows.get(&window) {
                Some(WindowKind::UndockedTab { path, .. }) => docs
                    .symbol_editors
                    .get_key_value(path)
                    .map(|(path, _)| path),
                _ => None,
            },
            _ => None,
        }
    }

    /// Claim a row's key in a window showing a symbol editor with no Move
    /// Selection By dialog open. A held key runs the row once: its repeats
    /// are swallowed.
    pub(super) fn claim_symbol_editor_key(
        &self,
        target: InputTarget,
        window: iced::window::Id,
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
        if self.has_blocking_modal() {
            return Claim::Pass;
        }
        // A chord the keymap is half-way through takes the next key: a row
        // key must not run its row and leave the chord pending.
        if !self.ui_state.keymap_pending_sequence.is_empty() {
            return Claim::Pass;
        }
        let Some(path) = self.symbol_editor_path(target, window) else {
            return Claim::Pass;
        };
        if self
            .document_state
            .symbol_editors
            .get(path)
            .is_none_or(|editor| editor.gui.move_by.is_some())
        {
            return Claim::Pass;
        }
        let logical = KeyStroke::from_iced(key, *modifiers);
        let physical = KeyStroke::physical_fallback(key, *physical_key, *modifiers);
        let keymap = &self.ui_state.active_keymap;
        // The hinted key, or one more key the profile gives the command in
        // the Library context (Backspace for Delete, #3230).
        let bound_to = |stroke: &Option<KeyStroke>, command: &str| {
            let one_stroke = |sequence: &[KeyStroke]| match sequence {
                [only] => stroke.as_ref() == Some(only),
                _ => false,
            };
            keymap
                .shown_sequence_for_id(command)
                .is_some_and(one_stroke)
                || keymap
                    .sequences_in_context_for_id(command, ShortcutContext::Library)
                    .into_iter()
                    .any(one_stroke)
        };
        let without_alt = |stroke: &Option<KeyStroke>| {
            stroke.clone().map(|mut stroke| {
                stroke.modifiers.alt = false;
                stroke
            })
        };
        let pressed = |command: &str| bound_to(&logical, command) || bound_to(&physical, command);
        // A key bound with Alt itself is its own key; otherwise Alt on a
        // rotate key only picks the pivot.
        let pressed_with_alt_as_pivot = |command: &str| {
            modifiers.alt()
                && is_rotate(command)
                && (bound_to(&without_alt(&logical), command)
                    || bound_to(&without_alt(&physical), command))
        };
        let Some((command, alt_pivot)) = ROW_COMMANDS.into_iter().find_map(|command| {
            if pressed(command) {
                Some((command, false))
            } else if pressed_with_alt_as_pivot(command) {
                Some((command, true))
            } else {
                None
            }
        }) else {
            return Claim::Pass;
        };
        let Some(msg) = row_message(command, alt_pivot) else {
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
