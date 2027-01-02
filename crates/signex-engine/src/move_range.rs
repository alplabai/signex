//! The storable-range guard of a move (#4028): a move whose result a sheet
//! could not save is refused before anything changes, so it leaves no
//! partial mutation, no revision bump and no undo entry.
//!
//! The check is on the whole sheet's extent, not only the moved items: a
//! coordinate that moves by an offset stays inside the sheet's largest
//! magnitude plus that offset, so a pass here never lets an unstorable
//! coordinate in. It can refuse a move whose items sit well inside the
//! range only when the sheet holds something within an offset of the limit
//! (about ±9.2e12 mm), far past any real drawing.
//!
//! A move to X/Y is checked on its exact result. A rotate, mirror or
//! transform is checked after it is computed and before it is recorded
//! ([`sheet_is_storable`]); a refusal there puts the sheet back.

use signex_types::measure::storable_coordinate_mm;
use signex_types::schematic::{Point, SchematicSheet};
use uuid::Uuid;

use crate::{Command, Engine, EngineError};

impl Engine {
    /// `Some(CoordinateOutOfRange)` when `cmd` is a move whose offset is not
    /// finite, or could take a coordinate of the sheet past the storable
    /// range. Other commands pass.
    pub(crate) fn unstorable_move_refusal(&self, cmd: &Command) -> Option<EngineError> {
        let largest_offset = match cmd {
            Command::MoveSelection { dx, dy, .. } => largest_magnitude([*dx, *dy])?,
            Command::MoveEach { moves, .. } => {
                largest_magnitude(moves.iter().flat_map(|(_, dx, dy)| [*dx, *dy]))?
            }
            Command::MoveSymbolAbsolute { symbol_id, x, y } => {
                return self.unstorable_symbol_move(*symbol_id, *x, *y);
            }
            _ => return None,
        };
        let Some(offset) = largest_offset else {
            return Some(EngineError::CoordinateOutOfRange);
        };
        if offset == 0.0 {
            return None;
        }
        let Some(extent) = largest_magnitude(sheet_extent_coordinates(&self.document))? else {
            return Some(EngineError::CoordinateOutOfRange);
        };
        if storable_coordinate_mm(extent + offset).is_some() {
            None
        } else {
            Some(EngineError::CoordinateOutOfRange)
        }
    }

    /// A move of symbol `id` to `(x, y)`: its position and the texts that
    /// travel with it, as the move would leave them. An absent symbol passes
    /// (the move changes nothing).
    fn unstorable_symbol_move(&self, id: Uuid, x: f64, y: f64) -> Option<EngineError> {
        let symbol = self.document.symbols.iter().find(|s| s.uuid == id)?;
        let (dx, dy) = (x - symbol.position.x, y - symbol.position.y);
        let texts = symbol
            .part_texts()
            .map(|text| Point::new(text.position.x + dx, text.position.y + dy));
        let storable = std::iter::once(Point::new(x, y)).chain(texts).all(|p| {
            storable_coordinate_mm(p.x).is_some() && storable_coordinate_mm(p.y).is_some()
        });
        (!storable).then_some(EngineError::CoordinateOutOfRange)
    }
}

/// Whether every coordinate a move or turn can carry is finite and inside
/// the range the file stores.
pub(crate) fn sheet_is_storable(sheet: &SchematicSheet) -> bool {
    sheet_extent_coordinates(sheet)
        .into_iter()
        .all(|v| storable_coordinate_mm(v).is_some())
}

/// The largest magnitude among `values`: `None` for no values, `Some(None)`
/// when one of them is not finite.
fn largest_magnitude(values: impl IntoIterator<Item = f64>) -> Option<Option<f64>> {
    let mut largest: Option<f64> = None;
    for value in values {
        if !value.is_finite() {
            return Some(None);
        }
        largest = Some(largest.map_or(value.abs(), |l| l.max(value.abs())));
    }
    largest.map(Some)
}

/// Every coordinate of the sheet a move can carry: the copy list
/// (`placement::sheet_coordinates`) plus the child sheets' corners and the
/// harness connectors and wires.
fn sheet_extent_coordinates(sheet: &SchematicSheet) -> Vec<f64> {
    let mut out = crate::placement::sheet_coordinates(sheet);
    for child in &sheet.child_sheets {
        out.extend([
            child.position.x,
            child.position.y,
            child.position.x + child.size.0,
            child.position.y + child.size.1,
        ]);
    }
    for connector in &sheet.harness.connectors {
        out.extend([connector.position.x, connector.position.y]);
    }
    for wire in &sheet.harness.wires {
        out.extend([wire.start.x, wire.start.y, wire.end.x, wire.end.y]);
    }
    out
}

#[cfg(test)]
#[path = "move_range_tests.rs"]
mod tests;
