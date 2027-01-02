//! How the parts placed on a sheet are numbered: what is in use there now,
//! over what the caller read before.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use signex_engine::PlacementPayload;
use signex_types::designator::{merge_counters, seed_counted_prefixes, seed_counters};

use super::DocumentState;
use crate::app::core::paste_numbering::{PasteFacts, PasteNumbering, takes_numbers};
use crate::app::project_sheets::ProjectSheetSet;

/// The highest number in use per prefix, and every numbered designator in
/// use, on the sheets of `set`.
pub(crate) fn numbers_in(set: &ProjectSheetSet) -> (HashMap<String, u32>, HashSet<String>) {
    let references = || {
        (set.sheets.values())
            .flat_map(|sheet| sheet.symbols.iter())
            .filter(|s| !s.is_power && !s.reference.starts_with('#'))
            .map(|s| s.reference.as_str())
    };
    let used = references().map(|r| r.trim().to_owned()).collect();
    (seed_counters(references()), used)
}

impl DocumentState {
    /// The numbering for a paste onto `target`, in the mode of `facts` or the
    /// saved preference's. A mode that counts the project starts from the
    /// numbers in `facts` and folds in what the target's live document holds
    /// now, so an edit made since they were read is counted too.
    pub(crate) fn paste_numbering(&self, target: &Path, facts: PasteFacts) -> PasteNumbering {
        let PasteFacts {
            mode,
            mut counters,
            mut used,
            prefixes,
        } = facts;
        let mode = self.settings.effective_paste_designators(mode);
        if !mode.reads_project() {
            return PasteNumbering::new(mode, HashMap::new()).with_sheet_prefixes(prefixes);
        }
        if let Some(live) = self.engines.get(target) {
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

    /// [`Self::paste_numbering`] for the parts of a file an edit places on
    /// `sheet`. A mode that counts the project takes the numbers in use on
    /// every sheet of it, in one state, in place of those in `facts` (#4445).
    /// With it the sheets that could not be counted, and why.
    pub(crate) fn block_numbering(
        &self,
        sheet: &Path,
        payload: &PlacementPayload,
        facts: PasteFacts,
    ) -> Result<(PasteNumbering, Vec<(PathBuf, String)>), String> {
        let rule = self.settings.effective_paste_designators(facts.mode);
        if !takes_numbers(payload, rule) {
            return Ok((self.paste_numbering(sheet, facts), Vec::new()));
        }
        let (mut counters, mut used, mut uncounted) = Default::default();
        // A sheet of no project counts alone.
        if self.document_project(sheet).is_some() {
            let set = self.edit_project_set(sheet)?;
            (counters, used) = numbers_in(&set);
            uncounted = set.unreadable;
        }
        let facts = PasteFacts {
            counters,
            used,
            ..facts
        };
        Ok((self.paste_numbering(sheet, facts), uncounted))
    }
}
