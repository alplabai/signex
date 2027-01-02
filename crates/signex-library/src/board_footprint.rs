//! A library footprint as a board footprint (#663, #1312): the stored pads,
//! silkscreen, fab, courtyard, the graphics on other board layers (#3133)
//! and the footprint's own cutouts and pockets (#3201, footprint-owned:
//! Caner, 2026-11-30), read as they are. The sketch solver never
//! runs here; the footprint is what its last bake stored.
//!
//! Nothing is guessed. A layer token, pad shape, drill or pad setting the
//! board cannot hold, and a footprint feature it has no place for (anchor,
//! pours and the like), refuse the whole footprint with
//! [`FootprintResolveError::Unconvertible`]. The 3D body and STEP model are
//! not carried and do not refuse (maintainer decision, Caner, 2026-11-09): the
//! board footprint keeps `library_ref` to the library footprint, and the 3D
//! view reads the model from there. Nothing is copied, nothing is lost.
//!
//! Mapping rules: `docs/architecture/library-footprint-bindings.md`, "Board footprints".

use signex_types::format::{parse_pcb_layer, pcb_layer_token};
use signex_types::object_id::IdSource;
use signex_types::part::FootprintResolveError;
use signex_types::pcb::{self, DrillDef, LayerDef, PadType, Point};
use signex_types::pcb_drill_slot::DrillSlot;
use signex_types::pcb_layer::{
    CopperLayer, InnerCopper, MechanicalLayer, PcbLayer, TechnicalLayer,
};
use signex_types::pcb_pad_shape::pad_shape_fault;
use signex_types::pcb_sketch::PcbCutout;
use signex_types::property::PcbProperty;

use crate::primitive::footprint::{
    ComponentType, Drill, Footprint, FpCutout, FpGraphic, FpGraphicKind, FpLayerGraphic, LayerId,
    Pad, PadKind, PadShape, PocketSide,
};

/// The board form of `footprint`: top side, origin at (0, 0), rotation 0,
/// no link and no library identity (the resolver sets that). The footprint
/// and its pads get fresh uuids from `ids`, since one library footprint is
/// placed many times. Reference and Value texts are created empty. Crate-private: a
/// caller goes through `resolve_part_footprint`, which sets the library
/// identity, so no placed footprint loses its library link (#1312 review).
pub(crate) fn board_footprint(
    footprint: &Footprint,
    ids: &mut impl IdSource,
) -> Result<pcb::Footprint, FootprintResolveError> {
    refuse_unheld_features(footprint)?;
    let pads = footprint
        .pads
        .iter()
        .map(|pad| board_pad(pad, ids))
        .collect::<Result<Vec<_>, _>>()?;
    let mut graphics = Vec::new();
    for (list, layer) in [
        (&footprint.silk_f, TechnicalLayer::SilkscreenTop),
        (&footprint.silk_b, TechnicalLayer::SilkscreenBottom),
        (&footprint.fab_f, TechnicalLayer::FabTop),
        (&footprint.fab_b, TechnicalLayer::FabBottom),
        (&footprint.generated.silk, TechnicalLayer::SilkscreenTop),
        (&footprint.generated.assembly, TechnicalLayer::FabTop),
    ] {
        for graphic in list {
            graphics.push(board_graphic(graphic, PcbLayer::Technical(layer))?);
        }
    }
    for graphic in &footprint.layer_graphics {
        graphics.push(board_graphic(&graphic.graphic, other_layer(graphic)?)?);
    }
    if !footprint.courtyard.points.is_empty() {
        graphics.push(courtyard(
            &footprint.courtyard.points,
            footprint.generated.courtyard_line_width_mm,
        ));
    }
    let cutouts = footprint
        .cutouts
        .iter()
        .map(|cutout| board_cutout(cutout, ids))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(pcb::Footprint {
        cutouts,
        ..top_side_footprint(footprint, pads, graphics, ids)
    })
}

/// The board copper of `footprint`, for a view that places nothing (#2348).
#[derive(Debug, Clone)]
pub struct DrawnBoardFootprint {
    /// The pads the board can hold, converted as `board_footprint` converts
    /// them; no graphics.
    pub footprint: pcb::Footprint,
    /// Indices into the library footprint's pads of the pads the board cannot
    /// hold (shape, a slot it cannot cut, copper offset or layer); the caller draws those
    /// its own way.
    pub unheld_pads: Vec<usize>,
}

/// What the board draws of `footprint`'s copper, for a library preview.
/// Unlike `board_footprint` nothing refuses the whole footprint, and pad
/// settings that leave the copper alone (mask, paste, test point) are not
/// checked: the result is drawn, never placed. Uuids come from `ids`.
pub fn drawn_board_footprint(
    footprint: &Footprint,
    ids: &mut impl IdSource,
) -> DrawnBoardFootprint {
    let mut pads = Vec::new();
    let mut unheld_pads = Vec::new();
    for (index, pad) in footprint.pads.iter().enumerate() {
        match copper_pad(pad, ids) {
            Ok(held) => pads.push(held),
            Err(_) => unheld_pads.push(index),
        }
    }
    DrawnBoardFootprint {
        footprint: top_side_footprint(footprint, pads, Vec::new(), ids),
        unheld_pads,
    }
}

fn top_side_footprint(
    footprint: &Footprint,
    pads: Vec<pcb::Pad>,
    graphics: Vec<pcb::FpGraphic>,
    ids: &mut impl IdSource,
) -> pcb::Footprint {
    pcb::Footprint {
        uuid: ids.next_id(),
        reference: String::new(),
        value: String::new(),
        footprint_id: footprint.name.clone(),
        position: Point { x: 0.0, y: 0.0 },
        rotation: 0.0,
        layer: pcb_layer_token(PcbLayer::Copper(CopperLayer::Top)),
        locked: false,
        pads,
        graphics,
        properties: vec![
            text_property("Reference", TechnicalLayer::SilkscreenTop),
            text_property("Value", TechnicalLayer::FabTop),
        ],
        cutouts: Vec::new(),
        keepouts: Vec::new(),
        schematic_link: None,
        library_ref: None,
        component: Box::new(component_attributes(footprint)),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    }
}

/// The component settings a library footprint brings to the board (#2365):
/// its type, height and description. A height the board cannot hold
/// (negative or not a number) is left unset.
fn component_attributes(footprint: &Footprint) -> pcb::ComponentAttributes {
    let component_type = match footprint.component_type {
        ComponentType::Standard => pcb::ComponentType::Standard,
        ComponentType::StandardNoBom => pcb::ComponentType::StandardNoBom,
        ComponentType::Mechanical => pcb::ComponentType::Mechanical,
        ComponentType::Graphical => pcb::ComponentType::Graphical,
        ComponentType::NetTie => pcb::ComponentType::NetTie,
        ComponentType::NetTieInBom => pcb::ComponentType::NetTieInBom,
        ComponentType::Jumper => pcb::ComponentType::Jumper,
    };
    pcb::ComponentAttributes {
        component_type,
        height_mm: footprint
            .height_mm
            .filter(|h| h.is_finite() && *h >= 0.0)
            .unwrap_or(0.0),
        description: footprint.description.clone(),
        ..pcb::ComponentAttributes::default()
    }
}

/// The board layer of a graphic on another layer (#3133): the layer its id
/// names. A name the board does not know, and a copper layer (copper is
/// pads, not drawings, on a footprint), refuse the footprint.
fn other_layer(graphic: &FpLayerGraphic) -> Result<PcbLayer, FootprintResolveError> {
    match graphic.board_layer() {
        Some(layer) if layer.is_copper() => Err(unconvertible(
            "footprint graphic on a copper layer",
            graphic.layer.as_str(),
        )),
        Some(layer) => Ok(layer),
        None => Err(unconvertible(
            "footprint graphic layer",
            graphic.layer.as_str(),
        )),
    }
}

/// The mechanical layers the graphics of `footprint` are on that the
/// board's layer table `board_layers` does not list, each once, lowest
/// first (#3133). Every board has the technical layers; a mechanical layer
/// is the board's only once its table lists it, so placement names these.
pub fn unlisted_mechanical_layers(
    footprint: &pcb::Footprint,
    board_layers: &[LayerDef],
) -> Vec<MechanicalLayer> {
    let listed: Vec<PcbLayer> = board_layers
        .iter()
        .filter_map(LayerDef::pcb_layer)
        .collect();
    let mut missing: Vec<MechanicalLayer> = footprint
        .graphics
        .iter()
        .filter_map(|g| match parse_pcb_layer(&g.layer) {
            Some(PcbLayer::Mechanical(m)) if !listed.contains(&PcbLayer::Mechanical(m)) => Some(m),
            _ => None,
        })
        .collect();
    missing.sort();
    missing.dedup();
    missing
}

fn unconvertible(what: &'static str, value: impl Into<String>) -> FootprintResolveError {
    FootprintResolveError::Unconvertible {
        what,
        value: value.into(),
    }
}

/// What a footprint is refused as when its sketch marks a pocket that its
/// last bake left no pocket for (a depth that failed to evaluate, #3301):
/// placing it would drop the pocket without a word.
pub(crate) const POCKET_NOT_BAKED: &str = "footprint pocket that did not bake";

/// A board footprint holds pads, graphics, texts and its own cutouts and
/// pockets (#3201). Copper pours, keepouts, v-scores and standalone mask or
/// paste shapes would be lost, so a footprint that has any is refused, not
/// carried over without.
fn refuse_unheld_features(footprint: &Footprint) -> Result<(), FootprintResolveError> {
    if footprint.anchor != [0.0, 0.0] {
        return Err(unconvertible(
            "footprint anchor",
            format!("{:?}", footprint.anchor),
        ));
    }
    let features = [
        ("footprint copper pours", footprint.pours.len()),
        ("footprint keepouts", footprint.keepouts.len()),
        (POCKET_NOT_BAKED, usize::from(has_unbaked_pocket(footprint))),
        ("footprint v-scores", footprint.v_scores.len()),
        ("footprint mask openings", footprint.mask_openings.len()),
        ("footprint mask exclusions", footprint.mask_excludes.len()),
        ("footprint paste apertures", footprint.paste_apertures.len()),
    ];
    match features.into_iter().find(|(_, count)| *count > 0) {
        Some((what, count)) => Err(unconvertible(what, count.to_string())),
        None => Ok(()),
    }
}

/// Whether the sketch of `footprint` marks a pocket (#2595) while its baked
/// cutouts hold none: a depth that failed to evaluate leaves no cutout
/// (#3301), so such a footprint is refused, not placed without its pocket.
/// A pocket is a cutout not through the board, with or without a depth
/// yet.
fn has_unbaked_pocket(footprint: &Footprint) -> bool {
    let sketched = footprint.sketch.as_ref().is_some_and(|sketch| {
        sketch
            .entities
            .iter()
            .filter(|e| !e.bake_skipped())
            .filter_map(|e| e.board_cutout.as_ref())
            .any(|attr| !attr.through)
    });
    sketched && footprint.cutouts.iter().all(|c| c.through)
}

/// The board form of a library cutout or pocket (#3201), in the footprint's
/// frame with a fresh uuid. A through cutout drops a stale depth or side,
/// which no output reads. A boundary with fewer than three corners or a
/// value that is not a number is refused, naming it.
fn board_cutout(
    cutout: &FpCutout,
    ids: &mut impl IdSource,
) -> Result<PcbCutout, FootprintResolveError> {
    let corners = &cutout.boundary.points;
    if corners.len() < 3 {
        return Err(unconvertible(
            "footprint cutout with fewer than three corners",
            corners.len().to_string(),
        ));
    }
    let finite = corners.iter().flatten().all(|v| v.is_finite())
        && cutout.edge_radius_mm.is_finite()
        && cutout.depth_mm.is_none_or(f64::is_finite);
    if !finite {
        return Err(unconvertible(
            "footprint cutout value that is not a number",
            format!("{corners:?}"),
        ));
    }
    let pocket = !cutout.through;
    Ok(PcbCutout {
        uuid: ids.next_id(),
        boundary: corners.iter().copied().map(point).collect(),
        edge_radius: cutout.edge_radius_mm,
        through: cutout.through,
        depth: cutout.depth_mm.filter(|_| pocket),
        side: if pocket { cutout.side } else { PocketSide::Top },
    })
}

fn point(xy: [f64; 2]) -> Point {
    Point { x: xy[0], y: xy[1] }
}

fn board_pad(pad: &Pad, ids: &mut impl IdSource) -> Result<pcb::Pad, FootprintResolveError> {
    // The shape is named before the pad settings when both refuse.
    pad_shape(&pad.shape)?;
    refuse_pad_settings(pad)?;
    let mut board = copper_pad(pad, ids)?;
    board.mask = margins::pad_mask(pad, &board)?;
    Ok(board)
}

/// The board pad of `pad`'s copper: shape, place, size, drill and layers.
fn copper_pad(pad: &Pad, ids: &mut impl IdSource) -> Result<pcb::Pad, FootprintResolveError> {
    let BoardShape {
        shape,
        roundrect_ratio,
        trapezoid_delta,
        custom_outline,
    } = pad_shape(&pad.shape)?;
    let offset = (pad.copper_offset_x_mm, pad.copper_offset_y_mm);
    if offset.0.unwrap_or(0.0) != 0.0 || offset.1.unwrap_or(0.0) != 0.0 {
        return Err(unconvertible(
            "pad copper offset",
            format!("{:?}, {:?}", offset.0, offset.1),
        ));
    }
    let board = pcb::Pad {
        uuid: ids.next_id(),
        number: pad.number.clone(),
        pad_type: pad_type(pad.kind),
        shape,
        position: point(pad.position),
        size: point(pad.size),
        drill: pad.drill.as_ref().map(|d| drill(pad, d)).transpose()?,
        layers: board_layers(&pad.layers)?,
        net: None,
        roundrect_ratio,
        trapezoid_delta,
        custom_outline,
        rotation: pad.rotation,
        layer_sizes: None,
        removed_rings: Vec::new(),
        net_locked: false,
        // #2593: the pour connecting to the board pad reads these.
        thermal: pad.thermal,
        // The caller that places the pad sets it (`board_pad`).
        mask: Default::default(),
        unknown: Default::default(),
        unknown_columns: Default::default(),
    };
    // Thermal values the board could not store (under 1 nm, say) are
    // refused here, naming the pad, rather than placed and refused on save.
    if let Some(fault) = board.thermal.fault() {
        return Err(unconvertible(
            fault.field(),
            format!("pad {}: {fault}", pad.number),
        ));
    }
    // A trapezoid or outline the board could not save is refused here,
    // naming the pad, rather than placed and lost on the next save.
    match pad_shape_fault(&board) {
        Some(fault) => Err(unconvertible(
            fault.field(),
            format!("pad {}: {fault}", pad.number),
        )),
        None => Ok(board),
    }
}

/// Pad settings the board has no field for: refused when not the default, so
/// a tented, paste-less, direct-connect, featured or test-point pad never
/// lands on the board as a plain one.
fn refuse_pad_settings(pad: &Pad) -> Result<(), FootprintResolveError> {
    let settings = [
        ("pad tented on top", pad.mask_tented_top),
        ("pad tented on bottom", pad.mask_tented_bottom),
        ("pad without paste on top", !pad.paste_enabled_top),
        ("pad without paste on bottom", !pad.paste_enabled_bottom),
        ("pad without thermal relief", !pad.thermal_relief),
        ("pad top feature", !pad.feature_top.is_none()),
        ("pad bottom feature", !pad.feature_bottom.is_none()),
        ("pad test point", !pad.testpoint.is_default()),
        ("pad electrical type", !pad.electrical_type.is_default()),
    ];
    match settings.into_iter().find(|(_, set)| *set) {
        Some((what, _)) => Err(unconvertible(what, pad.number.clone())),
        None => Ok(()),
    }
}

/// A plated half-hole is a plated hole on the board; a fiducial is a
/// surface pad whose layers say it has no paste.
fn pad_type(kind: PadKind) -> PadType {
    match kind {
        PadKind::Smd | PadKind::Fiducial => PadType::Smd,
        PadKind::Tht | PadKind::Castellated => PadType::Thru,
        PadKind::NptHole => PadType::NpThru,
        PadKind::ConnectorPad => PadType::Connect,
    }
}

/// A board pad's shape and the parameters it reads.
struct BoardShape {
    shape: pcb::PadShape,
    roundrect_ratio: f64,
    trapezoid_delta: Point,
    custom_outline: Vec<Point>,
}

impl BoardShape {
    fn plain(shape: pcb::PadShape) -> Self {
        BoardShape {
            shape,
            roundrect_ratio: 0.0,
            trapezoid_delta: Point::ZERO,
            custom_outline: Vec::new(),
        }
    }
}

fn pad_shape(shape: &PadShape) -> Result<BoardShape, FootprintResolveError> {
    match shape {
        PadShape::Round => Ok(BoardShape::plain(pcb::PadShape::Circle)),
        PadShape::Rect => Ok(BoardShape::plain(pcb::PadShape::Rect)),
        PadShape::Oval => Ok(BoardShape::plain(pcb::PadShape::Oval)),
        PadShape::RoundRect { radius_ratio } if (0.0..=0.5).contains(radius_ratio) => {
            Ok(BoardShape {
                roundrect_ratio: *radius_ratio,
                ..BoardShape::plain(pcb::PadShape::RoundRect)
            })
        }
        PadShape::RoundRect { radius_ratio } => {
            Err(unconvertible("pad corner ratio", radius_ratio.to_string()))
        }
        PadShape::Trapezoid { delta } => Ok(BoardShape {
            trapezoid_delta: point(*delta),
            ..BoardShape::plain(pcb::PadShape::Trapezoid)
        }),
        PadShape::Custom(polygon) => Ok(BoardShape {
            custom_outline: polygon.points.iter().map(|&p| point(p)).collect(),
            ..BoardShape::plain(pcb::PadShape::Custom)
        }),
        PadShape::Chamfered { .. } => Err(unconvertible("pad shape", "chamfered")),
    }
}

/// A round drill as it is; a slotted one (#3128) as the board's exact slot:
/// as long as stored, turned by the pad's hole rotation. A slot that cannot
/// be cut (not a number, or shorter than its drill) is refused, naming it.
fn drill(pad: &Pad, drill: &Drill) -> Result<DrillDef, FootprintResolveError> {
    let Some(length) = drill.slot_length else {
        return Ok(DrillDef {
            diameter: drill.diameter,
            shape: String::new(),
            slot: None,
        });
    };
    let slot = DrillSlot {
        length,
        rotation: pad.hole_rotation_deg.unwrap_or(0.0),
    };
    if let Some(fault) = slot.fault(drill.diameter) {
        return Err(unconvertible(
            fault.field(),
            format!("pad {}: {length} x {}", pad.number, drill.diameter),
        ));
    }
    Ok(DrillDef {
        diameter: drill.diameter,
        shape: "oval".to_string(),
        slot: Some(slot),
    })
}

/// Every board layer the library tokens name, each once, in the order first
/// named.
fn board_layers(layers: &[LayerId]) -> Result<Vec<String>, FootprintResolveError> {
    let mut out: Vec<PcbLayer> = Vec::new();
    for token in layers {
        for layer in pcb_layers(token.as_str())? {
            if !out.contains(&layer) {
                out.push(layer);
            }
        }
    }
    Ok(out.into_iter().map(pcb_layer_token).collect())
}

/// The board layers one library pad layer token names, by the table a board
/// footprint is resolved with (#3994); empty for a token it does not know.
pub fn layer_token_board_layers(token: &str) -> Vec<PcbLayer> {
    pcb_layers(token).unwrap_or_default()
}

/// The board layers one library layer token names. A board token
/// (`TopCopper`) reads as itself; the library editor's tokens (`F.Cu`,
/// `*.Mask`, `In2.Cu`) and the named tokens the stock library uses
/// (`Top Layer`, `Top Solder`, `Top Paste`, ...) by the fixed table below;
/// anything else is refused.
fn pcb_layers(token: &str) -> Result<Vec<PcbLayer>, FootprintResolveError> {
    use TechnicalLayer as T;
    if let Some(layer) = parse_pcb_layer(token) {
        return Ok(vec![layer]);
    }
    let copper = |c: CopperLayer| PcbLayer::Copper(c);
    let both = |top: T, bottom: T| vec![PcbLayer::Technical(top), PcbLayer::Technical(bottom)];
    let one = |t: T| vec![PcbLayer::Technical(t)];
    Ok(match token {
        "F.Cu" => vec![copper(CopperLayer::Top)],
        "B.Cu" => vec![copper(CopperLayer::Bottom)],
        "*.Cu" => vec![copper(CopperLayer::Top), copper(CopperLayer::Bottom)],
        "F.Mask" => one(T::SolderMaskTop),
        "B.Mask" => one(T::SolderMaskBottom),
        "*.Mask" => both(T::SolderMaskTop, T::SolderMaskBottom),
        "F.Paste" => one(T::PasteTop),
        "B.Paste" => one(T::PasteBottom),
        "*.Paste" => both(T::PasteTop, T::PasteBottom),
        "F.SilkS" => one(T::SilkscreenTop),
        "B.SilkS" => one(T::SilkscreenBottom),
        "F.Fab" => one(T::FabTop),
        "B.Fab" => one(T::FabBottom),
        "F.CrtYd" => one(T::CourtyardTop),
        "B.CrtYd" => one(T::CourtyardBottom),
        "F.Adhes" => one(T::AdhesiveTop),
        "B.Adhes" => one(T::AdhesiveBottom),
        "Edge.Cuts" => one(T::EdgeCuts),
        // Named tokens the stock library is written with (#1312).
        "Top Layer" => vec![copper(CopperLayer::Top)],
        "Bottom Layer" => vec![copper(CopperLayer::Bottom)],
        "Multi-Layer" => vec![copper(CopperLayer::Top), copper(CopperLayer::Bottom)],
        "Top Solder" => one(T::SolderMaskTop),
        "Bottom Solder" => one(T::SolderMaskBottom),
        "Top Paste" => one(T::PasteTop),
        "Bottom Paste" => one(T::PasteBottom),
        "Top Overlay" => one(T::SilkscreenTop),
        "Bottom Overlay" => one(T::SilkscreenBottom),
        _ => match inner_copper(token) {
            Some(inner) => vec![copper(CopperLayer::Inner(inner))],
            None => return Err(unconvertible("footprint layer", token)),
        },
    })
}

/// `In<n>.Cu`, `n` written without sign or leading zero.
fn inner_copper(token: &str) -> Option<InnerCopper> {
    let digits = token.strip_prefix("In")?.strip_suffix(".Cu")?;
    if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    InnerCopper::new(digits.parse().ok()?)
}

fn graphic(kind: &str, layer: PcbLayer, width: f64) -> pcb::FpGraphic {
    pcb::FpGraphic {
        graphic_type: kind.to_string(),
        layer: pcb_layer_token(layer),
        width,
        start: None,
        end: None,
        center: None,
        mid: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        position: None,
        rotation: 0.0,
        fill: String::new(),
        text_style: Default::default(),
    }
}

fn board_graphic(
    source: &FpGraphic,
    layer: PcbLayer,
) -> Result<pcb::FpGraphic, FootprintResolveError> {
    let width = source.stroke_width;
    let mut out = match &source.kind {
        FpGraphicKind::Line { from, to } => pcb::FpGraphic {
            start: Some(point(*from)),
            end: Some(point(*to)),
            ..graphic("line", layer, width)
        },
        FpGraphicKind::Rectangle { from, to } => pcb::FpGraphic {
            start: Some(point(*from)),
            end: Some(point(*to)),
            ..graphic("rect", layer, width)
        },
        FpGraphicKind::Circle { center, radius } => pcb::FpGraphic {
            center: Some(point(*center)),
            radius: *radius,
            ..graphic("circle", layer, width)
        },
        FpGraphicKind::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        } => arc(*center, *radius, *start_deg, *end_deg, layer, width),
        FpGraphicKind::Text {
            position,
            content,
            size,
            frame,
        } => {
            if let Some((w, h)) = frame {
                return Err(unconvertible("framed footprint text", format!("{w} x {h}")));
            }
            pcb::FpGraphic {
                position: Some(point(*position)),
                text: content.clone(),
                font_size: *size,
                ..graphic("text", layer, width)
            }
        }
        FpGraphicKind::Polygon { vertices } => pcb::FpGraphic {
            points: vertices.iter().copied().map(point).collect(),
            ..graphic("poly", layer, width)
        },
    };
    if source.filled {
        out.fill = "solid".to_string();
    }
    Ok(out)
}

/// The arc's start, middle and end points, so the board keeps its sweep
/// direction (increasing angle, see `FpGraphicKind::Arc`).
fn arc(
    center: [f64; 2],
    radius: f64,
    start_deg: f64,
    end_deg: f64,
    layer: PcbLayer,
    width: f64,
) -> pcb::FpGraphic {
    let at = |deg: f64| {
        let (sin, cos) = deg.to_radians().sin_cos();
        Point {
            x: center[0] + radius * cos,
            y: center[1] + radius * sin,
        }
    };
    let sweep = FpGraphicKind::arc_sweep_deg(start_deg, end_deg);
    pcb::FpGraphic {
        center: Some(point(center)),
        radius,
        start: Some(at(start_deg)),
        mid: Some(at(start_deg + sweep / 2.0)),
        end: Some(at(start_deg + sweep)),
        ..graphic("arc", layer, width)
    }
}

/// The courtyard outline, stroked at the footprint's courtyard line width.
fn courtyard(points: &[[f64; 2]], width: f64) -> pcb::FpGraphic {
    pcb::FpGraphic {
        points: points.iter().copied().map(point).collect(),
        ..graphic(
            "poly",
            PcbLayer::Technical(TechnicalLayer::CourtyardTop),
            width,
        )
    }
}

fn text_property(key: &str, layer: TechnicalLayer) -> PcbProperty {
    PcbProperty {
        key: key.to_string(),
        value: String::new(),
        position: None,
        rotation: 0.0,
        layer: Some(pcb_layer_token(PcbLayer::Technical(layer))),
        font_size: None,
        hidden: false,
        justify: Default::default(),
        face: Default::default(),
        drawn_glyphs: None,
    }
}

#[path = "board_footprint_margins.rs"]
mod margins;

#[cfg(test)]
#[path = "board_footprint_margin_tests.rs"]
mod margin_tests;
#[cfg(test)]
#[path = "board_footprint_slot_tests.rs"]
mod slot_tests;
#[cfg(test)]
#[path = "board_footprint_tests.rs"]
mod tests;
