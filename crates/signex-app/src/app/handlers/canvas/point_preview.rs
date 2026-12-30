//! What a click of a one-point tool would place (#4142): junction,
//! no-connect, No-ERC directive, harness entry, sheet entry, differential
//! pair and Net Parameters. Each answer comes from the builder the click
//! itself uses, so the canvas draws at the snapped cursor exactly the object
//! the click commits. `None` means the click would place nothing there.

use signex_types::object_id::SequentialIds;
use signex_types::schematic::{
    ChildSheet, HarnessConnector, NoErcDirective, Point, SchematicSheet,
};
use uuid::Uuid;

use super::sheet_tool::sheet_entry_at;
use crate::app::Tool;
use crate::app::state::commands::directives::{
    diff_pair_directive, is_on_wire, net_parameters_directive,
};
use crate::app::state::commands::harness::harness_entry_at;
use crate::app::state::commands::placements::{junction_at, junction_on, no_connect_at};

/// The object a click of `tool` at `at` (snapped) places on `sheet`, alone
/// in a sheet of its own; a harness or sheet entry comes inside its
/// connector or sheet symbol, as the click leaves it. `None` for another
/// tool, or where the click would place nothing.
pub(crate) fn point_preview(
    tool: Tool,
    sheet: &SchematicSheet,
    at: Point,
) -> Option<SchematicSheet> {
    let mut fragment = SchematicSheet::default();
    match tool {
        Tool::Junction if junction_on(sheet, at).is_none() => {
            fragment.junctions.push(junction_at(Uuid::nil(), at));
        }
        Tool::NoConnect => fragment.no_connects.push(no_connect_at(Uuid::nil(), at)),
        Tool::NoErcDirective => {
            let directive = NoErcDirective::new(Uuid::nil(), at);
            fragment.no_erc_directives.push(directive);
        }
        Tool::HarnessEntry => {
            let connector = connector_with_entry(sheet, at)?;
            fragment.harness.connectors.push(connector);
        }
        Tool::SheetEntry => fragment.child_sheets.push(symbol_with_entry(sheet, at)?),
        Tool::DiffPair => fragment
            .directives
            .push(diff_pair_directive(Uuid::nil(), at)),
        Tool::NetParameters if is_on_wire(sheet, at) => {
            fragment
                .directives
                .push(net_parameters_directive(Uuid::nil(), at));
        }
        _ => return None,
    }
    Some(fragment)
}

/// The connector a Harness Entry click at `at` lands on, with the entry it
/// adds in its slot. The canvas has no project, so the entry takes the name
/// the click gives without harness definitions.
fn connector_with_entry(sheet: &SchematicSheet, at: Point) -> Option<HarnessConnector> {
    let (connector, entry, index) = harness_entry_at(sheet, at, &[], Uuid::nil())?;
    let mut connector = connector.clone();
    let index = index.min(connector.entries.len());
    connector.entries.insert(index, entry);
    Some(connector)
}

/// The sheet symbol a Sheet Entry click at `at` lands on, with the entry it
/// adds.
fn symbol_with_entry(sheet: &SchematicSheet, at: Point) -> Option<ChildSheet> {
    let (symbol, pin) = sheet_entry_at(sheet, at, &mut SequentialIds::default())?;
    let mut symbol = symbol.clone();
    symbol.pins.push(pin);
    Some(symbol)
}
