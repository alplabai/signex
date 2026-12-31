//! One change to a rule profile's rules (#1608): rule logic only, with no file
//! or UI access. Reading and writing the profile file stays in
//! `rule_profiles` (#4197).

use signex_erc::project_rules::profile::{adopt_profile, builtin_profile};
use signex_types::project::ErcRules;

/// One change to a profile's rules, applied to the file as it is on disk
/// when the write runs, not to a copy the screen held earlier, so an edit made
/// elsewhere in between (another window's Save as, a hand edit) is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleEdit {
    /// One rule's severity.
    Severity(signex_erc::RuleKind, signex_erc::Severity),
    /// Set one pin-matrix cell (and its mirror) to a severity. A click sends
    /// the level the screen showed, not "cycle", so a file that changed in
    /// between lands exactly on what the user saw.
    PinCell(u8, u8, signex_erc::Severity),
    /// Every rule back to the shipped profile's. Rule ids and keys this build
    /// does not know are kept.
    ResetToShipped,
}

impl RuleEdit {
    /// Whether `self` and `other` set the same thing: one rule, or one
    /// pin-matrix cell and its mirror. A reset sets everything (#4220).
    pub fn same_target(self, other: RuleEdit) -> bool {
        match (self, other) {
            (RuleEdit::ResetToShipped, _) | (_, RuleEdit::ResetToShipped) => true,
            (RuleEdit::Severity(a, _), RuleEdit::Severity(b, _)) => a == b,
            (RuleEdit::PinCell(r, c, _), RuleEdit::PinCell(r2, c2, _)) => {
                (r, c) == (r2, c2) || (r, c) == (c2, r2)
            }
            _ => false,
        }
    }

    pub fn apply(self, erc: &mut ErcRules) {
        use signex_erc::pin_matrix::baseline_cell;
        use signex_erc::project_rules::{pin_matrix_key, set_severity};
        match self {
            RuleEdit::Severity(rule, severity) => set_severity(erc, rule, severity),
            RuleEdit::PinCell(row, col, target) => {
                for (r, c) in [(row, col), (col, row)] {
                    let Some(key) = pin_matrix_key(r, c) else {
                        continue;
                    };
                    if target == baseline_cell(r, c) {
                        erc.pin_matrix.remove(&key);
                    } else {
                        erc.pin_matrix.insert(key, target.key().to_string());
                    }
                }
            }
            RuleEdit::ResetToShipped => {
                *erc = adopt_profile(erc, &builtin_profile().erc);
            }
        }
    }
}
