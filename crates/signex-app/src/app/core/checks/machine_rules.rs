//! The machine's rule set (#1608, #2307): the rules of the per-user `User
//! Default` profile, which a project that stores no rules of its own runs
//! with. Core state (#2448, ADR-0006 slice 4b); reading and writing the
//! profile file stays outside the core.

use std::collections::HashMap;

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

/// Where the machine's rule set came from. Anything but `UserDefault` means
/// the run uses the built-in defaults.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum MachineRulesOrigin {
    /// No profile was read: the built-in defaults.
    #[default]
    NotRead,
    /// The `User Default` profile file.
    UserDefault,
    /// There is no `User Default` profile file (a fresh machine, CI).
    NoProfile,
    /// The `User Default` profile file could not be read, for the reason
    /// given; the file is left as it is.
    Unreadable(String),
}

impl MachineRules {
    /// Which rules a check of a project uses (#3600): `project` when the
    /// project stores its own, else `user_default` when the profile was read,
    /// else `built_in_defaults`.
    pub fn rule_source(&self, project_stores_rules: bool) -> &'static str {
        if project_stores_rules {
            "project"
        } else if self.origin == MachineRulesOrigin::UserDefault {
            "user_default"
        } else {
            "built_in_defaults"
        }
    }

    /// Why a check that uses the machine's rules runs with the built-in
    /// defaults, in en-US (the check report's language); `None` when it
    /// does not.
    pub fn rule_source_note(&self, project_stores_rules: bool) -> Option<String> {
        if project_stores_rules {
            return None;
        }
        match &self.origin {
            MachineRulesOrigin::UserDefault => None,
            MachineRulesOrigin::NotRead => {
                Some("no User Default rule profile was read; built-in defaults used".into())
            }
            MachineRulesOrigin::NoProfile => Some(
                "the User Default rule profile does not exist on this machine; built-in \
                 defaults used"
                    .into(),
            ),
            MachineRulesOrigin::Unreadable(why) => Some(format!(
                "the User Default rule profile could not be read, so built-in defaults were \
                 used: {why}"
            )),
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
    /// conflict), whose severities come from the pin matrix.
    pub fn set_severity(&mut self, rule: RuleKind, severity: Severity) {
        self.severity
            .insert(rule, rule.normalize_override(severity));
    }

    /// Cycle one pin-matrix pair Error -> Warning -> Info -> Off -> Error. A
    /// pair of pin types is unordered, so the mirrored cell is written with
    /// it and the two never disagree. A value equal to the baseline drops the
    /// override instead of storing it.
    pub fn cycle_pin_pair(&mut self, row: u8, col: u8) {
        use signex_erc::pin_matrix::{baseline_cell, pair_cell};
        // From the level the pair shows, either cell, as the check reads it.
        let next = pair_cell(&self.pin_matrix, row, col).cycled();
        for key in [(row, col), (col, row)] {
            if next == baseline_cell(key.0, key.1) {
                self.pin_matrix.remove(&key);
            } else {
                self.pin_matrix.insert(key, next);
            }
        }
    }

    /// Back to the shipped ERC rules; the DRC section is left as it is.
    pub fn reset_erc(&mut self) {
        self.severity.clear();
        self.pin_matrix.clear();
    }
}
