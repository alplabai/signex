//! The names a document's recovery copy may be filed under, as the core
//! computed them (ADR-0006: "`RecoveryStore` takes them as opaque names").
//! A store reads no meaning into a name; it only asks which of the two
//! current ones holds on the document's volume.

use crate::{StoreKey, StoreKeyError};

/// Extension of a recovery copy's file name.
pub const RECOVERY_EXTENSION: &str = "recovery";

/// One name a copy may be filed under.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecoveryName {
    pub name: String,
    /// The name merges spellings that differ in case, so a copy under it may
    /// belong to another file than the document asked about.
    pub merges_spellings: bool,
}

/// Every name the copy of one document may be filed under. The names of any
/// two documents stand in one order, form by form, so a copy found under one
/// form of the old document moves to the same form of the new one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct RecoveryNames {
    document: StoreKey,
    /// The current name on a volume that keeps case, the one on a volume
    /// that ignores it, then the older builds' names.
    forms: Vec<RecoveryName>,
}

impl RecoveryNames {
    /// The names of `document`: its current one on a volume that keeps case
    /// (`keeping`) and on one that ignores it (`merging`), and those of older
    /// builds, in the order they are looked at.
    ///
    /// # Errors
    ///
    /// `InvalidName` for a name that is not one plain file name.
    pub fn new(
        document: StoreKey,
        keeping: String,
        merging: String,
        older: impl IntoIterator<Item = RecoveryName>,
    ) -> Result<Self, StoreKeyError> {
        let current =
            [(keeping, false), (merging, true)].map(|(name, merges_spellings)| RecoveryName {
                name,
                merges_spellings,
            });
        let forms: Vec<RecoveryName> = current.into_iter().chain(older).collect();
        for form in &forms {
            // The key's own rule for one plain name.
            document.join(form.name.as_bytes())?;
        }
        Ok(Self { document, forms })
    }

    pub fn document(&self) -> &StoreKey {
        &self.document
    }

    /// Every name, form by form, repeats included.
    pub fn forms(&self) -> &[RecoveryName] {
        &self.forms
    }

    /// The name a copy is filed under now, on a volume that ignores case or
    /// keeps it.
    pub fn current(&self, ignores_case: bool) -> &RecoveryName {
        &self.forms[usize::from(ignores_case)]
    }

    /// Every name a copy may be found under, the current one first, each
    /// once and as the first form that gives it.
    pub fn candidates(&self, ignores_case: bool) -> Vec<&RecoveryName> {
        let current = [self.current(ignores_case), self.current(!ignores_case)];
        let mut found: Vec<&RecoveryName> = Vec::with_capacity(self.forms.len());
        for form in current.into_iter().chain(self.forms.iter().skip(2)) {
            if found.iter().all(|known| known.name != form.name) {
                found.push(form);
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn older(name: &str, merges_spellings: bool) -> RecoveryName {
        RecoveryName {
            name: name.to_string(),
            merges_spellings,
        }
    }

    fn names(keeping: &str, merging: &str) -> Result<RecoveryNames, StoreKeyError> {
        let document = StoreKey::root("/w/A").expect("a key");
        let old = [older(keeping, false), older("raw", false)];
        RecoveryNames::new(document, keeping.into(), merging.into(), old)
    }

    #[test]
    fn the_current_name_comes_first_and_a_repeated_one_once() {
        let names = names("A", "a").expect("plain names");
        let listed = |ignores_case| {
            let found = names.candidates(ignores_case);
            found.iter().map(|n| n.name.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(listed(false), ["A", "a", "raw"]);
        assert_eq!(listed(true), ["a", "A", "raw"]);
        assert_eq!(names.forms().len(), 4, "the forms keep their places");
        assert!(names.current(true).merges_spellings);
    }

    #[test]
    fn a_name_that_is_a_path_is_refused() {
        for name in ["", "..", "x/y"] {
            assert_eq!(
                names(name, "a"),
                Err(StoreKeyError::InvalidName(name.as_bytes().to_vec()))
            );
        }
    }
}
