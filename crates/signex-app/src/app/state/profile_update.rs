//! An "Update from profile" the user has not confirmed yet (#1085).

use signex_erc::project_rules::profile::RuleChange;
use signex_types::project::RuleProfile;

use super::ProjectId;

/// A profile read from the library plus the diff applying it would make to
/// the project's rules. Held in the UI state while the dialog shows the diff;
/// the project is untouched until the user confirms.
#[derive(Debug, Clone)]
pub struct PendingProfileUpdate {
    pub project: ProjectId,
    pub profile: RuleProfile,
    /// `"builtin"` or `"user"`, recorded as the new provenance.
    pub source: &'static str,
    /// Empty when only the provenance record is out of date.
    pub changes: Vec<RuleChange>,
    /// The same for the `drc` section (#2307 step 2b).
    pub drc_changes: Vec<signex_drc::DrcRuleChange>,
    /// The profile's layout rules differ from the project's (#3666): applying
    /// takes the profile's.
    pub layout_changed: bool,
}

/// Whether `project` and `profile` hold different layout rules; a block that
/// holds nothing is the same as none.
pub fn layout_differs(
    project: Option<&signex_types::project::LayoutRules>,
    profile: Option<&signex_types::project::LayoutRules>,
) -> bool {
    fn held(
        rules: Option<&signex_types::project::LayoutRules>,
    ) -> Option<&signex_types::project::LayoutRules> {
        rules.filter(|rules| !rules.is_empty())
    }
    held(project) != held(profile)
}
