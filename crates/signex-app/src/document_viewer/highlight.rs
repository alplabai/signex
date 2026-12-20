//! Where the highlighted objects of a viewed document are, by uuid: the
//! sheet's selection boxes (`schematic_runtime::selection`) and the board's
//! item extents (`pcb_geom::items_extent`), the same boxes the editors frame.

use signex_types::schematic::SelectedItem;
use uuid::Uuid;

use super::ViewedDocument;
use crate::schematic_runtime::selection::selection_boxes;
use crate::schematic_runtime::{Designators, WireWidths};

/// The smallest side a highlight box has, mm: a pad's or a via's extent is
/// its centre alone.
const MIN_SIDE_MM: f64 = 0.5;

/// The box of each object of `document` the uuids in `ids` name, as
/// `[min_x, min_y, max_x, max_y]` in mm. A uuid the document does not hold
/// has no box.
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
    };
    boxes.into_iter().map(at_least_min_side).collect()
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
    boxes.iter().copied().reduce(|a, b| {
        [
            a[0].min(b[0]),
            a[1].min(b[1]),
            a[2].max(b[2]),
            a[3].max(b[3]),
        ]
    })
}
