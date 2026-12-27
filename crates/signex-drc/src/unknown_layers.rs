//! Board items on a layer name this build does not know (#4341):
//! `parse_pcb_layer` reads `None` for it, `layer_mask` gives 0, and the
//! copper checks and the obstacle index leave the item out. Each item whose
//! copper falls out of the check that way is listed as not checked, so a
//! run is not clean: a track, arc or copper zone on such a name, a blind or
//! micro via (its span is read from known names only) or a non-plated
//! hole's pad naming one, and a surface pad with such a name and no known
//! copper name. A through via or plated through pad reaches every copper
//! layer whatever its list holds, and a surface pad with a known copper
//! name is checked there, so an unknown extra name on them is not listed;
//! the fabrication outputs decide the same way (#4216). A known layer with
//! no copper (a mechanical layer) and an empty name are not unknown.

use pcb_geom::layer_mask;
use signex_i18n_ids::{Translatable, ids};
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Pad, PadType, PcbBoard, Via, ViaType};
use uuid::Uuid;

/// What an item on an unknown layer name is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownLayerKind {
    Track,
    Arc,
    Via,
    Pad,
    Zone,
}

impl UnknownLayerKind {
    /// The word the message selects on.
    fn token(self) -> &'static str {
        match self {
            Self::Track => "track",
            Self::Arc => "arc",
            Self::Via => "via",
            Self::Pad => "pad",
            Self::Zone => "zone",
        }
    }
}

/// An item the check left out for its unknown layer name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownLayerItem {
    pub kind: UnknownLayerKind,
    pub id: Uuid,
    /// The first unknown layer name, as the board file has it.
    pub layer: String,
}

/// Each item of `board` whose copper the check leaves out for an unknown
/// layer name, by kind in board order: tracks, arcs, vias, pads (the
/// footprints', then the free ones), copper zones.
pub fn unknown_layer_items(board: &PcbBoard) -> Vec<UnknownLayerItem> {
    let mut out = Vec::new();
    let mut add = |kind, id, layer: &str| {
        out.push(UnknownLayerItem {
            kind,
            id,
            layer: layer.to_string(),
        });
    };
    for segment in &board.segments {
        if let Some(layer) = unknown(std::iter::once(&segment.layer)) {
            add(UnknownLayerKind::Track, segment.uuid, layer);
        }
    }
    for arc in &board.free.arcs {
        if let Some(layer) = unknown(std::iter::once(&arc.layer)) {
            add(UnknownLayerKind::Arc, arc.uuid, layer);
        }
    }
    for via in board.vias.iter().filter(|via| via_left_out(via)) {
        if let Some(layer) = unknown(&via.layers) {
            add(UnknownLayerKind::Via, via.uuid, layer);
        }
    }
    let pads = (board.footprints.iter())
        .flat_map(|footprint| &footprint.pads)
        .chain(&board.free.pads);
    for pad in pads.filter(|pad| pad_left_out(pad)) {
        if let Some(layer) = unknown(&pad.layers) {
            add(UnknownLayerKind::Pad, pad.uuid, layer);
        }
    }
    let copper_zones = (board.zones.iter()).filter(|zone| {
        !zone.is_rule_area() && zone.as_keepout().is_none() && !zone.is_pour_cutout()
    });
    for zone in copper_zones {
        if let Some(layer) = unknown(std::iter::once(&zone.layer)) {
            add(UnknownLayerKind::Zone, zone.uuid, layer);
        }
    }
    out
}

/// A through via reaches every copper layer; a blind or micro via spans
/// its known names only, so an unknown one may cut its copper short.
fn via_left_out(via: &Via) -> bool {
    via.via_type != ViaType::Through
}

/// A plated through pad reaches every copper layer; a non-plated hole's pad
/// has the copper its list names; a surface pad with no known copper name
/// is checked on its footprint's side, which the unknown name may not be.
fn pad_left_out(pad: &Pad) -> bool {
    match pad.pad_type {
        PadType::Thru => false,
        PadType::NpThru => true,
        PadType::Smd | PadType::Connect => layer_mask(pad.layers.iter().map(String::as_str)) == 0,
    }
}

/// The first of `names` that is a layer name this build does not know.
fn unknown<'a>(names: impl IntoIterator<Item = &'a String>) -> Option<&'a str> {
    (names.into_iter())
        .map(String::as_str)
        .find(|name| !name.trim().is_empty() && parse_pcb_layer(name).is_none())
}

/// The note for `item`: not checked, its layer name unknown. Shared with
/// Run DRC's Messages.
pub fn unknown_layer_warning(item: &UnknownLayerItem) -> Translatable {
    Translatable::new(ids::DRC_NOTE_UNKNOWN_LAYER)
        .arg("kind", item.kind.token())
        .arg("id", item.id.to_string())
        .arg("layer", item.layer.as_str())
}
