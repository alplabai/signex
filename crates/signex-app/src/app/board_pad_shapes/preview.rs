//! What the pad shapes dialog reads from the board (#3499): the selection's
//! vias, pads and footprints, the nets to choose from, and the per-layer
//! preview of the rings OK would change. Pure: the counts come from the
//! board engine's tools, which build no edit for them.

use std::collections::BTreeSet;

use pcb_geom::ItemRef;
use signex_engine::pcb::board_tools::{
    PadShapeCount, restore_pad_shapes, unused_pad_shapes_preview,
};
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

use super::{NetChoice, PadShapesMode, PadShapesState};

/// One line of the preview table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PreviewRow {
    pub layer: CopperLayer,
    pub vias: usize,
    pub pads: usize,
}

/// The rings OK would take off (Remove) or put back (Restore) per copper
/// layer, for the options of `state`, on `board` as it is now.
pub fn counts(board: &PcbBoard, state: &PadShapesState) -> Vec<PadShapeCount> {
    let scope = state.scope();
    match state.mode {
        PadShapesMode::Remove => unused_pad_shapes_preview(board, &scope, state.include_outer),
        PadShapesMode::Restore => {
            let layers = state.restore_layers();
            restore_pad_shapes(board, &scope, layers.as_deref())
                .map(|edit| edit.report.pad_shapes)
                .unwrap_or_default()
        }
    }
}

/// The preview lines of `state`, top layer first; a count whose layer
/// token does not read is left out.
pub fn rows(state: &PadShapesState) -> Vec<PreviewRow> {
    let mut rows: Vec<PreviewRow> = state
        .preview
        .iter()
        .filter_map(|count| {
            let layer = parse_pcb_layer(&count.layer)?.copper()?;
            Some(PreviewRow {
                layer,
                vias: count.vias,
                pads: count.pads,
            })
        })
        .collect();
    rows.sort_by_key(|row| row.layer);
    rows
}

/// The via and pad rings of the whole preview.
pub fn totals(state: &PadShapesState) -> (usize, usize) {
    state
        .preview
        .iter()
        .fold((0, 0), |(vias, pads), c| (vias + c.vias, pads + c.pads))
}

/// The ids of the vias, pads, free pads and footprints among `items`, the
/// scope of the Selection choice.
pub fn selection_ids(items: &[ItemRef]) -> BTreeSet<Uuid> {
    items
        .iter()
        .filter_map(|item| match *item {
            ItemRef::Via(id) | ItemRef::FreePad(id) | ItemRef::Footprint(id) => Some(id),
            ItemRef::Pad { pad, .. } => Some(pad),
            _ => None,
        })
        .collect()
}

/// The nets of the selected items, ticked in the Chosen nets list on open.
pub fn selected_nets(board: &PcbBoard, items: &[ItemRef]) -> BTreeSet<u32> {
    items
        .iter()
        .filter_map(|item| pcb_geom::item_net(board, *item))
        .filter(|net| *net != 0)
        .collect()
}

/// The board's nets with a number, by name.
pub fn net_choices(board: &PcbBoard) -> Vec<NetChoice> {
    let mut nets: Vec<NetChoice> = board
        .nets
        .iter()
        .filter(|net| net.number != 0)
        .map(|net| NetChoice {
            number: net.number,
            name: net.name.clone(),
        })
        .collect();
    nets.sort_by(|a, b| a.name.cmp(&b.name).then(a.number.cmp(&b.number)));
    nets
}

#[cfg(test)]
#[path = "preview_tests.rs"]
pub(super) mod tests;
