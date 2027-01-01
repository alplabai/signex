//! What a pasted part is called, per the "Designators on paste" preference.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use signex_engine::PlacementPayload;
use signex_types::designator::{
    SheetPrefixes, merge_counters, seed_counted_prefixes, seed_counters, split_counted_reference,
    take_next,
};

use crate::app::Signex;
use crate::app::sheet_in_view::project_of_sheet_in_view;
use crate::paste_prefs::PasteDesignators;

/// The numbering of one paste, or of several copies pasted in a row: the
/// preference and, for Next free, the counters the copies share.
pub(crate) struct PasteNumbering {
    mode: PasteDesignators,
    counters: HashMap<String, u32>,
    /// Designators already in use, for Keep unless taken.
    used: HashSet<String>,
    /// Under the sheet prefix scheme only (#3458): the project's stored
    /// prefixes, so `PWR_R5` is counted, renumbered and reset as `PWR_R`.
    prefixes: Option<SheetPrefixes>,
}

impl PasteNumbering {
    pub(crate) fn new(mode: PasteDesignators, counters: HashMap<String, u32>) -> Self {
        Self {
            mode,
            counters,
            used: HashSet::new(),
            prefixes: None,
        }
    }

    /// The same numbering that also knows which designators are in use.
    pub(crate) fn with_used(mut self, used: HashSet<String>) -> Self {
        self.used = used;
        self
    }

    /// The same numbering under the sheet prefix scheme's stored prefixes
    /// (#3458); `None` numbers as before the scheme existed.
    pub(crate) fn with_sheet_prefixes(mut self, prefixes: Option<SheetPrefixes>) -> Self {
        self.prefixes = prefixes;
        self
    }

    /// The prefix `old` is counted under: `PWR_R` for `PWR_R5` under the
    /// sheet prefix scheme, its letters otherwise.
    fn counted<'r>(&self, old: &'r str) -> (&'r str, Option<u32>) {
        split_counted_reference(old, self.prefixes.as_ref())
    }

    /// The designator a part called `old` gets under Keep unless taken: `None`
    /// keeps it (unnumbered, or free), otherwise the next number above every
    /// one in use. Either way the result counts as used for the next part.
    fn keep_if_free(&mut self, old: &str) -> Option<String> {
        let (prefix, number) = self.counted(old);
        let number = number.filter(|_| !prefix.is_empty())?;
        if self.used.insert(old.to_owned()) {
            let highest = self.counters.entry(prefix.to_owned()).or_insert(0);
            *highest = (*highest).max(number);
            return None;
        }
        let new = take_next(prefix, &mut self.counters)?;
        self.used.insert(new.clone());
        Some(new)
    }

    /// `payload` with the designators the preference gives its parts. The
    /// units of one part always stay one part.
    pub(crate) fn apply(&mut self, payload: &PlacementPayload) -> PlacementPayload {
        match self.mode {
            PasteDesignators::Keep => payload.clone(),
            _ => payload.redesignate_parts(|old| self.rename(old)),
        }
    }

    /// The designator a pasted part called `old` gets, `None` to keep it:
    /// the one rule for sheet and board pastes (#2361).
    pub(crate) fn rename(&mut self, old: &str) -> Option<String> {
        match self.mode {
            PasteDesignators::Keep => None,
            PasteDesignators::KeepIfFree => self.keep_if_free(old),
            PasteDesignators::Reset => {
                let prefix = self.counted(old).0;
                (!prefix.is_empty()).then(|| format!("{prefix}?"))
            }
            PasteDesignators::NextFree => {
                let prefix = self.counted(old).0;
                if prefix.is_empty() {
                    return None;
                }
                take_next(prefix, &mut self.counters)
            }
        }
    }
}

impl Signex {
    /// The numbering for a paste onto `target`, in the saved preference's
    /// mode, or the mode a Smart Paste on the cursor was given (mockup row 155).
    pub(crate) fn paste_numbering(&self, target: &Path) -> PasteNumbering {
        let mode = self
            .document_state
            .settings
            .effective_paste_designators(self.interaction_state.paste_designators_override);
        self.paste_numbering_with(target, mode)
    }

    /// The numbering for a paste onto `target` in `mode`. Next free starts
    /// from the project's numbers read when the paste began and folds in what
    /// the target's live document holds now, so an edit made since (a stamp's
    /// earlier click included) is counted too. Without a read (none was
    /// needed or it was for another sheet) the live sheet alone is counted.
    pub(crate) fn paste_numbering_with(
        &self,
        target: &Path,
        mode: PasteDesignators,
    ) -> PasteNumbering {
        if !mode.reads_project() {
            return PasteNumbering::new(mode, HashMap::new())
                .with_sheet_prefixes(self.paste_sheet_prefixes());
        }
        let read = self
            .interaction_state
            .paste_counters
            .as_ref()
            .filter(|c| c.target == target);
        let counters = read.map(|c| c.counters.clone()).unwrap_or_default();
        let used = read.map(|c| c.used.clone()).unwrap_or_default();
        self.paste_numbering_over(target, mode, counters, used)
    }

    /// The numbering for a paste onto `target` in `mode`, from the project's
    /// `counters` and `used` designators as read, with what the target's live
    /// document holds now folded in.
    pub(crate) fn paste_numbering_over(
        &self,
        target: &Path,
        mode: PasteDesignators,
        mut counters: HashMap<String, u32>,
        mut used: HashSet<String>,
    ) -> PasteNumbering {
        let prefixes = self.paste_sheet_prefixes();
        if !mode.reads_project() {
            return PasteNumbering::new(mode, HashMap::new()).with_sheet_prefixes(prefixes);
        }
        if let Some(live) = self.document_state.engines.get(target) {
            let references = || {
                live.document()
                    .symbols
                    .iter()
                    .filter(|s| !s.is_power && !s.reference.starts_with('#'))
                    .map(|s| s.reference.as_str())
            };
            merge_counters(&mut counters, &seed_counters(references()));
            used.extend(references().map(|r| r.trim().to_owned()));
        }
        // Under the sheet prefix scheme (#3458) every designator in use also
        // holds back its sheet prefix's counter (`PWR_R5`: `PWR_R` to 5).
        if let Some(prefixes) = &prefixes {
            let held = seed_counted_prefixes(used.iter().map(String::as_str), Some(prefixes));
            merge_counters(&mut counters, &held);
        }
        PasteNumbering::new(mode, counters)
            .with_used(used)
            .with_sheet_prefixes(prefixes)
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

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::schematic::{SchematicSheet, Symbol};

    fn part(reference: &str, lib: &str, unit: u32) -> Symbol {
        Symbol {
            uuid: uuid::Uuid::now_v7(),
            lib_id: lib.to_owned(),
            reference: reference.to_owned(),
            unit,
            ..Default::default()
        }
    }

    fn payload() -> PlacementPayload {
        PlacementPayload::new(SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            paper_size: "A4".to_owned(),
            symbols: vec![
                part("R1", "lib:r", 1),
                part("U4", "lib:dual", 1),
                part("R2", "lib:r", 1),
                part("U4", "lib:dual", 2),
            ],
            ..Default::default()
        })
    }

    fn references(p: &PlacementPayload) -> Vec<String> {
        p.fragment()
            .symbols
            .iter()
            .map(|s| s.reference.clone())
            .collect()
    }

    #[test]
    fn keep_leaves_the_designators_alone() {
        let mut numbering = PasteNumbering::new(PasteDesignators::Keep, HashMap::new());
        assert_eq!(
            references(&numbering.apply(&payload())),
            ["R1", "U4", "R2", "U4"]
        );
    }

    #[test]
    fn reset_makes_every_part_unnumbered_and_units_still_share_one() {
        let mut numbering = PasteNumbering::new(PasteDesignators::Reset, HashMap::new());
        assert_eq!(
            references(&numbering.apply(&payload())),
            ["R?", "U?", "R?", "U?"]
        );
    }

    #[test]
    fn keep_if_free_renumbers_only_the_parts_whose_designator_is_taken() {
        let counters = seed_counters(["R2", "U1"]);
        let used = HashSet::from(["R2".to_owned(), "U1".to_owned()]);
        let mut numbering =
            PasteNumbering::new(PasteDesignators::KeepIfFree, counters).with_used(used);
        // R1 and U4 (both units) are free and kept; R2 is taken.
        assert_eq!(
            references(&numbering.apply(&payload())),
            ["R1", "U4", "R3", "U4"]
        );
    }

    #[test]
    fn keep_if_free_moves_units_of_a_taken_part_together() {
        let counters = seed_counters(["U4"]);
        let used = HashSet::from(["U4".to_owned()]);
        let mut numbering =
            PasteNumbering::new(PasteDesignators::KeepIfFree, counters).with_used(used);
        assert_eq!(
            references(&numbering.apply(&payload())),
            ["R1", "U5", "R2", "U5"]
        );
    }

    #[test]
    fn keep_if_free_leaves_unannotated_parts_alone() {
        let mut numbering = PasteNumbering::new(PasteDesignators::KeepIfFree, HashMap::new());
        let rq = payload().redesignate_parts(|_| Some("R?".to_owned()));
        assert_eq!(references(&numbering.apply(&rq)), ["R?", "R?", "R?", "R?"]);
    }

    #[test]
    fn next_free_numbers_parts_after_the_project_and_units_share_one() {
        let counters = seed_counters(["R7", "U2", "C9"]);
        let mut numbering = PasteNumbering::new(PasteDesignators::NextFree, counters);
        assert_eq!(
            references(&numbering.apply(&payload())),
            ["R8", "U3", "R9", "U3"]
        );
        // A second copy carries on from the first.
        assert_eq!(
            references(&numbering.apply(&payload())),
            ["R10", "U4", "R11", "U4"]
        );
    }

    /// #3458: a copied `PWR_R5` on a project numbering by sheet prefix.
    fn prefixed_payload() -> PlacementPayload {
        PlacementPayload::new(SchematicSheet {
            uuid: uuid::Uuid::now_v7(),
            paper_size: "A4".to_owned(),
            symbols: vec![part("PWR_R5", "lib:r", 1)],
            ..Default::default()
        })
    }

    fn pwr() -> Option<SheetPrefixes> {
        Some(SheetPrefixes::new(["PWR".to_owned()]))
    }

    /// #3458: under the sheet prefix scheme a taken `PWR_R5` is found and
    /// renumbered on its own counter, Next free gives `PWR_R<n>` and Reset
    /// gives `PWR_R?`; outside it, trunk's answers (`PWR?`, `PWR1`).
    #[test]
    fn a_sheet_prefixed_part_pastes_under_its_whole_prefix() {
        let counters = seed_counted_prefixes(["PWR_R5"], pwr().as_ref());
        let used = HashSet::from(["PWR_R5".to_owned()]);
        let mut numbering = PasteNumbering::new(PasteDesignators::KeepIfFree, counters.clone())
            .with_used(used)
            .with_sheet_prefixes(pwr());
        assert_eq!(
            references(&numbering.apply(&prefixed_payload())),
            ["PWR_R6"]
        );

        let mut numbering =
            PasteNumbering::new(PasteDesignators::NextFree, counters).with_sheet_prefixes(pwr());
        assert_eq!(
            references(&numbering.apply(&prefixed_payload())),
            ["PWR_R6"]
        );

        let mut numbering =
            PasteNumbering::new(PasteDesignators::Reset, HashMap::new()).with_sheet_prefixes(pwr());
        assert_eq!(
            references(&numbering.apply(&prefixed_payload())),
            ["PWR_R?"]
        );

        let mut numbering = PasteNumbering::new(PasteDesignators::Reset, HashMap::new());
        assert_eq!(references(&numbering.apply(&prefixed_payload())), ["PWR?"]);
        let mut numbering = PasteNumbering::new(PasteDesignators::NextFree, HashMap::new());
        assert_eq!(references(&numbering.apply(&prefixed_payload())), ["PWR1"]);
    }
}
