//! What the window knows of how a paste is numbered. The numbering itself is
//! the core's (`core/paste_numbering.rs`, `state/paste_numbering.rs`).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use signex_types::designator::{SheetPrefixes, seed_counters};

use crate::app::Signex;
use crate::app::core::paste_numbering::{PasteFacts, PasteNumbering};
use crate::app::sheet_in_view::project_of_sheet_in_view;
use crate::paste_prefs::PasteDesignators;

impl Signex {
    /// What the window holds for a paste onto `target`: the mode a Smart
    /// Paste on the cursor was given (mockup row 155), the project's numbers
    /// read when the last paste began, and the sheet prefixes of the project
    /// in view. Without a read (none was needed or it was for another sheet)
    /// the live sheet alone is counted.
    pub(crate) fn paste_facts(&self, target: &Path) -> PasteFacts {
        facts_held(self, target)
    }

    /// The numbering for a paste onto `target`, in the saved preference's
    /// mode, or the mode a Smart Paste on the cursor was given.
    pub(crate) fn paste_numbering(&self, target: &Path) -> PasteNumbering {
        self.document_state
            .paste_numbering(target, self.paste_facts(target))
    }

    /// The numbering for a paste onto `target` in `mode`.
    pub(crate) fn paste_numbering_with(
        &self,
        target: &Path,
        mode: PasteDesignators,
    ) -> PasteNumbering {
        let facts = PasteFacts {
            mode: Some(mode),
            ..self.paste_facts(target)
        };
        self.document_state.paste_numbering(target, facts)
    }

    /// The numbering for a paste onto `target` in `mode`, from the project's
    /// `counters` and `used` designators as read.
    pub(crate) fn paste_numbering_over(
        &self,
        target: &Path,
        mode: PasteDesignators,
        counters: HashMap<String, u32>,
        used: HashSet<String>,
    ) -> PasteNumbering {
        let facts = PasteFacts {
            mode: Some(mode),
            counters,
            used,
            prefixes: self.paste_sheet_prefixes(),
        };
        self.document_state.paste_numbering(target, facts)
    }

    /// The stored sheet prefixes of the active project when it numbers by
    /// sheet prefix (#3458); `None` otherwise, which pastes as before.
    fn paste_sheet_prefixes(&self) -> Option<SheetPrefixes> {
        crate::app::handlers::erc::StoredSheetPrefixes::of(project_of_sheet_in_view(self))
            .map(|stored| stored.known())
    }

    /// The numbering for a paste onto `board`, in the saved preference's
    /// mode: the board's own designators are the ones in use.
    pub(crate) fn board_paste_numbering(
        &self,
        board: &signex_types::pcb::PcbBoard,
    ) -> PasteNumbering {
        let references = || board.footprints.iter().map(|fp| fp.reference.trim());
        PasteNumbering::new(
            self.document_state.settings.paste_designators,
            seed_counters(references()),
        )
        .with_used(references().map(str::to_owned).collect())
    }
}

fn facts_held(app: &Signex, target: &Path) -> PasteFacts {
    let read = app
        .interaction_state
        .paste_counters
        .as_ref()
        .filter(|c| c.target == target);
    PasteFacts {
        mode: app.interaction_state.paste_designators_override,
        counters: read.map(|c| c.counters.clone()).unwrap_or_default(),
        used: read.map(|c| c.used.clone()).unwrap_or_default(),
        prefixes: app.paste_sheet_prefixes(),
    }
}
