//! Where a check's rules came from, and what a report says about it (#3600,
//! #3625, #3633, #3648): one vocabulary for the app, `signex-cli` and
//! `signex-batch`, so the JSON `rule_set.rule_source` tokens and the
//! `rule_source_note` / unreadable-rules texts never drift apart.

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
}

impl RuleSource {
    /// The token the JSON carries.
    pub const fn as_str(self) -> &'static str {
        match self {
            RuleSource::Project => "project",
            RuleSource::UserDefault => "user_default",
            RuleSource::NamedProfile => "named_profile",
            RuleSource::BuiltInDefaults => "built_in_defaults",
        }
    }
}

const UNREADABLE_KEPT: &str =
    "This project's rule set cannot be read by this version of Signex; it is kept unchanged";

/// A project's stored rule set cannot be read and the machine's `User Default`
/// profile runs instead.
pub const UNREADABLE_RULES_USER_DEFAULT_NOTE: &str = "This project's rule set cannot be read by this version of Signex; it is kept unchanged, and this machine's ERC rules (the User Default profile) are used.";

/// A project's stored rule set cannot be read and the profile `name`, named
/// with `--rules`, runs instead.
pub fn unreadable_rules_named_note(name: &str) -> String {
    format!("{UNREADABLE_KEPT}, and the rule profile \"{name}\" that --rules names is used.")
}

/// A project's stored rule set cannot be read and a run that named no profile
/// uses the built-in defaults.
pub fn unreadable_rules_hermetic_note() -> String {
    format!(
        "{UNREADABLE_KEPT}, and the built-in defaults are used (no rule profile was named with \
         --rules)."
    )
}

/// A project's stored rule set cannot be read and the built-in defaults run
/// (no profile was read).
pub fn unreadable_rules_built_in_note() -> String {
    format!("{UNREADABLE_KEPT}, and the built-in defaults are used.")
}

/// The project stores rules, so the profile `name` a run named was not used.
pub fn profile_not_used_note(name: &str) -> String {
    format!("the project stores its own rules, so the rule profile \"{name}\" was not used")
}

/// The boot read of `User Default` has not landed: the built-in defaults.
pub const PROFILE_NOT_READ_YET_NOTE: &str =
    "the User Default rule profile has not been read yet; built-in defaults used";

/// A hermetic run named no profile: the built-in defaults, none read.
pub const NO_PROFILE_NAMED_NOTE: &str = "no rule profile was named (--rules user_default or --rules <name>), so none was read; built-in defaults used";

/// There is no `User Default` profile file on this machine.
pub const NO_USER_DEFAULT_NOTE: &str =
    "the User Default rule profile does not exist on this machine; built-in defaults used";

/// The platform has no config folder, so no profile is read.
pub const NO_CONFIG_FOLDER_NOTE: &str = "this machine has no config folder for rule profiles, so no User Default rule profile is read; built-in defaults used";

/// The `User Default` profile file could not be read, for `why`.
pub fn profile_unreadable_note(why: &str) -> String {
    format!(
        "the User Default rule profile could not be read, so built-in defaults were used: {why}"
    )
}
