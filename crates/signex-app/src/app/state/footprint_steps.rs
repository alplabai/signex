//! Whether a footprint has an undo or redo step to take.

use std::path::Path;

use super::DocumentState;

impl DocumentState {
    /// `(can_undo, can_redo)` of the footprint at `path`; `None` while an
    /// Import DXF card over it is open (`card_is_open`): the card holds the
    /// sketch, so no step may run under it (#2818).
    pub(crate) fn footprint_steps(&self, path: &Path, card_is_open: bool) -> Option<(bool, bool)> {
        if card_is_open {
            return None;
        }
        let history = (self.footprint_editors.get(path)).map(|held| &held.draft.history);
        Some(history.map_or((false, false), |steps| (steps.can_undo(), steps.can_redo())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{FootprintDocument, Signex};

    #[test]
    fn an_open_import_card_holds_the_steps_of_a_footprint() {
        let path = Path::new("/w/f.snxfpt");
        let mut docs = Signex::new().0.document_state;
        assert_eq!(docs.footprint_steps(path, false), Some((false, false)));

        let footprint = signex_library::Footprint::empty("F");
        let file = signex_library::FootprintFile::from_footprint(footprint);
        let mut editor = FootprintDocument::new(path.to_path_buf(), file);
        editor.push_history();
        docs.footprint_editors.insert(path.to_path_buf(), editor);
        assert_eq!(docs.footprint_steps(path, false), Some((true, false)));
        assert_eq!(docs.footprint_steps(path, true), None, "the card is open");
    }
}
