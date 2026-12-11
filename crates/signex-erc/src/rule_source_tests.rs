//! The shared rule-source vocabulary (#3648): the tokens and note texts the
//! app, `signex-cli` and `signex-batch` all print. A change here is a change
//! to a report's wording, so each text is pinned verbatim. The notes are
//! catalog messages (#3689); these pin their en-US text.

use signex_i18n::{I18n, LanguagePref, RenderTranslatable, Translatable, ids};

use crate::rule_source::*;

fn en_us(note: Translatable) -> String {
    assert!(note.id().is_some(), "not a catalog message: {note:?}");
    note.render_en_us()
}

#[test]
fn the_tokens_are_the_names_the_json_carries() {
    assert_eq!(RuleSource::Project.as_str(), "project");
    assert_eq!(RuleSource::UserDefault.as_str(), "user_default");
    assert_eq!(RuleSource::NamedProfile.as_str(), "named_profile");
    assert_eq!(RuleSource::BuiltInDefaults.as_str(), "built_in_defaults");
    assert_eq!(RuleSource::EditedUnsaved.as_str(), "edited_unsaved");
}

/// #3640: edits of the machine's rules that no profile file holds.
#[test]
fn the_edited_unsaved_notes_say_the_edited_rules_ran() {
    assert_eq!(
        en_us(edited_unsaved()),
        "this machine's rules were edited this session and are not saved to a rule profile; the edited rules used"
    );
    assert_eq!(
        en_us(unreadable_rules_edited_unsaved()),
        "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and this machine's rules as edited this session, not saved to a rule profile, are used."
    );
}

#[test]
fn the_unreadable_rules_notes_say_which_rules_run_instead() {
    assert_eq!(
        en_us(unreadable_rules_user_default()),
        "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and this machine's ERC rules (the User Default profile) are used."
    );
    assert_eq!(
        en_us(unreadable_rules_named("Strict")),
        "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and the rule profile \"Strict\" that --rules names is used."
    );
    assert_eq!(
        en_us(unreadable_rules_hermetic()),
        "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and the built-in defaults are used (no rule profile was named with --rules)."
    );
    assert_eq!(
        en_us(unreadable_rules_built_in()),
        "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and the built-in defaults are used."
    );
}

#[test]
fn the_rule_source_notes_say_why_the_built_in_defaults_stand() {
    assert_eq!(
        en_us(profile_not_used("Strict")),
        "the project stores its own rules, so the rule profile \"Strict\" was not used"
    );
    assert_eq!(
        en_us(profile_not_read_yet()),
        "the User Default rule profile has not been read yet; built-in defaults used"
    );
    assert_eq!(
        en_us(no_profile_named()),
        "no rule profile was named (--rules user_default or --rules <name>), so none was read; built-in defaults used"
    );
    assert_eq!(
        en_us(no_user_default()),
        "the User Default rule profile does not exist on this machine; built-in defaults used"
    );
    assert_eq!(
        en_us(no_config_folder()),
        "this machine has no config folder for rule profiles, so no User Default rule profile is read; built-in defaults used"
    );
    assert_eq!(
        en_us(profile_unreadable("bad json")),
        "the User Default rule profile could not be read, so built-in defaults were used: bad json"
    );
}

/// #3689: names and reasons are arguments, so one id covers every value.
#[test]
fn a_profile_name_or_a_reason_is_an_argument() {
    let (one, other) = (profile_not_used("Strict"), profile_not_used("Loose"));
    assert_eq!(one.id(), Some(ids::RULE_SOURCE_PROFILE_NOT_USED));
    assert_eq!(one.id(), other.id());
    assert_ne!(one, other);
    assert_eq!(
        unreadable_rules_named("A").id(),
        Some(ids::RULE_SOURCE_UNREADABLE_NAMED)
    );
    assert_eq!(
        profile_unreadable("x").id(),
        Some(ids::RULE_SOURCE_PROFILE_UNREADABLE)
    );
}

/// #3689: the product name comes from the brand term, as everywhere else in
/// the catalog.
#[test]
fn the_unreadable_notes_name_the_app_through_the_brand() {
    let acme = I18n::new(&LanguagePref::Locale("en-US".into())).with_brand_name("Acme EDA");
    let note = unreadable_rules_hermetic().render(&acme);
    assert!(note.contains("this version of Acme EDA;"), "{note}");
}
