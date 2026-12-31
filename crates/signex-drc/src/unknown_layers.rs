//! Board items on a layer name this build does not know (#4341): no check
//! runs for them on that name. Which items are listed, and why some are
//! not: `docs/DRC_RULES.md`, "Unknown layer names".

use pcb_geom::layer_mask;
use signex_i18n_ids::{Arg, Translatable, ids};
use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Pad, PadType, PcbBoard, Via, ViaType};
use signex_types::zone_keepout::KEEPOUT_FILL;
use uuid::Uuid;

/// What an item on an unknown layer name is, in the order a note counts
/// them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnknownLayerKind {
    Track,
    Arc,
    Via,
    Pad,
    Zone,
    Keepout,
    Drawing,
    String,
    FootprintDrawing,
    /// A footprint's own layer (#4431): its pads are checked, on the top
    /// side the name falls back to. Named in a note of its own, not in the
    /// counts.
    Footprint,
}

impl UnknownLayerKind {
    /// The kinds a note counts, in order; a footprint has its own note.
    const ALL: [UnknownLayerKind; 9] = [
        Self::Track,
        Self::Arc,
        Self::Via,
        Self::Pad,
        Self::Zone,
        Self::Keepout,
        Self::Drawing,
        Self::String,
        Self::FootprintDrawing,
    ];

    /// The word the message selects on.
    fn token(self) -> &'static str {
        match self {
            Self::Track => "track",
            Self::Arc => "arc",
            Self::Via => "via",
            Self::Pad => "pad",
            Self::Zone => "zone",
            Self::Keepout => "keepout",
            Self::Drawing => "drawing",
            Self::String => "string",
            Self::FootprintDrawing => "footprint-drawing",
            Self::Footprint => "footprint",
        }
    }
}

/// An item no check ran for on its unknown layer name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownLayerItem {
    pub kind: UnknownLayerKind,
    /// The item's id; a footprint drawing's footprint.
    pub id: Uuid,
    /// A footprint drawing's place among its footprint's drawings.
    pub index: Option<usize>,
    /// The first unknown layer name, as the board file has it.
    pub layer: String,
}

/// Each item of `board` no check runs for on an unknown layer name, by
/// kind in board order: tracks, arcs, vias, pads (the footprints', then the
/// free ones), copper zones, keepouts, board drawings, strings, footprint
/// drawings, footprints.
pub fn unknown_layer_items(board: &PcbBoard) -> Vec<UnknownLayerItem> {
    let mut out = Vec::new();
    let mut add = |kind, id, index, layer: &str| {
        out.push(UnknownLayerItem {
            kind,
            id,
            index,
            layer: layer.to_string(),
        });
    };
    copper_items(board, &mut add);
    keepouts_and_drawings(board, &mut add);
    out
}

/// What [`unknown_layer_items`] lists of one item: its kind, id, place
/// among its footprint's drawings and unknown layer name.
type Add<'f> = dyn FnMut(UnknownLayerKind, Uuid, Option<usize>, &str) + 'f;

/// The first layer name of `name` alone, when this build does not know it.
fn single(name: &str) -> Option<&str> {
    unknown(std::iter::once(name))
}

/// The tracks, arcs, vias, pads and copper zones no check runs for on an
/// unknown name.
fn copper_items(board: &PcbBoard, add: &mut Add<'_>) {
    for segment in &board.segments {
        if let Some(layer) = single(&segment.layer) {
            add(UnknownLayerKind::Track, segment.uuid, None, layer);
        }
    }
    for arc in &board.free.arcs {
        if let Some(layer) = single(&arc.layer) {
            add(UnknownLayerKind::Arc, arc.uuid, None, layer);
        }
    }
    for via in board.vias.iter().filter(|via| via_left_out(via)) {
        if let Some(layer) = unknown(via.layers.iter().map(String::as_str)) {
            add(UnknownLayerKind::Via, via.uuid, None, layer);
        }
    }
    let pads = (board.footprints.iter())
        .flat_map(|footprint| &footprint.pads)
        .chain(&board.free.pads);
    for pad in pads.filter(|pad| pad_left_out(pad)) {
        if let Some(layer) = unknown(pad.layers.iter().map(String::as_str)) {
            add(UnknownLayerKind::Pad, pad.uuid, None, layer);
        }
    }
    for zone in board.zones.iter().filter(|zone| !zone.is_rule_area()) {
        if let Some(layer) = single(&zone.layer) {
            add(UnknownLayerKind::Zone, zone.uuid, None, layer);
        }
    }
}

/// The keepouts, board drawings, strings and footprint drawings no check
/// runs for on an unknown name, then the footprints placed on one.
fn keepouts_and_drawings(board: &PcbBoard, add: &mut Add<'_>) {
    // A keepout on a known layer without copper keeps nothing clear and is
    // quiet; on an unknown name it may be a copper keepout never checked.
    for zone in board
        .zones
        .iter()
        .filter(|zone| zone.fill_type == KEEPOUT_FILL)
    {
        if let Some(layer) = single(&zone.layer) {
            add(UnknownLayerKind::Keepout, zone.uuid, None, layer);
        }
    }
    for graphic in &board.graphics {
        if let Some(layer) = single(&graphic.layer) {
            add(UnknownLayerKind::Drawing, graphic.uuid, None, layer);
        }
    }
    for text in &board.texts {
        if let Some(layer) = single(&text.layer) {
            add(UnknownLayerKind::String, text.uuid, None, layer);
        }
    }
    for footprint in &board.footprints {
        for (index, graphic) in footprint.graphics.iter().enumerate() {
            if let Some(layer) = single(&graphic.layer) {
                let kind = UnknownLayerKind::FootprintDrawing;
                add(kind, footprint.uuid, Some(index), layer);
            }
        }
    }
    // The fabrication outputs refuse such a footprint for copper (#4385).
    for footprint in &board.footprints {
        if let Some(layer) = single(&footprint.layer) {
            add(UnknownLayerKind::Footprint, footprint.uuid, None, layer);
        }
    }
}

/// A through via reaches every copper layer; a blind or micro via spans
/// its known names only, so an unknown one may cut its copper short.
fn via_left_out(via: &Via) -> bool {
    via.via_type != ViaType::Through
}

/// A plated through pad reaches every copper layer; a non-plated hole's pad
/// has the copper its list names; a surface pad with no known copper name
/// is checked only on its footprint's side, which the name may not be.
fn pad_left_out(pad: &Pad) -> bool {
    match pad.pad_type {
        PadType::Thru => false,
        PadType::NpThru => true,
        PadType::Smd | PadType::Connect => layer_mask(pad.layers.iter().map(String::as_str)) == 0,
    }
}

/// The first of `names` that is a layer name this build does not know.
fn unknown<'a>(names: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    (names.into_iter()).find(|name| !name.trim().is_empty() && parse_pcb_layer(name).is_none())
}

/// One note per unknown layer name of `items`, in the order the names are
/// first met, counting its items by kind: one misnamed layer gives one
/// note, however many items are on it. Then one note per footprint on an
/// unknown name (#4431): its pads were checked, on the top side. Shared
/// with Run DRC's Messages.
pub fn unknown_layer_notes(items: &[UnknownLayerItem]) -> Vec<Translatable> {
    let (footprints, items): (Vec<&UnknownLayerItem>, Vec<&UnknownLayerItem>) =
        (items.iter()).partition(|item| item.kind == UnknownLayerKind::Footprint);
    let mut notes = layer_notes(&items);
    notes.extend(footprints.into_iter().map(|footprint| {
        Translatable::new(ids::DRC_NOTE_UNKNOWN_LAYER_FOOTPRINT)
            .arg("id", footprint.id.to_string())
            .arg("layer", footprint.layer.as_str())
    }));
    notes
}

/// The per-name notes of `items`, none a footprint.
fn layer_notes(items: &[&UnknownLayerItem]) -> Vec<Translatable> {
    let mut names: Vec<&str> = Vec::new();
    for item in items {
        if !names.contains(&item.layer.as_str()) {
            names.push(&item.layer);
        }
    }
    (names.into_iter())
        .map(|name| {
            let on: Vec<&UnknownLayerItem> = (items.iter().copied())
                .filter(|item| item.layer == name)
                .collect();
            let pads = on
                .iter()
                .filter(|i| i.kind == UnknownLayerKind::Pad)
                .count();
            Translatable::new(ids::DRC_NOTE_UNKNOWN_LAYER)
                .arg("layer", name)
                .arg("count", on.len())
                .arg("pads", pads)
                .arg("items", kinds_list(&on))
        })
        .collect()
}

/// The kinds of `items` with their counts as one message: "12 tracks, 1
/// via", nested as the fabrication lists nest their items.
fn kinds_list(items: &[&UnknownLayerItem]) -> Arg {
    let counted: Vec<(UnknownLayerKind, usize)> = (UnknownLayerKind::ALL.iter())
        .map(|&kind| (kind, items.iter().filter(|i| i.kind == kind).count()))
        .filter(|(_, count)| *count > 0)
        .collect();
    let list = (counted.iter().rev()).fold(None, |rest: Option<Translatable>, (kind, count)| {
        let id = match rest {
            None => ids::DRC_NOTE_UNKNOWN_LAYER_KIND,
            Some(_) => ids::DRC_NOTE_UNKNOWN_LAYER_KIND_THEN,
        };
        let line = Translatable::new(id)
            .arg("kind", kind.token())
            .arg("count", *count);
        Some(match rest {
            None => line,
            Some(rest) => line.arg("rest", rest),
        })
    });
    list.map_or_else(|| Arg::from(""), Arg::from)
}
