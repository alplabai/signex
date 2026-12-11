//! Ids of `locales/en-US/rule_source.ftl`: where a check's rules came from
//! and why (#3689). `signex_erc::rule_source` returns them as `Translatable`
//! values; the app, `signex-cli` and `signex-batch` render them.

define_ids! {
    RULE_SOURCE;
    RULE_SOURCE_UNREADABLE_USER_DEFAULT = "rule-source-unreadable-user-default";
    RULE_SOURCE_UNREADABLE_NAMED = "rule-source-unreadable-named";
    RULE_SOURCE_UNREADABLE_HERMETIC = "rule-source-unreadable-hermetic";
    RULE_SOURCE_UNREADABLE_BUILT_IN = "rule-source-unreadable-built-in";
    RULE_SOURCE_UNREADABLE_EDITED_UNSAVED = "rule-source-unreadable-edited-unsaved";
    RULE_SOURCE_EDITED_UNSAVED = "rule-source-edited-unsaved";
    RULE_SOURCE_PROFILE_NOT_USED = "rule-source-profile-not-used";
    RULE_SOURCE_PROFILE_NOT_READ_YET = "rule-source-profile-not-read-yet";
    RULE_SOURCE_NO_PROFILE_NAMED = "rule-source-no-profile-named";
    RULE_SOURCE_NO_USER_DEFAULT = "rule-source-no-user-default";
    RULE_SOURCE_NO_CONFIG_FOLDER = "rule-source-no-config-folder";
    RULE_SOURCE_PROFILE_UNREADABLE = "rule-source-profile-unreadable";
}
