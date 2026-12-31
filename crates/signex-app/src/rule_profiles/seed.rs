//! The rule set a new project starts with (#1608): a copy of the selected
//! default profile, recorded with its provenance so Update from profile and
//! the drift check work from the first save.

use std::path::Path;

use signex_erc::project_rules::profile::{
    BUILTIN_PROFILE_NAME, SOURCE_BUILTIN, builtin_profile, profile_ref,
};
use signex_types::project::{ProjectRules, RuleProfileRef};

use super::{USER_DEFAULT_PROFILE_NAME, resolve_profile};

/// The profile a new project tries to copy: the picked one, else `User
/// Default` when the machine has a profile library. It may name the shipped
/// profile.
fn profile_to_try(has_library: bool, selected: Option<&str>) -> Option<&str> {
    let wanted = selected.map(str::trim).filter(|n| !n.is_empty());
    wanted.or(has_library.then_some(USER_DEFAULT_PROFILE_NAME))
}

/// The library profile (or the machine's rules, `User Default`) a new project
/// copies its rules from, when it copies one: a failed write of it leaves the
/// project without that change (#4268). `None` for the shipped profile.
pub fn profile_copied_for_new_project(has_library: bool, selected: Option<&str>) -> Option<String> {
    profile_to_try(has_library, selected)
        .filter(|name| !name.eq_ignore_ascii_case(BUILTIN_PROFILE_NAME))
        .map(str::to_string)
}

/// The rules for a new project, plus a sentence for each fallback taken.
///
/// `selected` is the profile the user picked as the default. With none picked,
/// `User Default` is used when the machine has one, so a user who set up their
/// rules before profiles existed keeps getting them; otherwise the shipped
/// profile. A picked profile that cannot be read falls back to the shipped one
/// and says why, so a project is never created without rules by accident.
pub fn rules_for_new_project(
    dir: Option<&Path>,
    selected: Option<&str>,
) -> (ProjectRules, Vec<String>) {
    let mut notes = Vec::new();
    let wanted = selected.map(str::trim).filter(|n| !n.is_empty());
    let mut found = None;
    for name in profile_to_try(dir.is_some(), selected) {
        if name.eq_ignore_ascii_case(BUILTIN_PROFILE_NAME) {
            break;
        }
        let reference = RuleProfileRef {
            name: name.to_string(),
            source: signex_erc::project_rules::profile::SOURCE_USER.to_string(),
            ..Default::default()
        };
        match resolve_profile(dir, &reference) {
            Ok(Some(hit)) => found = Some(hit),
            // No `User Default` yet is normal; a missing picked profile is not.
            Ok(None) if wanted.is_none() => {}
            Ok(None) => notes.push(format!(
                "The default rule profile \"{name}\" is not in the profile library, so the new \
                 project starts from \"{BUILTIN_PROFILE_NAME}\"."
            )),
            Err(why) => notes.push(format!(
                "The default rule profile \"{name}\" could not be read ({why}), so the new \
                 project starts from \"{BUILTIN_PROFILE_NAME}\"."
            )),
        }
    }
    let (profile, source) = found.unwrap_or_else(|| (builtin_profile(), SOURCE_BUILTIN));
    let rules = ProjectRules {
        erc: profile.erc.clone(),
        drc: profile.drc.clone(),
        layout: profile.layout.clone(),
        profile: Some(profile_ref(&profile, source)),
        ..ProjectRules::default()
    };
    (rules, notes)
}
