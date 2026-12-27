//! Items on a layer name this build does not know (#4216): `parse_pcb_layer`
//! reads `None` for them, so no image takes them. A board edited by hand or
//! written by another tool can hold one (`Top Copper`, `Inner01Copper`).
//! A copper item (track, arc, via, pad, zone) refuses a set that writes
//! copper, as a zone the fill or the geometry cannot hold does (#4012,
//! #4211): the name could be copper, so the set may be wrong. A drawing or
//! string is named in a note as left out. An item on a known layer that has
//! no image (a mechanical layer) is not one of these and stays quiet, and an
//! empty layer name is no layer, not an unknown one.

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::PcbBoard;

/// What an item on an unknown layer name is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownLayerKind {
    Track,
    Arc,
    Via,
    Pad,
    Zone,
    Drawing,
    String,
    FootprintDrawing,
}

impl UnknownLayerKind {
    /// Whether the item is copper whatever its layer: a set that writes
    /// copper is refused for it.
    pub fn is_copper(self) -> bool {
        matches!(
            self,
            Self::Track | Self::Arc | Self::Via | Self::Pad | Self::Zone
        )
    }

    /// The word the messages select on.
    pub(crate) fn token(self) -> &'static str {
        match self {
            Self::Track => "track",
            Self::Arc => "arc",
            Self::Via => "via",
            Self::Pad => "pad",
            Self::Zone => "zone",
            Self::Drawing => "drawing",
            Self::String => "string",
            Self::FootprintDrawing => "footprint-drawing",
        }
    }
}

/// One item on a layer name this build does not know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownLayerItem {
    pub kind: UnknownLayerKind,
    /// The item's id; a footprint drawing's is `<footprint>/graphic/<n>`.
    pub id: String,
    /// The layer name as the board file has it.
    pub layer: String,
}

/// Every item of `board` on a layer name this build does not know, in
/// board order by kind: tracks, arcs, vias, pads (placed, then free),
/// copper zones, board drawings, strings, footprint drawings. A via or pad
/// is listed once, by its first such name.
pub fn unknown_layer_items(board: &PcbBoard) -> Vec<UnknownLayerItem> {
    let mut out = Vec::new();
    let mut add = |kind, id: String, layer: &str| {
        out.push(UnknownLayerItem {
            kind,
            id,
            layer: layer.to_string(),
        })
    };
    for segment in &board.segments {
        if let Some(layer) = unknown(std::iter::once(&segment.layer)) {
            add(UnknownLayerKind::Track, segment.uuid.to_string(), layer);
        }
    }
    for arc in &board.free.arcs {
        if let Some(layer) = unknown(std::iter::once(&arc.layer)) {
            add(UnknownLayerKind::Arc, arc.uuid.to_string(), layer);
        }
    }
    for via in &board.vias {
        if let Some(layer) = unknown(&via.layers) {
            add(UnknownLayerKind::Via, via.uuid.to_string(), layer);
        }
    }
    let pads = (board.footprints.iter())
        .flat_map(|footprint| &footprint.pads)
        .chain(&board.free.pads);
    for pad in pads {
        if let Some(layer) = unknown(&pad.layers) {
            add(UnknownLayerKind::Pad, pad.uuid.to_string(), layer);
        }
    }
    let copper_zones = (board.zones.iter()).filter(|zone| {
        !zone.is_rule_area() && zone.as_keepout().is_none() && !zone.is_pour_cutout()
    });
    for zone in copper_zones {
        if let Some(layer) = unknown(std::iter::once(&zone.layer)) {
            add(UnknownLayerKind::Zone, zone.uuid.to_string(), layer);
        }
    }
    for graphic in &board.graphics {
        if let Some(layer) = unknown(std::iter::once(&graphic.layer)) {
            add(UnknownLayerKind::Drawing, graphic.uuid.to_string(), layer);
        }
    }
    for text in &board.texts {
        if let Some(layer) = unknown(std::iter::once(&text.layer)) {
            add(UnknownLayerKind::String, text.uuid.to_string(), layer);
        }
    }
    for footprint in &board.footprints {
        for (index, graphic) in footprint.graphics.iter().enumerate() {
            if let Some(layer) = unknown(std::iter::once(&graphic.layer)) {
                let id = format!("{}/graphic/{index}", footprint.uuid);
                add(UnknownLayerKind::FootprintDrawing, id, layer);
            }
        }
    }
    out
}

/// Refuse the set when a copper item of `items` is on an unknown layer name
/// and the set writes copper: IPC-2581 and ODB++ write every copper layer,
/// the Gerber images any copper layer their list names (the name could be
/// any of them). Drill, placement and the test netlist read no such layer.
pub(super) fn check(
    board: &PcbBoard,
    items: &[UnknownLayerItem],
    options: &super::FabOptions,
) -> Result<(), super::FabError> {
    let copper: Vec<UnknownLayerItem> = (items.iter())
        .filter(|item| item.kind.is_copper())
        .cloned()
        .collect();
    if copper.is_empty() || !writes_copper(board, options) {
        return Ok(());
    }
    Err(super::FabError::UnknownLayers(copper))
}

/// The notes of the drawings and strings of `items`, each left out of a set
/// that writes images (Gerber, IPC-2581, ODB++).
pub(super) fn notes(
    items: &[UnknownLayerItem],
    options: &super::FabOptions,
) -> Vec<super::FabNote> {
    if !(options.gerber || options.ipc2581 || options.odb.is_some()) {
        return Vec::new();
    }
    (items.iter())
        .filter(|item| !item.kind.is_copper())
        .map(|item| super::FabNote::UnknownLayer { item: item.clone() })
        .collect()
}

/// Whether the set writes any copper layer of `board`.
fn writes_copper(board: &PcbBoard, options: &super::FabOptions) -> bool {
    use super::layers::{FabLayer, layer_id};
    use signex_types::pcb_layer::CopperLayer;
    if options.ipc2581 || options.odb.is_some() {
        return true;
    }
    let order = board.copper_order();
    let layers = [CopperLayer::Top, CopperLayer::Bottom]
        .into_iter()
        .chain(order.layers().iter().copied());
    options.gerber
        && layers
            .map(|copper| layer_id(FabLayer::Copper(copper)))
            .any(|id| options.gerber_settings.writes_layer(&id, true))
}

/// The first of `names` that is a layer name this build does not know.
fn unknown<'a>(names: impl IntoIterator<Item = &'a String>) -> Option<&'a str> {
    (names.into_iter())
        .map(String::as_str)
        .find(|name| !name.trim().is_empty() && parse_pcb_layer(name).is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_name_an_empty_name_and_an_unknown_one() {
        let names = |list: &[&str]| -> Vec<String> { list.iter().map(|s| s.to_string()).collect() };
        assert_eq!(unknown(&names(&["TopCopper", "Mechanical3"])), None);
        assert_eq!(unknown(&names(&["", "TopCopper"])), None);
        let odd = names(&["TopCopper", "Inner01Copper", "Top Copper"]);
        assert_eq!(unknown(&odd), Some("Inner01Copper"));
    }
}
