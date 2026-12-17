# Where a check's rules came from, and why (#3689): the app, signex-cli
# check_erc, signex-batch erc and the hermetic DRC say the same words.

# A project's stored rule set this build cannot read, and which rules run
# instead; $name is the profile --rules names.
rule-source-unreadable-user-default = This project's rule set cannot be read by this version of { -brand-name }; it is kept unchanged, and this machine's ERC rules (the User Default profile) are used.
rule-source-unreadable-named = This project's rule set cannot be read by this version of { -brand-name }; it is kept unchanged, and the rule profile "{ $name }" that --rules names is used.
rule-source-unreadable-hermetic = This project's rule set cannot be read by this version of { -brand-name }; it is kept unchanged, and the built-in defaults are used (no rule profile was named with --rules).
rule-source-unreadable-built-in = This project's rule set cannot be read by this version of { -brand-name }; it is kept unchanged, and the built-in defaults are used.
rule-source-unreadable-edited-unsaved = This project's rule set cannot be read by this version of { -brand-name }; it is kept unchanged, and this machine's rules as edited this session, not saved to a rule profile, are used.

# Why the built-in defaults stand, why a profile a run named did not, or
# that edited machine rules ran unsaved (#3640).
rule-source-edited-unsaved = this machine's rules were edited this session and are not saved to a rule profile; the edited rules used
rule-source-profile-not-used = the project stores its own rules, so the rule profile "{ $name }" was not used
rule-source-profile-not-read-yet = the User Default rule profile has not been read yet; built-in defaults used
rule-source-no-profile-named = no rule profile was named (--rules user_default or --rules <name>), so none was read; built-in defaults used
rule-source-no-user-default = the User Default rule profile does not exist on this machine; built-in defaults used
rule-source-no-config-folder = this machine has no config folder for rule profiles, so no User Default rule profile is read; built-in defaults used
# $why is the read error.
rule-source-profile-unreadable = the User Default rule profile could not be read, so built-in defaults were used: { $why }
