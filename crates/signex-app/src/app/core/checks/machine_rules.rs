//! The machine's rule set (#1608, #2307): the rules of the per-user `User
//! Default` profile, which a project that stores no rules of its own runs
//! with. Core state (#2448, ADR-0006 slice 4b); reading and writing the
//! profile file stays outside the core.

use std::collections::HashMap;

use signex_erc::rule_source::RuleSource;
use signex_erc::{RuleKind, Severity};
use signex_types::project::DrcRuleSet;

/// The machine's rule set and whether it may be edited now. Reads go through
/// the fields; a handler writes through the `impl DocumentState` methods of
/// `app/state/machine_rules.rs`.
#[derive(Debug, Default)]
pub struct MachineRules {
    /// Per-rule severity overrides; a rule with none uses its default.
    pub severity: HashMap<RuleKind, Severity>,
    /// Pin-connection matrix overrides keyed by (row, col) pin-type index.
    /// An entry replaces the default severity for that pair; a missing one
    /// falls back to the baseline.
    pub pin_matrix: HashMap<(u8, u8), Severity>,
    /// The profile's `drc` section: the DRC profile layer.
    pub drc: DrcRuleSet,
    /// The boot task is still reading the profile. Edits wait for it:
    /// writing the rules back before they hold the file's would replace them
    /// with defaults.
    pub loading: bool,
    /// Why the rules are read-only this session: the migration of the old
    /// preferences into `User Default` was refused (the preferences file
    /// could not record it, or `User Default` could not be read), so an edit
    /// now could be overwritten by that migration on a later launch.
    pub locked: Option<String>,
    /// Where the rules above came from, for a check report to name (#3600).
    pub origin: MachineRulesOrigin,
}

/// Where the machine's rule set came from. Anything but `UserDefault`,
/// `Named` and `EditedUnsaved` means the run uses the built-in defaults.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum MachineRulesOrigin {
    /// No profile was read yet: the built-in defaults until the boot read
    /// of `User Default` lands.
    #[default]
    NotRead,
    /// A hermetic headless run (#3625): no profile is read unless the run
    /// names one with `--rules`, so the built-in defaults.
    Hermetic,
    /// The `User Default` profile file.
    UserDefault,
    /// The profile a headless run names with `--rules` (#3625), read once
    /// at start: `User Default` when `is_user_default`, else another
    /// profile of the person's.
    Named { name: String, is_user_default: bool },
    /// There is no `User Default` profile file (a fresh machine, CI).
    NoProfile,
    /// The platform has no config folder, so there is no profile to read.
    NoConfigFolder,
    /// The `User Default` profile file could not be read, for the reason
    /// given; the file is left as it is.
    Unreadable(String),
    /// Edited this session where no profile file held them (`NoProfile`,
    /// `NoConfigFolder`), and no write of them has landed (#3640), or edited
    /// from `UserDefault` and their write failed (#3818): the edited rules
    /// run.
    EditedUnsaved,
}

/// Why an edit of the machine's rules was refused (#3603). Every driver gets
/// the refusal from the write itself; the caller says it to the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MachineRulesRefused {
    /// The rules are read-only this session, for the reason given
    /// ([`MachineRules::locked`]).
    ReadOnly(String),
    /// The boot task is still reading the profile: a write now would store
    /// defaults over the user's file.
    Loading,
}

impl MachineRules {
    /// Whether the rules may be edited now. Read-only is checked before
    /// loading, so a locked session names its reason.
    fn editable(&self) -> Result<(), MachineRulesRefused> {
        if let Some(why) = &self.locked {
            return Err(MachineRulesRefused::ReadOnly(why.clone()));
        }
        if self.loading {
            return Err(MachineRulesRefused::Loading);
        }
        Ok(())
    }

    /// Which rules a check of a project uses (#3600): `project` when the
    /// project stores its own, else `user_default` when the profile was read,
    /// `named_profile` for another profile a run named (#3625),
    /// `edited_unsaved` for edits no profile file holds yet (#3640), else
    /// `built_in_defaults`.
    pub fn rule_source(&self, project_stores_rules: bool) -> &'static str {
        if project_stores_rules {
            return RuleSource::Project.as_str();
        }
        match &self.origin {
            MachineRulesOrigin::UserDefault
            | MachineRulesOrigin::Named {
                is_user_default: true,
                ..
            } => RuleSource::UserDefault,
            MachineRulesOrigin::Named { .. } => RuleSource::NamedProfile,
            MachineRulesOrigin::EditedUnsaved => RuleSource::EditedUnsaved,
            _ => RuleSource::BuiltInDefaults,
        }
        .as_str()
    }

    /// The name of the profile a run named with `--rules` (#3625), if any.
    pub fn named_profile(&self) -> Option<&str> {
        match &self.origin {
            MachineRulesOrigin::Named { name, .. } => Some(name),
            _ => None,
        }
    }

    /// Record where the rules came from.
    pub fn set_origin(&mut self, origin: MachineRulesOrigin) {
        self.origin = origin;
    }

    /// The boot task reads the profile when `pending`; edits wait for it.
    pub fn expect_load(&mut self, pending: bool) {
        self.loading = pending;
    }

    /// The boot task's read ended, with or without a profile.
    pub fn end_load(&mut self) {
        self.loading = false;
    }

    /// Take the rules the profile file holds.
    pub fn adopt(
        &mut self,
        severity: HashMap<RuleKind, Severity>,
        pin_matrix: HashMap<(u8, u8), Severity>,
        drc: DrcRuleSet,
    ) {
        self.severity = severity;
        self.pin_matrix = pin_matrix;
        self.drc = drc;
    }

    /// Make the rules read-only for the session, for `why`.
    pub fn lock(&mut self, why: String) {
        self.locked = Some(why);
    }

    /// Set one rule's severity. The choice is stored verbatim: a rule that
    /// grades its own findings (BadHierSheetPin) must be flattenable to its
    /// default level too. The one exception is an on/off-only row (Pin type
    /// conflict), whose severities come from the pin matrix. Refused, with
    /// nothing changed, while the rules are read-only or loading.
    pub fn set_severity(
        &mut self,
        rule: RuleKind,
        severity: Severity,
    ) -> Result<(), MachineRulesRefused> {
        self.editable()?;
        self.severity
            .insert(rule, rule.normalize_override(severity));
        self.note_edit();
        Ok(())
    }

    /// An edit of rules no profile file held makes them the edited, unsaved
    /// rules (#3640); a landed write makes them `UserDefault`.
    fn note_edit(&mut self) {
        if matches!(
            self.origin,
            MachineRulesOrigin::NoProfile | MachineRulesOrigin::NoConfigFolder
        ) {
            self.origin = MachineRulesOrigin::EditedUnsaved;
        }
    }

    /// A write of the machine's rules to `User Default` failed (#3818): the
    /// edited rules that run are in no file, so rules read from the profile
    /// become the edited, unsaved rules. Any other origin already names
    /// the rules that run.
    pub fn note_write_failed(&mut self) {
        if self.origin == MachineRulesOrigin::UserDefault {
            self.origin = MachineRulesOrigin::EditedUnsaved;
        }
    }

    /// Cycle one pin-matrix pair Error -> Warning -> Info -> Off -> Error. A
    /// pair of pin types is unordered, so the mirrored cell is written with
    /// it and the two never disagree. A value equal to the baseline drops the
    /// override instead of storing it. Refused, with nothing changed, while
    /// the rules are read-only or loading.
    pub fn cycle_pin_pair(&mut self, row: u8, col: u8) -> Result<(), MachineRulesRefused> {
        use signex_erc::pin_matrix::{baseline_cell, pair_cell};
        self.editable()?;
        // From the level the pair shows, either cell, as the check reads it.
        let next = pair_cell(&self.pin_matrix, row, col).cycled();
        for key in [(row, col), (col, row)] {
            if next == baseline_cell(key.0, key.1) {
                self.pin_matrix.remove(&key);
            } else {
                self.pin_matrix.insert(key, next);
            }
        }
        self.note_edit();
        Ok(())
    }

    /// Back to the shipped ERC rules; the DRC section is left as it is.
    /// Refused, with nothing changed, while the rules are read-only or
    /// loading.
    pub fn reset_erc(&mut self) -> Result<(), MachineRulesRefused> {
        self.editable()?;
        self.severity.clear();
        self.pin_matrix.clear();
        self.note_edit();
        Ok(())
    }
}
