//! The writes to the machine's rule set, which lives in the core
//! (`DocumentState::machine_rules`, `app/core/checks/machine_rules.rs`;
//! ADR-0006 slice 4b, #2448). Reads go through the field; a handler writes
//! through these.

use std::collections::HashMap;

use signex_erc::{RuleKind, Severity};
use signex_types::project::DrcRuleSet;

use super::DocumentState;
use crate::app::core::checks::machine_rules::MachineRulesRefused;

impl DocumentState {
    /// [`MachineRules::expect_load`](crate::app::core::checks::machine_rules::MachineRules::expect_load).
    pub(crate) fn expect_machine_rules_load(&mut self, pending: bool) {
        self.machine_rules.expect_load(pending);
    }

    /// [`MachineRules::end_load`](crate::app::core::checks::machine_rules::MachineRules::end_load).
    pub(crate) fn end_machine_rules_load(&mut self) {
        self.machine_rules.end_load();
    }

    /// [`MachineRules::adopt`](crate::app::core::checks::machine_rules::MachineRules::adopt).
    pub(crate) fn adopt_machine_rules(
        &mut self,
        severity: HashMap<RuleKind, Severity>,
        pin_matrix: HashMap<(u8, u8), Severity>,
        drc: DrcRuleSet,
    ) {
        self.machine_rules.adopt(severity, pin_matrix, drc);
    }

    /// [`MachineRules::set_origin`](crate::app::core::checks::machine_rules::MachineRules::set_origin).
    pub(crate) fn set_machine_rules_origin(
        &mut self,
        origin: crate::app::core::checks::machine_rules::MachineRulesOrigin,
    ) {
        self.machine_rules.set_origin(origin);
    }

    /// [`MachineRules::note_write_failed`](crate::app::core::checks::machine_rules::MachineRules::note_write_failed).
    pub(crate) fn note_machine_rules_write_failed(&mut self) {
        self.machine_rules.note_write_failed();
    }

    /// [`MachineRules::lock`](crate::app::core::checks::machine_rules::MachineRules::lock).
    pub(crate) fn lock_machine_rules(&mut self, why: String) {
        self.machine_rules.lock(why);
    }

    /// [`MachineRules::set_severity`](crate::app::core::checks::machine_rules::MachineRules::set_severity).
    pub(crate) fn set_machine_rule_severity(
        &mut self,
        rule: RuleKind,
        severity: Severity,
    ) -> Result<(), MachineRulesRefused> {
        self.machine_rules.set_severity(rule, severity)
    }

    /// [`MachineRules::cycle_pin_pair`](crate::app::core::checks::machine_rules::MachineRules::cycle_pin_pair).
    pub(crate) fn cycle_machine_pin_pair(
        &mut self,
        row: u8,
        col: u8,
    ) -> Result<(), MachineRulesRefused> {
        self.machine_rules.cycle_pin_pair(row, col)
    }

    /// [`MachineRules::reset_erc`](crate::app::core::checks::machine_rules::MachineRules::reset_erc).
    pub(crate) fn reset_machine_erc_rules(&mut self) -> Result<(), MachineRulesRefused> {
        self.machine_rules.reset_erc()
    }
}
