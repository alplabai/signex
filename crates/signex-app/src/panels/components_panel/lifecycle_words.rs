//! The words and tones of a library row's lifecycle in the Components panel
//! and in a placed part's Properties (#1297): Released reads Active,
//! Deprecated NRND and Obsolete EOL (mockup row 208). Pure.

use signex_i18n::{MessageId, ids};
use signex_library::LifecycleState;

use crate::styles::PillTone;

/// The catalog id and pill tone of `state`; `None` (no library row) and a
/// state a newer build wrote read "Unknown".
pub(crate) fn lifecycle_words(state: Option<LifecycleState>) -> (MessageId, PillTone) {
    use LifecycleState as L;
    match state {
        Some(L::Released) => (ids::LIBRARY_MFR_LIFECYCLE_ACTIVE, PillTone::Ok),
        Some(L::Deprecated) => (ids::LIBRARY_MFR_LIFECYCLE_NRND, PillTone::Warn),
        Some(L::Obsolete) => (ids::LIBRARY_MFR_LIFECYCLE_EOL, PillTone::Err),
        Some(L::Draft) => (ids::LIBRARY_LIFECYCLE_DRAFT, PillTone::Neutral),
        Some(L::InReview) => (ids::LIBRARY_LIFECYCLE_IN_REVIEW, PillTone::Neutral),
        Some(_) | None => (ids::LIBRARY_LIFECYCLE_UNKNOWN, PillTone::Neutral),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_i18n::I18n;

    /// Every state, its word and its tone (Caner, 2026-12-06).
    #[test]
    fn every_state_has_its_word_and_tone() {
        let en = I18n::en_us();
        let word = |state| en.message_plain(lifecycle_words(state).0, &[]);
        let tone = |state| lifecycle_words(state).1;
        for (state, text, pill) in [
            (Some(LifecycleState::Released), "Active", PillTone::Ok),
            (Some(LifecycleState::Deprecated), "NRND", PillTone::Warn),
            (Some(LifecycleState::Obsolete), "EOL", PillTone::Err),
            (Some(LifecycleState::Draft), "Draft", PillTone::Neutral),
            (
                Some(LifecycleState::InReview),
                "In review",
                PillTone::Neutral,
            ),
            (None, "Unknown", PillTone::Neutral),
        ] {
            assert_eq!(word(state), text, "{state:?}");
            assert_eq!(tone(state), pill, "{state:?}");
        }
    }
}
