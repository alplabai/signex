//! What a fabrication run reports, as data: a catalog message id with its
//! arguments. This crate words nothing. The app renders a [`FabMessage`]
//! through its `I18n` (`I18n::message(id, &args)`, so the screen keeps its
//! bidi isolation marks); `signex-batch` renders it in en-US
//! ([`FabMessage::to_translatable`]). Both read the arguments from this one
//! mapping, so the two sides cannot word a note differently.

use pcb_geom::{FailedFill, GeomError};
use signex_i18n_ids::{Arg, MessageId, Translatable, ids};
use signex_types::pcb_graphic::BoardGraphicKind;
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_sketch::PocketFault;
use signex_types::sketch::attr::PocketSide;

use super::{DrawnCopperFault, DrawnCopperItem, FabError, FabNote, FailedZone, UnknownLayerItem};

/// A catalog message with its named arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct FabMessage {
    id: MessageId,
    args: Vec<(&'static str, Arg)>,
}

impl FabMessage {
    /// The message `id`, without arguments so far.
    pub fn new(id: MessageId) -> Self {
        Self {
            id,
            args: Vec::new(),
        }
    }

    /// `self` with the argument `name` set to `value`.
    #[must_use]
    pub fn arg(mut self, name: &'static str, value: impl Into<Arg>) -> Self {
        self.args.push((name, value.into()));
        self
    }

    pub fn id(&self) -> MessageId {
        self.id
    }

    /// The arguments in the shape a renderer takes.
    pub fn args(&self) -> Vec<(&str, Arg)> {
        self.args.iter().map(|(n, a)| (*n, a.clone())).collect()
    }

    /// The message as a value that renders itself with any `I18n`.
    pub fn to_translatable(&self) -> Translatable {
        self.args
            .iter()
            .fold(Translatable::new(self.id), |t, (n, a)| t.arg(n, a.clone()))
    }
}

/// Why the files of a board could not be made.
pub fn refused_message(error: &FabError) -> FabMessage {
    match error {
        FabError::NothingSelected => FabMessage::new(ids::FAB_OUTPUTS_NOTHING_SELECTED),
        FabError::BadName => FabMessage::new(ids::FAB_OUTPUTS_BAD_NAME),
        FabError::NoOutline => FabMessage::new(ids::FAB_OUTPUTS_NO_OUTLINE),
        FabError::UnknownGerberLayers(layers) => {
            FabMessage::new(ids::FAB_OUTPUTS_GERBER_UNKNOWN_LAYERS).arg("why", layers.join(", "))
        }
        FabError::GerberFormatTooNarrow { needed } => {
            FabMessage::new(ids::FAB_OUTPUTS_GERBER_FORMAT_NARROW).arg("why", needed.to_string())
        }
        FabError::PourFillsFailed(failed) => FabMessage::new(ids::FAB_OUTPUTS_POUR_FILLS_FAILED)
            .arg("count", failed.len())
            .arg("pours", failed_fills_list(failed)),
        FabError::ZoneOutlinesFailed(failed) => FabMessage::new(ids::FAB_OUTPUTS_ZONES_FAILED)
            .arg("count", failed.len())
            .arg("zones", failed_zones_list(failed)),
        FabError::PadsUnbuildable(pads) => FabMessage::new(ids::FAB_OUTPUTS_PADS_UNBUILDABLE)
            .arg("count", pads.len())
            .arg("pads", unbuildable_pads_list(pads)),
        FabError::OpeningsUnbuildable(openings) => {
            FabMessage::new(ids::FAB_OUTPUTS_OPENINGS_UNBUILDABLE)
                .arg("count", openings.len())
                .arg("openings", unbuildable_openings_list(openings))
        }
        FabError::UnknownLayers(items) => FabMessage::new(ids::FAB_OUTPUTS_UNKNOWN_LAYERS)
            .arg("count", items.len())
            .arg("items", unknown_layers_list(items)),
    }
}

/// Mask and paste openings that cannot be built (#4328) as one message:
/// each by which opening, its face, its pad's number and designator (a free
/// pad by its id) and the fault, each nesting the ones after it. Empty for
/// no opening. The items are Run DRC's (`signex_drc::unbuildable_opening_item`).
pub fn unbuildable_openings_list(openings: &[super::UnbuildableOpening]) -> Arg {
    signex_drc::unbuildable_openings_list(openings).map_or_else(|| Arg::from(""), Arg::from)
}

/// Copper items on an unknown layer name (#4216) as one message: each
/// item's kind, id and layer name, nested as [`failed_zones_list`] nests
/// the zones. Empty for no item.
pub fn unknown_layers_list(items: &[UnknownLayerItem]) -> Arg {
    let list = (items.iter().rev()).fold(None, |rest: Option<Translatable>, item| {
        let id = match rest {
            None => ids::FAB_OUTPUTS_UNKNOWN_LAYER_ITEM,
            Some(_) => ids::FAB_OUTPUTS_UNKNOWN_LAYER_ITEM_THEN,
        };
        let line = Translatable::new(id)
            .arg("kind", item.kind.token())
            .arg("id", item.id.as_str())
            .arg("layer", item.layer.as_str());
        Some(match rest {
            None => line,
            Some(rest) => line.arg("rest", rest),
        })
    });
    list.map_or_else(|| Arg::from(""), Arg::from)
}

/// Pads whose shape cannot be built (#4288) as one message, each pad by its
/// number and designator (a free pad by its id) and its fault, as Run DRC
/// names it. Empty for no pad.
pub fn unbuildable_pads_list(pads: &[signex_drc::UnbuildablePad]) -> Arg {
    signex_drc::unbuildable_pads_list(pads).map_or_else(|| Arg::from(""), Arg::from)
}

/// Solid zones the geometry cannot hold (#4211) as one message: each zone's
/// id and layer (its stack name, #2569), nested as [`failed_fills_list`] nests the pours. Empty for
/// no zone.
pub fn failed_zones_list(failed: &[FailedZone]) -> Arg {
    let list = (failed.iter().rev()).fold(None, |rest: Option<Translatable>, failed| {
        let id = match rest {
            None => ids::FAB_OUTPUTS_ZONE_NOT_HELD,
            Some(_) => ids::FAB_OUTPUTS_ZONE_NOT_HELD_THEN,
        };
        let item = Translatable::new(id)
            .arg("zone", failed.zone.to_string())
            .arg("layer", copper_layer_name(failed.copper, failed.number));
        Some(match rest {
            None => item,
            Some(rest) => item.arg("rest", rest),
        })
    });
    list.map_or_else(|| Arg::from(""), Arg::from)
}

/// Pours whose fill could not be computed (#4012) as one message: each
/// pour's id and its reason in the catalog's words (`pcb-pour-unfilled-*`),
/// each pour a message nesting the ones after it. Empty for no pour.
pub fn failed_fills_list(failed: &[FailedFill]) -> Arg {
    let list = (failed.iter().rev()).fold(None, |rest: Option<Translatable>, failed| {
        let id = match rest {
            None => ids::FAB_OUTPUTS_POUR_NOT_FILLED,
            Some(_) => ids::FAB_OUTPUTS_POUR_NOT_FILLED_THEN,
        };
        let item = Translatable::new(id)
            .arg("pour", failed.zone.to_string())
            .arg("reason", failed.why.as_str());
        Some(match rest {
            None => item,
            Some(rest) => item.arg("rest", rest),
        })
    });
    list.map_or_else(|| Arg::from(""), Arg::from)
}

/// Why the board's panel could not be laid out; `why` is the reason.
pub fn panel_refused_message(why: &str) -> FabMessage {
    FabMessage::new(ids::FAB_OUTPUTS_PANEL_REFUSED).arg("why", why)
}

/// What a written fabrication file leaves out.
pub fn note_message(note: &FabNote) -> FabMessage {
    let count = note.count();
    match note {
        FabNote::ZonesNotFilled { .. } => {
            FabMessage::new(ids::FAB_OUTPUTS_NOTE_ZONES).arg("count", count)
        }
        FabNote::SourceFills { .. } => {
            FabMessage::new(ids::FAB_OUTPUTS_NOTE_SOURCE_FILLS).arg("count", count)
        }
        FabNote::PartsWithoutDesignator { .. } => {
            FabMessage::new(ids::FAB_OUTPUTS_NOTE_UNNAMED_PARTS).arg("count", count)
        }
        FabNote::ItemsSkipped { .. } => {
            FabMessage::new(ids::FAB_OUTPUTS_NOTE_SKIPPED).arg("count", count)
        }
        FabNote::DrawnCopperSkipped {
            item,
            layer,
            number,
            fault,
        } => drawn_copper_message(*item, (*layer, *number), *fault),
        FabNote::FootprintCopperSkipped {
            designator,
            footprint,
            index,
            layer,
            number,
            fault,
        } => {
            let (fault, field, why) = fault_args(*fault);
            FabMessage::new(ids::FAB_OUTPUTS_NOTE_FOOTPRINT_COPPER)
                .arg("index", index.to_string())
                .arg("designator", designator.as_str())
                .arg("id", format!("{footprint}/graphic/{index}"))
                .arg("layer", copper_layer_name(*layer, *number))
                .arg("fault", fault)
                .arg("field", field)
                .arg("why", why)
        }
        FabNote::PocketSkipped { id, fault } => {
            let fault = match fault {
                PocketFault::NoDepth => "no-depth",
                PocketFault::NotFinite => "not-finite",
                PocketFault::NotPositive => "not-positive",
                PocketFault::NotLessThanThickness => "too-deep",
            };
            FabMessage::new(ids::FAB_OUTPUTS_NOTE_POCKET)
                .arg("id", id.to_string())
                .arg("fault", fault)
        }
        FabNote::PocketImageNotListed { side } => {
            let (side, layer) = match side {
                PocketSide::Top => ("top", "depthrout-top"),
                PocketSide::Bottom => ("bottom", "depthrout-bottom"),
            };
            FabMessage::new(ids::FAB_OUTPUTS_NOTE_POCKET_IMAGE)
                .arg("side", side)
                .arg("layer", layer)
        }
        FabNote::StaleStockLand { designator, land } => {
            FabMessage::new(ids::FAB_OUTPUTS_NOTE_STALE_STOCK_LAND)
                .arg("designator", designator.as_str())
                .arg("land", *land)
        }
        FabNote::UnknownLayer { item } => FabMessage::new(ids::FAB_OUTPUTS_NOTE_UNKNOWN_LAYER)
            .arg("kind", item.kind.token())
            .arg("id", item.id.as_str())
            .arg("layer", item.layer.as_str()),
        FabNote::TextInStrokeFont { id, family, miss } => {
            let (cause, why) = stroke_font_cause(miss);
            FabMessage::new(ids::FAB_OUTPUTS_NOTE_TEXT_STROKE_FONT)
                .arg("id", id.to_string())
                .arg("family", family.as_str())
                .arg("cause", cause)
                .arg("why", why)
        }
        FabNote::FootprintTextInStrokeFont {
            designator,
            field,
            family,
            miss,
        } => {
            let (cause, why) = stroke_font_cause(miss);
            FabMessage::new(ids::FAB_OUTPUTS_NOTE_FOOTPRINT_TEXT_STROKE_FONT)
                .arg("designator", designator.as_str())
                .arg("field", *field)
                .arg("family", family.as_str())
                .arg("cause", cause)
                .arg("why", why)
        }
        FabNote::FreeTextInStrokeFont {
            designator,
            number,
            family,
            miss,
        } => {
            let (cause, why) = stroke_font_cause(miss);
            FabMessage::new(ids::FAB_OUTPUTS_NOTE_FOOTPRINT_TEXT_STROKE_FONT)
                .arg("designator", designator.as_str())
                .arg("field", "text")
                .arg("number", number.to_string())
                .arg("family", family.as_str())
                .arg("cause", cause)
                .arg("why", why)
        }
    }
}

/// The `$cause` selector and the `$why` of a string's stroke-font note.
fn stroke_font_cause(miss: &signex_types::pcb_text_face::GlyphMiss) -> (&'static str, String) {
    use signex_types::pcb_text_face::{GlyphMiss, named_characters};
    match miss {
        GlyphMiss::NotInProject => ("missing", String::new()),
        GlyphMiss::Unreadable(why) => ("unreadable", why.clone()),
        GlyphMiss::TooComplex => ("complex", String::new()),
        GlyphMiss::FontsLoading => ("loading", String::new()),
        GlyphMiss::MissingCharacters(chars) => ("lacks", named_characters(chars)),
    }
}

/// A board drawing or string left out of the copper (#2883), named by its
/// kind, identity and layer (its stack name, #2569), with why. The layer's
/// name is a nested message, rendered in the renderer's language.
fn drawn_copper_message(
    item: DrawnCopperItem,
    (layer, number): (CopperLayer, u32),
    fault: DrawnCopperFault,
) -> FabMessage {
    let (kind, id) = match item {
        DrawnCopperItem::Text { id } => ("string", id.to_string()),
        // Named as the design rule check names it: `<footprint>/<field>`.
        DrawnCopperItem::FootprintText { footprint, field } => {
            (field.id(), format!("{footprint}/{}", field.id()))
        }
        DrawnCopperItem::Drawing { id, kind } => (
            match kind {
                Some(BoardGraphicKind::Line) => "line",
                Some(BoardGraphicKind::Arc) => "arc",
                Some(BoardGraphicKind::Circle) => "circle",
                Some(BoardGraphicKind::Rectangle) => "rectangle",
                Some(BoardGraphicKind::TextFrame) => "text-frame",
                None => "other",
            },
            id.to_string(),
        ),
    };
    let (fault, field, why) = fault_args(fault);
    FabMessage::new(ids::FAB_OUTPUTS_NOTE_DRAWN_COPPER)
        .arg("kind", kind)
        .arg("id", id)
        .arg("layer", copper_layer_name(layer, number))
        .arg("fault", fault)
        .arg("field", field)
        .arg("why", why)
}

/// The `fault`, `field` and `why` arguments of a drawn copper note, a
/// board's (#2883) or a footprint's (#2912).
fn fault_args(fault: DrawnCopperFault) -> (&'static str, &'static str, String) {
    match fault {
        DrawnCopperFault::UnknownKind => ("unknown-kind", "", String::new()),
        DrawnCopperFault::MissingPoints => ("missing-points", "", String::new()),
        DrawnCopperFault::Geometry(GeomError::Unrepresentable(field)) => {
            ("unrepresentable", field, String::new())
        }
        DrawnCopperFault::Geometry(other) => ("other", "", other.to_string()),
    }
}

/// A copper layer's stack name (#2569), as a nested message rendered in the
/// renderer's language.
fn copper_layer_name(layer: CopperLayer, number: u32) -> Translatable {
    let layer_id = match layer {
        CopperLayer::Top => ids::PCB_LAYER_COPPER_TOP,
        CopperLayer::Bottom => ids::PCB_LAYER_COPPER_BOTTOM,
        CopperLayer::Inner(_) => ids::PCB_LAYER_COPPER_INNER,
    };
    Translatable::new(layer_id).arg("number", number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn a_count_note_carries_its_count() {
        let m = note_message(&FabNote::ZonesNotFilled { count: 3 });
        assert_eq!(m.id(), ids::FAB_OUTPUTS_NOTE_ZONES);
        assert_eq!(m.args(), [("count", Arg::from(3_usize))]);
    }

    #[test]
    fn a_drawn_copper_note_names_its_layer_as_a_nested_message() {
        let m = note_message(&FabNote::DrawnCopperSkipped {
            item: DrawnCopperItem::Text { id: Uuid::nil() },
            layer: CopperLayer::Top,
            number: 1,
            fault: DrawnCopperFault::UnknownKind,
        });
        let layer = m
            .args()
            .into_iter()
            .find(|(name, _)| *name == "layer")
            .map(|(_, arg)| arg);
        let nested = Translatable::new(ids::PCB_LAYER_COPPER_TOP).arg("number", 1_u32);
        assert_eq!(layer, Some(Arg::from(nested)));
    }

    #[test]
    fn a_refusal_with_a_reason_carries_it_as_why() {
        let m = refused_message(&FabError::UnknownGerberLayers(vec!["a".into(), "b".into()]));
        assert_eq!(m.id(), ids::FAB_OUTPUTS_GERBER_UNKNOWN_LAYERS);
        assert_eq!(m.args(), [("why", Arg::from("a, b"))]);
        assert!(refused_message(&FabError::NoOutline).args().is_empty());
    }
}
