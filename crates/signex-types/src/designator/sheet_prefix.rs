//! Custom sheet prefixes (#3458): under the sheet prefix numbering scheme a
//! sheet's designators carry the prefix typed for it, joined with `_`, so
//! `power.snxsch` with prefix `PWR` numbers `PWR_R1`, `PWR_C1`.
//!
//! A sheet prefix is ASCII letters and digits starting with a letter. A
//! designator's head is read as a sheet prefix only under that scheme, and
//! only when it is one of the project's stored prefixes ([`SheetPrefixes`]):
//! every helper here that takes `Option<&SheetPrefixes>` answers exactly as
//! the plain designator helpers do for `None` (Caner, 2026-12-02), so
//! `LED_D?` and `R_TOP` keep their trunk meaning under every other scheme.

use std::collections::{BTreeSet, HashMap};

use super::{alphabetic_prefix, split_reference};

/// The joint between a sheet prefix and the class letters.
pub const SHEET_PREFIX_JOINT: char = '_';

/// The longest sheet prefix, in characters.
pub const MAX_SHEET_PREFIX_CHARS: usize = 8;

/// Why a typed sheet prefix is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SheetPrefixProblem {
    #[error("a sheet prefix starts with a letter")]
    NoLeadingLetter,
    #[error("a sheet prefix is letters and digits only")]
    NotAlphanumeric,
    #[error("a sheet prefix is at most {} characters", MAX_SHEET_PREFIX_CHARS)]
    TooLong,
}

/// Check a typed sheet prefix: trimmed, one trailing `_` dropped (the joint
/// is added when numbering), upper-cased. `Ok("")` clears the prefix.
pub fn normalize_sheet_prefix(raw: &str) -> Result<String, SheetPrefixProblem> {
    let trimmed = raw.trim();
    let trimmed = trimmed.strip_suffix(SHEET_PREFIX_JOINT).unwrap_or(trimmed);
    let Some(first) = trimmed.chars().next() else {
        return Ok(String::new());
    };
    if !first.is_ascii_alphabetic() {
        return Err(SheetPrefixProblem::NoLeadingLetter);
    }
    if !trimmed.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(SheetPrefixProblem::NotAlphanumeric);
    }
    if trimmed.len() > MAX_SHEET_PREFIX_CHARS {
        return Err(SheetPrefixProblem::TooLong);
    }
    Ok(trimmed.to_ascii_uppercase())
}

/// The shape of a sheet prefix on a designator and what follows its joint:
/// `("PWR", "R5")` for `PWR_R5`; `None` for `R5`, `U1_2` and `#PWR_1`. Says
/// nothing about whether the head is a stored prefix; see
/// [`SheetPrefixes::split`].
pub fn split_sheet_prefix(reference: &str) -> Option<(&str, &str)> {
    let (head, rest) = reference.split_once(SHEET_PREFIX_JOINT)?;
    let mut head_chars = head.chars();
    let leads_with_letter = head_chars.next().is_some_and(|c| c.is_ascii_alphabetic());
    let head_ok = leads_with_letter && head_chars.all(|c| c.is_ascii_alphanumeric());
    let rest_ok = rest.chars().next().is_some_and(|c| c.is_ascii_alphabetic());
    (head_ok && rest_ok).then_some((head, rest))
}

/// The sheet prefixes of a project that numbers by sheet prefix: every
/// stored one (the only heads read as a sheet prefix) and, for a numbering
/// pass, each unit's own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SheetPrefixes {
    known: BTreeSet<String>,
    units: Vec<String>,
}

impl SheetPrefixes {
    /// The project's stored prefixes.
    pub fn new(known: impl IntoIterator<Item = String>) -> Self {
        Self {
            known: known.into_iter().collect(),
            units: Vec::new(),
        }
    }

    /// The same prefixes with each numbering unit's own (empty for a unit
    /// without one), by unit ordinal.
    pub fn with_units(mut self, units: Vec<String>) -> Self {
        self.units = units;
        self
    }

    /// The prefix numbering unit `unit` hands out under; empty for none.
    pub fn of_unit(&self, unit: usize) -> &str {
        self.units.get(unit).map_or("", String::as_str)
    }

    /// Whether `prefix` is one of the project's stored prefixes.
    pub fn is_known(&self, prefix: &str) -> bool {
        self.known.contains(prefix)
    }

    /// [`split_sheet_prefix`] for a head that is a stored prefix only.
    pub fn split<'r>(&self, reference: &'r str) -> Option<(&'r str, &'r str)> {
        split_sheet_prefix(reference).filter(|(head, _)| self.is_known(head))
    }
}

/// The class letters of a designator: past a stored sheet prefix when
/// `prefixes` is given (`R` for `PWR_R5`), else [`alphabetic_prefix`]
/// exactly (`PWR` for `PWR_R5`, `LED` for `LED_D?`).
pub fn class_letters<'r>(reference: &'r str, prefixes: Option<&SheetPrefixes>) -> &'r str {
    let rest = prefixes
        .and_then(|p| p.split(reference))
        .map_or(reference, |(_, rest)| rest);
    alphabetic_prefix(rest)
}

/// The prefix a designator is counted under and its number: a stored sheet
/// prefix and the class letters together when `prefixes` is given,
/// `("PWR_R", Some(5))` for `PWR_R5`; [`split_reference`] exactly otherwise.
pub fn split_counted_reference<'r>(
    reference: &'r str,
    prefixes: Option<&SheetPrefixes>,
) -> (&'r str, Option<u32>) {
    let Some((head, rest)) = prefixes.and_then(|p| p.split(reference)) else {
        return split_reference(reference);
    };
    let (class, number) = split_reference(rest);
    let end = head.len() + SHEET_PREFIX_JOINT.len_utf8() + class.len();
    (&reference[..end], number)
}

/// The prefix a sheet with `sheet_prefix` numbers `class` under: `PWR_R`,
/// or `class` alone for a sheet with no prefix.
pub fn counted_prefix(sheet_prefix: &str, class: &str) -> String {
    if sheet_prefix.is_empty() {
        class.to_owned()
    } else {
        format!("{sheet_prefix}{SHEET_PREFIX_JOINT}{class}")
    }
}

/// [`super::seed_counters`] that, given `prefixes`, also counts a
/// designator with a stored sheet prefix under its whole prefix, so `PWR_R5`
/// holds back `PWR_R` up to 5. With `None` it is `seed_counters` exactly.
pub fn seed_counted_prefixes<'a>(
    references: impl IntoIterator<Item = &'a str>,
    prefixes: Option<&SheetPrefixes>,
) -> HashMap<String, u32> {
    let Some(prefixes) = prefixes else {
        return super::seed_counters(references);
    };
    let mut counters: HashMap<String, u32> = HashMap::new();
    for reference in references {
        let (prefix, number) = split_counted_reference(reference, Some(prefixes));
        if prefix.is_empty() {
            continue;
        }
        if let Some(n) = number {
            let highest = counters.entry(prefix.to_owned()).or_insert(0);
            *highest = (*highest).max(n);
        }
    }
    counters
}

#[cfg(test)]
#[path = "sheet_prefix_tests.rs"]
mod tests;
