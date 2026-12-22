//! The writes to the machine's rule set refuse in the core while the rules
//! are read-only or still loading (#3603), so a driver that calls
//! `DocumentState` directly gets the same guard as the ERC dialog.

use std::collections::HashMap;

use signex_erc::{RuleKind, Severity};

use crate::app::core::checks::machine_rules::{MachineRulesOrigin, MachineRulesRefused};
use crate::app::{DocumentState, Signex};

/// A state whose rules hold one severity override and one pin-matrix pair,
/// read from no profile file: any edit that lands changes the rules and
/// turns the origin into `EditedUnsaved`.
fn state_with_rules() -> DocumentState {
    let mut d = Signex::new().0.document_state;
    let rules = &mut d.machine_rules;
    rules.severity = HashMap::from([(RuleKind::DuplicateRefDesignator, Severity::Off)]);
    rules.pin_matrix = HashMap::from([((1, 4), Severity::Off), ((4, 1), Severity::Off)]);
    rules.origin = MachineRulesOrigin::NoProfile;
    rules.loading = false;
    rules.locked = None;
    d
}

fn loading() -> DocumentState {
    let mut d = state_with_rules();
    d.machine_rules.loading = true;
    d
}

fn locked() -> DocumentState {
    let mut d = state_with_rules();
    d.machine_rules.locked = Some("the migration was refused".into());
    d
}

/// The rule severities, the pin matrix and the origin.
type RulesSnapshot = (
    HashMap<RuleKind, Severity>,
    HashMap<(u8, u8), Severity>,
    MachineRulesOrigin,
);

/// The rules and their origin, to compare before and after a refusal.
fn rules_of(d: &DocumentState) -> RulesSnapshot {
    let rules = &d.machine_rules;
    (
        rules.severity.clone(),
        rules.pin_matrix.clone(),
        rules.origin.clone(),
    )
}

fn read_only() -> MachineRulesRefused {
    MachineRulesRefused::ReadOnly("the migration was refused".into())
}

fn set_severity(d: &mut DocumentState) -> Result<(), MachineRulesRefused> {
    d.set_machine_rule_severity(RuleKind::DuplicateRefDesignator, Severity::Error)
}

fn cycle_pin_pair(d: &mut DocumentState) -> Result<(), MachineRulesRefused> {
    d.cycle_machine_pin_pair(1, 4)
}

fn reset_erc(d: &mut DocumentState) -> Result<(), MachineRulesRefused> {
    d.reset_machine_erc_rules()
}

#[test]
fn setting_a_severity_is_refused_while_the_rules_load() {
    let mut d = loading();
    let before = rules_of(&d);
    assert_eq!(set_severity(&mut d), Err(MachineRulesRefused::Loading));
    assert_eq!(rules_of(&d), before);
}

#[test]
fn setting_a_severity_is_refused_while_the_rules_are_read_only() {
    let mut d = locked();
    let before = rules_of(&d);
    assert_eq!(set_severity(&mut d), Err(read_only()));
    assert_eq!(rules_of(&d), before);
}

#[test]
fn cycling_a_pin_pair_is_refused_while_the_rules_load() {
    let mut d = loading();
    let before = rules_of(&d);
    assert_eq!(cycle_pin_pair(&mut d), Err(MachineRulesRefused::Loading));
    assert_eq!(rules_of(&d), before);
}

#[test]
fn cycling_a_pin_pair_is_refused_while_the_rules_are_read_only() {
    let mut d = locked();
    let before = rules_of(&d);
    assert_eq!(cycle_pin_pair(&mut d), Err(read_only()));
    assert_eq!(rules_of(&d), before);
}

#[test]
fn resetting_the_erc_rules_is_refused_while_the_rules_load() {
    let mut d = loading();
    let before = rules_of(&d);
    assert_eq!(reset_erc(&mut d), Err(MachineRulesRefused::Loading));
    assert_eq!(rules_of(&d), before);
}

#[test]
fn resetting_the_erc_rules_is_refused_while_the_rules_are_read_only() {
    let mut d = locked();
    let before = rules_of(&d);
    assert_eq!(reset_erc(&mut d), Err(read_only()));
    assert_eq!(rules_of(&d), before);
}

#[test]
fn read_only_rules_that_are_also_loading_say_why_they_are_read_only() {
    let mut d = locked();
    d.machine_rules.loading = true;
    for edit in [set_severity, cycle_pin_pair, reset_erc] {
        let before = rules_of(&d);
        assert_eq!(edit(&mut d), Err(read_only()));
        assert_eq!(rules_of(&d), before);
    }
}

#[test]
fn each_edit_lands_when_the_rules_are_editable() {
    for edit in [set_severity, cycle_pin_pair, reset_erc] {
        let mut d = state_with_rules();
        let before = rules_of(&d);
        assert_eq!(edit(&mut d), Ok(()));
        let after = rules_of(&d);
        assert_ne!((&after.0, &after.1), (&before.0, &before.1));
        assert_eq!(after.2, MachineRulesOrigin::EditedUnsaved);
    }
}
