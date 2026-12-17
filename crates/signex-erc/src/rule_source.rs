//! Where a check's rules came from, and what a report says about it (#3600,
//! #3625, #3633, #3648): one vocabulary for the app, `signex-cli` and
//! `signex-batch`, so the JSON `rule_set.rule_source` tokens and the
//! `rule_source_note` / unreadable-rules texts never drift apart. The notes
//! are catalog messages (#3689), en-US in `signex-i18n`'s
//! `locales/en-US/rule_source.ftl`; each caller renders them.

use signex_i18n_ids::{Translatable, ids};

/// Which rules a check of a project used, as `rule_set.rule_source` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleSource {
    /// The project stores its own rule set.
    Project,
    /// The machine's `User Default` profile.
    UserDefault,
    /// Another profile of the person's, named with `--rules`.
    NamedProfile,
    /// No stored rules and no profile read: the shipped defaults.
    BuiltInDefaults,
    /// The machine's rules as edited this session, with no profile file
    /// holding them yet (#3640).
    EditedUnsaved,
}

impl RuleSource {
    /// The token the JSON carries.
    pub const fn as_str(self) -> &'static str {
        match self {
            RuleSource::Project => "project",
            RuleSource::UserDefault => "user_default",
            RuleSource::NamedProfile => "named_profile",
            RuleSource::BuiltInDefaults => "built_in_defaults",
            RuleSource::EditedUnsaved => "edited_unsaved",
        }
    }
}

/// A project's stored rule set cannot be read and the machine's `User Default`
/// profile runs instead.
pub fn unreadable_rules_user_default() -> Translatable {
    Translatable::new(ids::RULE_SOURCE_UNREADABLE_USER_DEFAULT)
}

/// A project's stored rule set cannot be read and the profile `name`, named
/// with `--rules`, runs instead.
pub fn unreadable_rules_named(name: &str) -> Translatable {
    Translatable::new(ids::RULE_SOURCE_UNREADABLE_NAMED).arg("name", name)
}

/// A project's stored rule set cannot be read and a run that named no profile
/// uses the built-in defaults.
pub fn unreadable_rules_hermetic() -> Translatable {
    Translatable::new(ids::RULE_SOURCE_UNREADABLE_HERMETIC)
}

/// A project's stored rule set cannot be read and the built-in defaults run
/// (no profile was read).
pub fn unreadable_rules_built_in() -> Translatable {
    Translatable::new(ids::RULE_SOURCE_UNREADABLE_BUILT_IN)
}

/// A project's stored rule set cannot be read and the machine's rules, as
/// edited this session and not saved, run instead (#3640).
pub fn unreadable_rules_edited_unsaved() -> Translatable {
    Translatable::new(ids::RULE_SOURCE_UNREADABLE_EDITED_UNSAVED)
}

/// The machine's rules were edited this session and no profile file holds
/// them: the edited rules ran (#3640).
pub fn edited_unsaved() -> Translatable {
    Translatable::new(ids::RULE_SOURCE_EDITED_UNSAVED)
}

/// The project stores rules, so the profile `name` a run named was not used.
pub fn profile_not_used(name: &str) -> Translatable {
    Translatable::new(ids::RULE_SOURCE_PROFILE_NOT_USED).arg("name", name)
}

/// The boot read of `User Default` has not landed: the built-in defaults.
pub fn profile_not_read_yet() -> Translatable {
    Translatable::new(ids::RULE_SOURCE_PROFILE_NOT_READ_YET)
}

/// A hermetic run named no profile: the built-in defaults, none read.
pub fn no_profile_named() -> Translatable {
    Translatable::new(ids::RULE_SOURCE_NO_PROFILE_NAMED)
}

/// There is no `User Default` profile file on this machine.
pub fn no_user_default() -> Translatable {
    Translatable::new(ids::RULE_SOURCE_NO_USER_DEFAULT)
}

/// The platform has no config folder, so no profile is read.
pub fn no_config_folder() -> Translatable {
    Translatable::new(ids::RULE_SOURCE_NO_CONFIG_FOLDER)
}

/// The `User Default` profile file could not be read, for `why`.
pub fn profile_unreadable(why: &str) -> Translatable {
    Translatable::new(ids::RULE_SOURCE_PROFILE_UNREADABLE).arg("why", why)
}
