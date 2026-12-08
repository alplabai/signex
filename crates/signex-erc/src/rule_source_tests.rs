//! The shared rule-source vocabulary (#3648): the tokens and note texts the
//! app, `signex-cli` and `signex-batch` all print. A change here is a change
//! to a report's wording, so each text is pinned verbatim.

use crate::rule_source::*;

#[test]
fn the_tokens_are_the_names_the_json_carries() {
    assert_eq!(RuleSource::Project.as_str(), "project");
    assert_eq!(RuleSource::UserDefault.as_str(), "user_default");
    assert_eq!(RuleSource::NamedProfile.as_str(), "named_profile");
    assert_eq!(RuleSource::BuiltInDefaults.as_str(), "built_in_defaults");
}

#[test]
fn the_unreadable_rules_notes_say_which_rules_run_instead() {
    assert_eq!(
        UNREADABLE_RULES_USER_DEFAULT_NOTE,
        "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and this machine's ERC rules (the User Default profile) are used."
    );
    assert_eq!(
        unreadable_rules_named_note("Strict"),
        "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and the rule profile \"Strict\" that --rules names is used."
    );
    assert_eq!(
        unreadable_rules_hermetic_note(),
        "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and the built-in defaults are used (no rule profile was named with --rules)."
    );
    assert_eq!(
        unreadable_rules_built_in_note(),
        "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and the built-in defaults are used."
    );
}

#[test]
fn the_rule_source_notes_say_why_the_built_in_defaults_stand() {
    assert_eq!(
        profile_not_used_note("Strict"),
        "the project stores its own rules, so the rule profile \"Strict\" was not used"
    );
    assert_eq!(
        PROFILE_NOT_READ_YET_NOTE,
        "the User Default rule profile has not been read yet; built-in defaults used"
    );
    assert_eq!(
        NO_PROFILE_NAMED_NOTE,
        "no rule profile was named (--rules user_default or --rules <name>), so none was read; built-in defaults used"
    );
    assert_eq!(
        NO_USER_DEFAULT_NOTE,
        "the User Default rule profile does not exist on this machine; built-in defaults used"
    );
    assert_eq!(
        NO_CONFIG_FOLDER_NOTE,
        "this machine has no config folder for rule profiles, so no User Default rule profile is read; built-in defaults used"
    );
    assert_eq!(
        profile_unreadable_note("bad json"),
        "the User Default rule profile could not be read, so built-in defaults were used: bad json"
    );
}
