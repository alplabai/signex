//! The catalog rows one app is built with (ADR-0006, "Contexts register;
//! boundaries iterate a contract"). The command registry holds it, and what
//! can be asked about an id from outside asks it instead of the built-in
//! table.

use std::collections::HashMap;
use std::fmt;

use super::{CommandMetadata, all_metadata};

/// An ordered set of catalog rows, each id once. Fixed once made.
#[derive(Debug)]
pub struct InstalledCatalog {
    rows: Vec<&'static CommandMetadata>,
    index: HashMap<&'static str, &'static CommandMetadata>,
}

/// An id with a second catalog row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DuplicateRow(pub &'static str);

impl fmt::Display for DuplicateRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the command `{}` has two catalog rows", self.0)
    }
}

impl std::error::Error for DuplicateRow {}

impl InstalledCatalog {
    /// The catalog of `rows`, in their order.
    ///
    /// # Errors
    ///
    /// The first id that has two rows.
    pub fn new(
        rows: impl IntoIterator<Item = &'static CommandMetadata>,
    ) -> Result<Self, DuplicateRow> {
        let rows: Vec<_> = rows.into_iter().collect();
        let mut index = HashMap::with_capacity(rows.len());
        for row in &rows {
            if index.insert(row.id, *row).is_some() {
                return Err(DuplicateRow(row.id));
            }
        }
        Ok(Self { rows, index })
    }

    /// The rows Signex itself brings, in catalog order.
    ///
    /// # Errors
    ///
    /// As [`Self::new`].
    pub fn built_in() -> Result<Self, DuplicateRow> {
        Self::new(all_metadata())
    }

    /// The row of `id`; `None` when it is not installed.
    #[must_use]
    pub fn row(&self, id: &str) -> Option<&'static CommandMetadata> {
        self.index.get(id).copied()
    }

    /// Every row, in the order given.
    pub fn rows(&self) -> impl Iterator<Item = &'static CommandMetadata> + '_ {
        self.rows.iter().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::metadata_for_str;

    static OUTSIDE: CommandMetadata = CommandMetadata {
        id: "ext.sample.say_hello",
        ..CommandMetadata::DEFAULT
    };

    /// With the built-ins only, the rows, their order and every lookup are
    /// those of the built-in table.
    #[test]
    fn the_built_in_catalog_is_the_built_in_table() {
        let catalog = InstalledCatalog::built_in().expect("each built-in id has one row");
        assert!(catalog.rows().eq(all_metadata()));
        for row in all_metadata() {
            assert_eq!(catalog.row(row.id), metadata_for_str(row.id), "{}", row.id);
        }
        assert_eq!(catalog.row(OUTSIDE.id), None);
    }

    #[test]
    fn a_row_given_beside_the_built_in_ones_is_found_after_them() {
        let rows = all_metadata().chain([&OUTSIDE]);
        let catalog = InstalledCatalog::new(rows).expect("each id has one row");
        assert_eq!(catalog.row(OUTSIDE.id), Some(&OUTSIDE));
        assert_eq!(catalog.rows().last(), Some(&OUTSIDE));
        assert_eq!(catalog.row("undo"), metadata_for_str("undo"));
    }

    #[test]
    fn an_id_with_two_rows_is_refused() {
        let twice = InstalledCatalog::new([&OUTSIDE, &OUTSIDE]);
        assert_eq!(twice.err(), Some(DuplicateRow("ext.sample.say_hello")));
    }
}
