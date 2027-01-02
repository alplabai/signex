//! Which state of its project the list of a dialog is of (#4445).

use signex_i18n_ids::Translatable;

use super::ReadHold;
use crate::app::state::DocumentState;

/// The state the list shown was read in, and the state its running read began
/// in. The two are apart: until that read lands, the list it replaces stays.
#[derive(Debug, Clone, Default)]
pub(crate) struct ListHolds {
    shown: Option<ReadHold>,
    reading: Option<ReadHold>,
}

impl ListHolds {
    /// A read for a new list starts under `hold`.
    pub(crate) fn begin(&mut self, hold: ReadHold) {
        self.reading = Some(hold);
    }

    /// The running read landed. `Some`: what it read no longer counts, and it
    /// has to start again. `None`: its list may be shown.
    pub(crate) fn read_again(&mut self, docs: &DocumentState) -> Option<ReadHold> {
        let hold = self.reading.take()?;
        if !hold.holds(docs) {
            return Some(hold);
        }
        self.shown = Some(hold);
        None
    }

    /// Why documents may not be changed by the list shown; `None` while they
    /// may.
    pub(crate) fn change_refusal(&self, docs: &DocumentState) -> Option<Translatable> {
        self.shown.as_ref()?.change_refusal(docs)
    }
}
