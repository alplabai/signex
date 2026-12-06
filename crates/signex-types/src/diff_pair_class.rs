//! Differential pair classes (#1282): a named set of pair rules (impedance,
//! trace width and gap) a Differential Pair directive on the schematic can
//! name. Stored per project in `.snxprj` under `schematic_design`
//! (`docs/architecture/snxprj-format.md`).

use serde::{Deserialize, Serialize};

use crate::project::UnknownJson;

fn default_true() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// One differential pair class of the project. Every rule is optional; an
/// unset rule leaves the board's own rule in force.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiffPairClass {
    pub name: String,
    /// Differential impedance (ohm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impedance_ohm: Option<f64>,
    /// Allowed impedance deviation, plus or minus (percent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impedance_tolerance_pct: Option<f64>,
    /// Trace width of each half (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width_mm: Option<f64>,
    /// Gap between the two halves (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap_mm: Option<f64>,
    /// Pair nets by their suffix (`_P`/`_N`, `DP`/`DN`, `+`/`-`); written
    /// only when switched off.
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub pair_by_suffix: bool,
    /// Keys written by a newer build, kept so a save does not drop them.
    #[serde(default, flatten, skip_serializing_if = "UnknownJson::is_empty")]
    pub unknown: UnknownJson,
}

impl DiffPairClass {
    /// A class with no rules set that pairs nets by suffix.
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            impedance_ohm: None,
            impedance_tolerance_pct: None,
            width_mm: None,
            gap_mm: None,
            pair_by_suffix: true,
            unknown: UnknownJson::default(),
        }
    }
}

/// Why a set of classes cannot be stored (#2737): a directive names a class
/// by its name, so every class needs one of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffPairClassProblem {
    /// A class's name is empty or only spaces.
    BlankName,
    /// Two classes have this name (spaces at either end ignored).
    DuplicateName(String),
}

impl std::fmt::Display for DiffPairClassProblem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BlankName => f.write_str("a differential pair class needs a name"),
            Self::DuplicateName(name) => {
                write!(f, "two differential pair classes are named `{name}`")
            }
        }
    }
}

impl std::error::Error for DiffPairClassProblem {}

/// The one rule for the names of a project's classes: none blank, none
/// used twice, spaces at either end ignored. The engine refuses a set that
/// breaks it, and the Differential Pair Classes dialog reads it for OK.
pub fn check_class_names(classes: &[DiffPairClass]) -> Result<(), DiffPairClassProblem> {
    if classes.iter().any(|c| c.name.trim().is_empty()) {
        return Err(DiffPairClassProblem::BlankName);
    }
    let mut names: Vec<&str> = classes.iter().map(|c| c.name.trim()).collect();
    names.sort_unstable();
    match names.windows(2).find(|pair| pair[0] == pair[1]) {
        Some(pair) => Err(DiffPairClassProblem::DuplicateName(pair[0].to_string())),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_set_needs_a_name_per_class_and_no_name_twice() {
        let named = |names: &[&str]| -> Vec<DiffPairClass> {
            names.iter().map(|n| DiffPairClass::named(*n)).collect()
        };
        assert_eq!(check_class_names(&named(&[])), Ok(()));
        assert_eq!(check_class_names(&named(&["USB", "PCIE"])), Ok(()));
        assert_eq!(
            check_class_names(&named(&["USB", "  "])),
            Err(DiffPairClassProblem::BlankName)
        );
        assert_eq!(
            check_class_names(&named(&["USB", "PCIE", " USB "])),
            Err(DiffPairClassProblem::DuplicateName("USB".to_string()))
        );
        assert_eq!(
            check_class_names(&named(&["usb", "USB"])),
            Ok(()),
            "names differ by case, as the dialog has them"
        );
    }
}
