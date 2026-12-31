//! Items on a layer name this build does not know (#4216): `parse_pcb_layer`
//! reads `None` for them, so no image takes them. A board edited by hand or
//! written by another tool can hold one (`Top Copper`, `Inner01Copper`).
//! An item whose copper the name could carry refuses a set that writes
//! copper, as a zone the fill or the geometry cannot hold does (#4012,
//! #4211): a track, arc or copper zone, a blind or micro via (its span is
//! read from known names only), a non-plated hole's pad (its copper is its
//! list), and a surface pad with no known copper name (it falls back to its
//! footprint's side). A footprint whose own layer is such a name is placed
//! on the top, which may be the wrong side for its copper, so it refuses
//! too (#4385). A through via or plated through pad writes every
//! copper layer whatever its list holds, and a surface pad with a known
//! copper name its known layers: those, and drawings and strings, are named
//! in a note as left out (at most a mask or paste opening is lost). An item
//! on a known layer that has no image (a mechanical layer) is not one of
//! these and stays quiet, and an empty layer name is no layer.

use pcb_geom::layer_mask;
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Pad, PadType, PcbBoard, Via, ViaType};

use super::layers::CopperStack;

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
    /// A footprint's own layer: it decides the side the part is placed on.
    Footprint,
}

impl UnknownLayerKind {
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
            Self::Footprint => "footprint",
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
    /// Whether copper the name could carry would be lost: a set that writes
    /// copper is refused for the item, else it gets a note.
    pub refuses: bool,
}

/// Every item of `board` on a layer name this build does not know, in
/// board order by kind: tracks, arcs, vias, pads (placed, then free),
/// copper zones, board drawings, strings, footprint drawings, footprints.
/// A via or pad is listed once, by its first such name.
pub fn unknown_layer_items(board: &PcbBoard) -> Vec<UnknownLayerItem> {
    let mut out = Vec::new();
    let mut add = |kind, id: String, layer: &str, refuses: bool| {
        out.push(UnknownLayerItem {
            kind,
            id,
            layer: layer.to_string(),
            refuses,
        })
    };
    for segment in &board.segments {
        if let Some(layer) = unknown(std::iter::once(&segment.layer)) {
            add(
                UnknownLayerKind::Track,
                segment.uuid.to_string(),
                layer,
                true,
            );
        }
    }
    for arc in &board.free.arcs {
        if let Some(layer) = unknown(std::iter::once(&arc.layer)) {
            add(UnknownLayerKind::Arc, arc.uuid.to_string(), layer, true);
        }
    }
    for via in &board.vias {
        if let Some(layer) = unknown(&via.layers) {
            let id = via.uuid.to_string();
            add(UnknownLayerKind::Via, id, layer, via_refuses(via));
        }
    }
    let pads = (board.footprints.iter())
        .flat_map(|footprint| &footprint.pads)
        .chain(&board.free.pads);
    for pad in pads {
        if let Some(layer) = unknown(&pad.layers) {
            let id = pad.uuid.to_string();
            add(UnknownLayerKind::Pad, id, layer, pad_refuses(pad));
        }
    }
    let copper_zones = (board.zones.iter()).filter(|zone| {
        !zone.is_rule_area() && zone.as_keepout().is_none() && !zone.is_pour_cutout()
    });
    for zone in copper_zones {
        if let Some(layer) = unknown(std::iter::once(&zone.layer)) {
            add(UnknownLayerKind::Zone, zone.uuid.to_string(), layer, true);
        }
    }
    for graphic in &board.graphics {
        if let Some(layer) = unknown(std::iter::once(&graphic.layer)) {
            add(
                UnknownLayerKind::Drawing,
                graphic.uuid.to_string(),
                layer,
                false,
            );
        }
    }
    for text in &board.texts {
        if let Some(layer) = unknown(std::iter::once(&text.layer)) {
            add(
                UnknownLayerKind::String,
                text.uuid.to_string(),
                layer,
                false,
            );
        }
    }
    for footprint in &board.footprints {
        for (index, graphic) in footprint.graphics.iter().enumerate() {
            if let Some(layer) = unknown(std::iter::once(&graphic.layer)) {
                let id = format!("{}/graphic/{index}", footprint.uuid);
                add(UnknownLayerKind::FootprintDrawing, id, layer, false);
            }
        }
    }
    for footprint in &board.footprints {
        if let Some(layer) = unknown(std::iter::once(&footprint.layer)) {
            let id = footprint.uuid.to_string();
            add(UnknownLayerKind::Footprint, id, layer, true);
        }
    }
    out
}

/// A through via reaches every copper layer (`pcb_geom::via_layers`); a
/// blind or micro via spans its known names only, so an unknown one may
/// cut its copper short.
fn via_refuses(via: &Via) -> bool {
    via.via_type != ViaType::Through
}

/// A plated through pad reaches every copper layer (`pcb_geom::pad_layers`);
/// a non-plated hole's pad has the copper its list names; a surface pad
/// with no known copper name falls back to its footprint's side.
fn pad_refuses(pad: &Pad) -> bool {
    match pad.pad_type {
        PadType::Thru => false,
        PadType::NpThru => true,
        PadType::Smd | PadType::Connect => layer_mask(pad.layers.iter().map(String::as_str)) == 0,
    }
}

/// Refuse the set when an item of `items` would lose copper and the set
/// writes copper: IPC-2581 and ODB++ write every copper layer, the Gerber
/// images any copper layer of `stack` their list names (the name could be
/// any of them). Drill, placement and the test netlist read no such layer.
pub(super) fn check(
    stack: &CopperStack,
    items: &[UnknownLayerItem],
    options: &super::FabOptions,
) -> Result<(), super::FabError> {
    let refused: Vec<UnknownLayerItem> = (items.iter())
        .filter(|item| item.refuses)
        .cloned()
        .collect();
    if refused.is_empty() || !writes_copper(stack, options) {
        return Ok(());
    }
    Err(super::FabError::UnknownLayers(refused))
}

/// The notes of `items`, for every set that is written (#4385): a set of
/// drill or placement files only names them too. A set [`check`] refused is
/// never written, so an item that refuses is noted only where the set
/// writes no copper.
pub(super) fn notes(items: &[UnknownLayerItem]) -> Vec<super::FabNote> {
    (items.iter())
        .map(|item| super::FabNote::UnknownLayer { item: item.clone() })
        .collect()
}

/// Whether the set writes any copper layer of `stack`.
fn writes_copper(stack: &CopperStack, options: &super::FabOptions) -> bool {
    use super::layers::{FabLayer, layer_id};
    if options.ipc2581 || options.odb.is_some() {
        return true;
    }
    options.gerber
        && (stack.layers().iter())
            .map(|copper| layer_id(FabLayer::Copper(*copper)))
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
