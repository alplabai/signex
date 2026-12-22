//! Content for the cursor that is not a copy of the selection (#1667): a
//! design block (another sheet's content), drawings imported from a file,
//! another of a placed part (Copy attributes), and the sheet a selection is
//! saved as a snippet to be placed as a design block later (#1283).

use signex_types::object_id::IdSource;
use signex_types::schematic::{Point, SchDrawing, SchematicSheet, SelectedItem};
use uuid::Uuid;

use crate::{CopiedSelection, Engine, EngineError, PlacementPayload};

/// A sheet's content as a copy, to be placed as a design block.
#[derive(Debug, Clone)]
pub struct DesignBlock {
    pub copied: CopiedSelection,
    /// Sheet symbols the block's sheet holds, which are not placed: each names
    /// a child file relative to the sheet it sits on.
    pub skipped_sheet_symbols: usize,
}

impl DesignBlock {
    /// The parts, wires, buses, labels, junctions, no-connects, text and
    /// drawings of `sheet`, with the bodies its parts use. `None` when the
    /// sheet holds none of those; `grid_mm` snaps the anchor as a copy does.
    /// The copy's scratch sheet takes its id from `ids`.
    pub fn from_sheet(
        sheet: &SchematicSheet,
        grid_mm: f64,
        ids: &mut dyn IdSource,
    ) -> Result<Option<Self>, EngineError> {
        let mut fragment = SchematicSheet {
            uuid: ids.next_id(),
            symbols: sheet.symbols.clone(),
            wires: sheet.wires.clone(),
            buses: sheet.buses.clone(),
            bus_entries: sheet.bus_entries.clone(),
            labels: sheet.labels.clone(),
            junctions: sheet.junctions.clone(),
            no_connects: sheet.no_connects.clone(),
            text_notes: sheet.text_notes.clone(),
            drawings: sheet.drawings.clone(),
            ..Default::default()
        };
        for symbol in &fragment.symbols {
            if let Some(body) = sheet.body_of(symbol) {
                fragment
                    .lib_symbols
                    .insert(symbol.body_key().to_owned(), body.clone());
            }
        }
        let copied = CopiedSelection::from_fragment(fragment, grid_mm)?;
        Ok(copied.map(|copied| Self {
            copied,
            skipped_sheet_symbols: sheet.child_sheets.len(),
        }))
    }
}

impl CopiedSelection {
    /// `drawings` (sheet coordinates) as a copy anchored at their centre; the
    /// copy's scratch sheet takes its id from `ids`.
    pub fn from_drawings(
        drawings: Vec<SchDrawing>,
        grid_mm: f64,
        ids: &mut dyn IdSource,
    ) -> Result<Option<Self>, EngineError> {
        let fragment = SchematicSheet {
            uuid: ids.next_id(),
            drawings,
            ..Default::default()
        };
        Self::from_fragment(fragment, grid_mm)
    }
}

impl Engine {
    /// The circuit `items` names, as the sheet a snippet is saved as (#1283):
    /// what a copy carries, the bodies its parts use with it, centred on the
    /// origin. Placed again, it is a design block. `None` when `items`
    /// carries nothing. The sheet takes its id from `ids`.
    pub fn snippet_sheet(
        &self,
        items: &[SelectedItem],
        ids: &mut dyn IdSource,
    ) -> Result<Option<SchematicSheet>, EngineError> {
        // The id is drawn below, only for a sheet that holds something.
        let fragment = self.selection_fragment(items, Uuid::nil());
        let Some(copied) = CopiedSelection::from_fragment(fragment, 0.0)? else {
            return Ok(None);
        };
        let mut sheet = copied.payload.fragment().clone();
        sheet.uuid = ids.next_id();
        Ok(Some(sheet))
    }

    /// Another of the placed part `id`, for the cursor: its body, value,
    /// footprint, fields and look, its origin on the cursor and `reference`
    /// as its designator. Unlocked, with no per-placement designators. `None`
    /// when `id` names no part on the sheet. The part and its scratch sheet
    /// take new ids from `ids`.
    pub fn part_copy_payload(
        &self,
        id: Uuid,
        reference: String,
        ids: &mut dyn IdSource,
    ) -> Option<PlacementPayload> {
        let doc = self.document();
        let mut symbol = doc.symbols.iter().find(|s| s.uuid == id)?.clone();
        let origin = symbol.position;
        symbol.position = Point::new(0.0, 0.0);
        for text in symbol.part_texts_mut() {
            text.position = Point::new(text.position.x - origin.x, text.position.y - origin.y);
        }
        symbol.uuid = ids.next_id();
        for text in &mut symbol.field_texts {
            text.uuid = ids.next_id();
        }
        symbol.instances.clear();
        symbol.locked = false;
        symbol.reference = reference;
        let mut fragment = SchematicSheet {
            uuid: ids.next_id(),
            ..Default::default()
        };
        if let Some(body) = doc.body_of(&symbol) {
            fragment
                .lib_symbols
                .insert(symbol.body_key().to_owned(), body.clone());
        }
        fragment.symbols.push(symbol);
        Some(PlacementPayload::new(fragment))
    }
}

#[cfg(test)]
#[path = "placement_sources_tests.rs"]
mod tests;
