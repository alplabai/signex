//! The Renumber Pads tool's input (mockup row 220). In Click mode a left
//! press on a pad numbers it and a press elsewhere does nothing; Backspace
//! undoes the last click. In Re-enumerate the canvas keeps its usual
//! selection, which is what the tool numbers.

use iced::Point;
use iced::keyboard;
use iced::widget::canvas;

use crate::library::editor::footprint::renumber::{RenumberMode, RenumberMsg};
use crate::library::editor::footprint::state::EditorMode;
use crate::library::messages::{EditorMsg, FootprintEditorMsg, LibraryMessage};

use super::super::{FootprintCanvas, FootprintCanvasState};

impl FootprintCanvas<'_> {
    fn renumber_event(&self, msg: RenumberMsg) -> LibraryMessage {
        LibraryMessage::EditorEvent {
            library_path: self.address.library_path.clone(),
            table: self.address.table.clone(),
            row_id: self.address.row_id,
            msg: EditorMsg::Footprint(FootprintEditorMsg::Renumber(msg)),
        }
    }

    /// Whether the tool is in Click mode, where it owns the left press.
    fn renumber_clicks(&self) -> bool {
        self.state.mode == EditorMode::Normal
            && self
                .state
                .renumber
                .as_ref()
                .is_some_and(|s| s.mode == RenumberMode::Click)
    }

    /// The left press of Click to renumber: the pad under the cursor, or
    /// nothing; either way it is the tool's and no grab, drag or box starts.
    pub(super) fn try_renumber_click(
        &self,
        cstate: &FootprintCanvasState,
        cursor_pos: Point,
    ) -> Option<canvas::Action<LibraryMessage>> {
        if !self.renumber_clicks() {
            return None;
        }
        let world = cstate.screen_to_world(cursor_pos);
        let Some(idx) = self.state.pad_at(self.content, world.0, world.1) else {
            return Some(canvas::Action::capture());
        };
        self.cache.clear();
        let click = self.renumber_event(RenumberMsg::PadClicked(idx));
        Some(canvas::Action::publish(click).and_capture())
    }

    /// Backspace in Click mode undoes the last click.
    pub(super) fn key_renumber(
        &self,
        key: &keyboard::Key,
        modifiers: &keyboard::Modifiers,
    ) -> Option<canvas::Action<LibraryMessage>> {
        if !self.renumber_clicks()
            || modifiers.command()
            || modifiers.alt()
            || !matches!(key, keyboard::Key::Named(keyboard::key::Named::Backspace))
        {
            return None;
        }
        self.cache.clear();
        let undo = self.renumber_event(RenumberMsg::LastClickUndone);
        Some(canvas::Action::publish(undo).and_capture())
    }
}
