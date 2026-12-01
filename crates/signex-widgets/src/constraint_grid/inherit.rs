//! The reference inheriting resolver for [`CellValues`].

use std::collections::{BTreeMap, HashMap};

use super::{CellRef, CellValue, CellValues, ColumnId, GridChange, Resolved, RowId, ValueSource};

/// The reference inheriting resolver used by samples and tests: a value set
/// on a row wins, else the nearest parent's, else the column default.
#[derive(Debug, Clone, Default)]
pub struct InheritedValues {
    /// Each known row and its parent (`None` for the root).
    pub parents: HashMap<RowId, Option<RowId>>,
    /// The value a column takes when no row up the chain sets one.
    pub defaults: HashMap<ColumnId, CellValue>,
    /// The values set on a row itself.
    pub own: BTreeMap<CellRef, CellValue>,
}

impl InheritedValues {
    /// Sets `value` on the row itself.
    pub fn set(&mut self, cell: CellRef, value: CellValue) {
        self.own.insert(cell, value);
    }

    /// Stores the value change the grid reported, as a caller would.
    pub fn apply(&mut self, change: Option<GridChange>) {
        match change {
            Some(GridChange::ValueSet { cell, value }) => {
                self.own.insert(cell, value);
            }
            Some(GridChange::ValueCleared { cell }) => {
                self.own.remove(&cell);
            }
            None => {}
        }
    }
}

impl CellValues for InheritedValues {
    fn resolve(&self, cell: CellRef) -> Option<Resolved> {
        let default = *self.defaults.get(&cell.column)?;
        let mut row = Some(cell.row).filter(|r| self.parents.contains_key(r))?;
        for _ in 0..=self.parents.len() {
            if let Some(value) = self.own.get(&CellRef::new(row, cell.column)) {
                let source = if row == cell.row {
                    ValueSource::Own
                } else {
                    ValueSource::Inherited(row)
                };
                return Some(Resolved {
                    value: *value,
                    source,
                });
            }
            match self.parents.get(&row).copied().flatten() {
                Some(parent) => row = parent,
                None => break,
            }
        }
        Some(Resolved {
            value: default,
            source: ValueSource::Default,
        })
    }

    fn inherited(&self, cell: CellRef) -> Option<Resolved> {
        match *self.parents.get(&cell.row)? {
            None => Some(Resolved {
                value: *self.defaults.get(&cell.column)?,
                source: ValueSource::Default,
            }),
            Some(parent) => {
                let resolved = self.resolve(CellRef::new(parent, cell.column))?;
                let source = match resolved.source {
                    ValueSource::Own => ValueSource::Inherited(parent),
                    other => other,
                };
                Some(Resolved { source, ..resolved })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: ColumnId = ColumnId(1);
    const ALL: RowId = RowId(0);
    const CLASS: RowId = RowId(1);
    const NET: RowId = RowId(2);

    fn values() -> InheritedValues {
        let mut values = InheritedValues::default();
        values.defaults.insert(WIDTH, CellValue::Length(0.2));
        values
            .parents
            .extend([(ALL, None), (CLASS, Some(ALL)), (NET, Some(CLASS))]);
        values
    }

    #[test]
    fn own_value_wins() {
        let mut values = values();
        values.set(CellRef::new(CLASS, WIDTH), CellValue::Length(0.5));
        values.set(CellRef::new(NET, WIDTH), CellValue::Length(1.0));
        let resolved = values
            .resolve(CellRef::new(NET, WIDTH))
            .expect("known cell");
        assert_eq!(resolved.value, CellValue::Length(1.0));
        assert_eq!(resolved.source, ValueSource::Own);
    }

    #[test]
    fn inherits_from_the_nearest_parent() {
        let mut values = values();
        values.set(CellRef::new(ALL, WIDTH), CellValue::Length(0.1));
        values.set(CellRef::new(CLASS, WIDTH), CellValue::Length(0.5));
        let resolved = values
            .resolve(CellRef::new(NET, WIDTH))
            .expect("known cell");
        assert_eq!(resolved.value, CellValue::Length(0.5));
        assert_eq!(resolved.source, ValueSource::Inherited(CLASS));
    }

    #[test]
    fn falls_back_to_the_column_default() {
        let values = values();
        let resolved = values
            .resolve(CellRef::new(NET, WIDTH))
            .expect("known cell");
        assert_eq!(resolved.value, CellValue::Length(0.2));
        assert_eq!(resolved.source, ValueSource::Default);
    }
}
