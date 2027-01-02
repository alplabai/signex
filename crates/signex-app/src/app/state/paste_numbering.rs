//! How the parts placed on a sheet are numbered: what is in use there now,
//! over what the caller read before.

use std::collections::HashMap;
use std::path::Path;

use signex_types::designator::{merge_counters, seed_counted_prefixes, seed_counters};

use super::DocumentState;
use crate::app::core::paste_numbering::{PasteFacts, PasteNumbering};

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
}
