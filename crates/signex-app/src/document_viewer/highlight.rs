//! Where the highlighted objects of a viewed document are, by uuid: the
//! sheet's selection boxes (`schematic_runtime::selection`) and the board's
//! item extents (`pcb_geom::items_extent`), the same boxes the editors frame.

use signex_types::schematic::{SchematicSheet, SelectedItem};
use uuid::Uuid;

use super::ViewedDocument;
use crate::schematic_runtime::selection::{part_group_items, selection_bounds, selection_boxes};
use crate::schematic_runtime::{Designators, WireWidths};

/// The smallest side a highlight box has, mm: a pad's or a via's extent is
/// its centre alone.
const MIN_SIDE_MM: f64 = 0.5;

/// The box of each object of `document` the uuids in `ids` name, as
/// `[min_x, min_y, max_x, max_y]` in mm. A uuid the document does not hold
/// has no box. A footprint's own uuid boxes the whole footprint; nothing in a
/// library symbol has a uuid.
pub fn highlight_boxes(document: ViewedDocument<'_>, ids: &[Uuid]) -> Vec<[f64; 4]> {
    if ids.is_empty() {
        return Vec::new();
    }
    let boxes = match document {
        ViewedDocument::Schematic(sheet) | ViewedDocument::SchematicAt(sheet, _) => {
            let candidates: Vec<SelectedItem> = ids
                .iter()
                .flat_map(|&id| {
                    signex_engine::OBJECT_KINDS
                        .into_iter()
                        .map(move |kind| SelectedItem::new(id, kind))
                })
                .collect();
            selection_boxes(
                sheet,
                &candidates,
                &Designators::new(),
                WireWidths::default(),
            )
            .into_iter()
            .flatten()
            .map(|b| [b.min_x, b.min_y, b.max_x, b.max_y])
            .collect::<Vec<_>>()
        }
        ViewedDocument::Board(board) => pcb_geom::items_named(board, ids)
            .into_iter()
            .filter_map(|item| pcb_geom::items_extent(board, &[item]))
            .collect(),
        // A library symbol's pins and graphics carry no uuid.
        ViewedDocument::Symbol(_) => Vec::new(),
        ViewedDocument::Footprint(model) => super::parts::footprint_boxes(model, ids),
    };
    boxes.into_iter().map(at_least_min_side).collect()
}

/// The box of each object `ids` names with the texts that belong to it, as
/// the editor's group mark frames it: a part on a sheet with its shown
/// designator, value and parameter texts, any other object its own box.
pub(super) fn group_boxes(document: ViewedDocument<'_>, ids: &[Uuid]) -> Vec<[f64; 4]> {
    let sheet = match document {
        ViewedDocument::Schematic(sheet) | ViewedDocument::SchematicAt(sheet, _) => sheet,
        ViewedDocument::Board(_) | ViewedDocument::Symbol(_) | ViewedDocument::Footprint(_) => {
            return highlight_boxes(document, ids);
        }
    };
    let mut boxes = Vec::with_capacity(ids.len());
    for &id in ids {
        let Some(items) = part_group_items(sheet, id) else {
            boxes.extend(highlight_boxes(document, &[id]));
            continue;
        };
        let found = selection_bounds(sheet, &items, &Designators::new(), WireWidths::default());
        boxes.extend(found.map(|b| at_least_min_side([b.min_x, b.min_y, b.max_x, b.max_y])));
    }
    boxes
}

/// The boxes a followed change is framed with: its own, and for a sheet those
/// of the parts, wires and junctions on the nets it touches. Net membership is
/// the connectivity core's (`signex_net::net_members`, `flood_net_elements`);
/// a board's, a symbol's or a footprint's change is framed alone.
pub(super) fn framed_boxes(document: ViewedDocument<'_>, ids: &[Uuid]) -> Vec<[f64; 4]> {
    match document {
        ViewedDocument::Schematic(sheet) | ViewedDocument::SchematicAt(sheet, _) => {
            highlight_boxes(document, &with_neighbours(sheet, ids))
        }
        ViewedDocument::Board(_) | ViewedDocument::Symbol(_) | ViewedDocument::Footprint(_) => {
            highlight_boxes(document, ids)
        }
    }
}

/// `ids` and the uuids of every part, wire and junction on a net that holds
/// one of them (a part is on a net by one of its pins).
fn with_neighbours(sheet: &SchematicSheet, ids: &[Uuid]) -> Vec<Uuid> {
    let mut all = ids.to_vec();
    for (net, wires) in signex_net::net_members(sheet) {
        let junctions = wires
            .first()
            .and_then(|wire| signex_net::flood_net_elements(sheet, *wire))
            .map(|flood| flood.junctions)
            .unwrap_or_default();
        let parts = net.terminals.iter().map(|(part, _)| *part);
        let on_net: Vec<Uuid> = wires
            .iter()
            .copied()
            .chain(junctions)
            .chain(parts)
            .collect();
        if ids.iter().any(|id| on_net.contains(id)) {
            all.extend(on_net);
        }
    }
    all.sort();
    all.dedup();
    all
}

/// `b` grown about its centre so neither side is under [`MIN_SIDE_MM`].
fn at_least_min_side(b: [f64; 4]) -> [f64; 4] {
    let grow = |lo: f64, hi: f64| {
        let short = (MIN_SIDE_MM - (hi - lo)).max(0.0) / 2.0;
        (lo - short, hi + short)
    };
    let (x0, x1) = grow(b[0], b[2]);
    let (y0, y1) = grow(b[1], b[3]);
    [x0, y0, x1, y1]
}

/// The box around every box of `boxes`.
pub(super) fn union(boxes: &[[f64; 4]]) -> Option<[f64; 4]> {
    crate::canvas_marks::union_box(boxes.iter().copied())
}
