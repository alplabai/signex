use serde::{Deserialize, Serialize};

/// What the BOM's Lifecycle column shows for a part with no library state.
pub const BOM_UNKNOWN: &str = "Unknown";

/// v0.9-library-plan.md §4 lifecycle states.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[non_exhaustive]
pub enum LifecycleState {
    /// Working state; placeable only with explicit opt-in.
    Draft,
    /// Submitted; only set when `review_required` is on.
    InReview,
    /// Default placeable state.
    Released,
    /// Placeable but warns; for repair / continuity.
    Deprecated,
    /// Not placeable in new designs; ECN required.
    Obsolete,
}

impl LifecycleState {
    /// Every state, in lifecycle order.
    pub const ALL: [Self; 5] = [
        Self::Draft,
        Self::InReview,
        Self::Released,
        Self::Deprecated,
        Self::Obsolete,
    ];

    /// The state's name as a project requirement lists it (`released`,
    /// `in_review`; #2339).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::InReview => "in_review",
            Self::Released => "released",
            Self::Deprecated => "deprecated",
            Self::Obsolete => "obsolete",
        }
    }

    /// The word the BOM's Lifecycle column shows (#1297): Released is
    /// Active, Deprecated NRND, Obsolete EOL; Draft and In review keep their
    /// names. A part with no state shows [`BOM_UNKNOWN`]. Document words in
    /// fixed English, like an export's column headers.
    pub fn bom_word(self) -> &'static str {
        match self {
            Self::Released => "Active",
            Self::Deprecated => "NRND",
            Self::Obsolete => "EOL",
            Self::Draft => "Draft",
            Self::InReview => "In review",
        }
    }

    /// Whether new placements are allowed (UI may still gate).
    pub fn placeable(self) -> bool {
        matches!(self, Self::Released | Self::Deprecated)
    }

    /// Whether a placement should warn the user.
    pub fn warns_on_place(self) -> bool {
        matches!(self, Self::Deprecated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_lists_every_state_once() {
        // Exhaustive on purpose: a new state does not compile here until it
        // has a place in `ALL`.
        let place = |state: LifecycleState| match state {
            LifecycleState::Draft => 0,
            LifecycleState::InReview => 1,
            LifecycleState::Released => 2,
            LifecycleState::Deprecated => 3,
            LifecycleState::Obsolete => 4,
        };
        for (index, state) in LifecycleState::ALL.into_iter().enumerate() {
            assert_eq!(place(state), index, "{state:?}");
        }
    }

    #[test]
    fn round_trip_all_variants() {
        for s in LifecycleState::ALL {
            let json = serde_json::to_string(&s).unwrap();
            let back: LifecycleState = serde_json::from_str(&json).unwrap();
            assert_eq!(s, back);
        }
    }

    #[test]
    fn placeability_matches_plan() {
        assert!(!LifecycleState::Draft.placeable());
        assert!(!LifecycleState::InReview.placeable());
        assert!(LifecycleState::Released.placeable());
        assert!(LifecycleState::Deprecated.placeable());
        assert!(!LifecycleState::Obsolete.placeable());
    }

    #[test]
    fn bom_words_are_the_decided_ones() {
        assert_eq!(LifecycleState::Released.bom_word(), "Active");
        assert_eq!(LifecycleState::Deprecated.bom_word(), "NRND");
        assert_eq!(LifecycleState::Obsolete.bom_word(), "EOL");
        assert_eq!(LifecycleState::Draft.bom_word(), "Draft");
        assert_eq!(LifecycleState::InReview.bom_word(), "In review");
        assert_eq!(BOM_UNKNOWN, "Unknown");
    }

    #[test]
    fn only_deprecated_warns() {
        assert!(LifecycleState::Deprecated.warns_on_place());
        assert!(!LifecycleState::Released.warns_on_place());
    }
}
