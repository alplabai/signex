//! The layers a copied item is on (#3508): a paste onto a board without one
//! of them is refused, as the item would be saved on a layer nothing shows.

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Footprint, PcbBoard};
use signex_types::pcb_layer::PcbLayer;
use signex_types::pcb_stack::board_copper_layers;

use crate::pcb::items::BoardItem;

/// The layer names `item` is on: one for most kinds, a via's span ends, a
/// pad's layer list, a footprint's own with its pads' and drawings'.
pub(super) fn item_layers(item: &BoardItem) -> Vec<&str> {
    match item {
        BoardItem::Footprint(fp) => footprint_layers(fp).collect(),
        BoardItem::Segment(segment) => vec![segment.layer.as_str()],
        BoardItem::Via(via) => via.layers.iter().map(String::as_str).collect(),
        BoardItem::Zone(zone) => vec![zone.layer.as_str()],
        BoardItem::Text(text) => vec![text.layer.as_str()],
        BoardItem::Arc(arc) => vec![arc.layer.as_str()],
        BoardItem::FreePad(pad) => pad.layers.iter().map(String::as_str).collect(),
        BoardItem::Dimension(dimension) => vec![dimension.layer.as_str()],
        BoardItem::Graphic(graphic) => vec![graphic.layer.as_str()],
    }
}

/// The layer names a footprint is on: its own, each of its pads' (a
/// through-hole pad names the copper layers it is on) and each of its
/// drawings' (#3549).
pub(super) fn footprint_layers(fp: &Footprint) -> impl Iterator<Item = &str> {
    let pads = (fp.pads.iter()).flat_map(|pad| pad.layers.iter().map(String::as_str));
    let drawings = fp.graphics.iter().map(|graphic| graphic.layer.as_str());
    std::iter::once(fp.layer.as_str())
        .chain(pads)
        .chain(drawings)
}

/// The first of `names` that is a copper layer `target` does not have. Only
/// copper is checked: it is what the Layer Stack adds to and removes from a
/// board, so one board can have a copper layer another lacks.
pub(super) fn first_missing<'a>(
    target: &PcbBoard,
    names: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let copper = board_copper_layers(&target.layers);
    names.into_iter().find(|name| {
        parse_pcb_layer(name)
            .and_then(PcbLayer::copper)
            .is_some_and(|layer| !copper.contains(&layer))
    })
}
