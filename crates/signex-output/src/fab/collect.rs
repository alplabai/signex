//! The board as Gerber images: every item on the image of its layer, in a
//! fixed order (zone fills, footprints, tracks, vias, board graphics, texts,
//! extra strokes, the profile, the pockets, then the V-score lines), so one board gives
//! the same bytes.

use std::collections::BTreeMap;

use pcb_geom::{
    GeomError, Placement, PointNm, Polygon, Side, layer_bit, layer_mask, mm_to_nm, normalised,
    pad_layers, pad_removed_layers, pad_shape, pad_world_center, pad_world_rotation_deg,
    via_layers, via_removed_layers,
};
use signex_types::pcb::{Footprint, Pad, PadShape, PadType, PcbBoard, Point, Segment, Via};
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::pcb_pad_mask::MaskKind;

use super::draw::{Drawing, Drawn, Pen, draw};
use super::end_caps::capped_marks;
use super::frame::{FabFrame, fab_angle_udeg, is_quarter_turn, swaps_axes};
use super::layers::{CopperStack, FabLayer, Face};
use super::marks::{ApertureShape, Attributes, Function, Mark, PadKey, Step, doubled_area};
use super::net_names::NetNames;
use super::notes::{DrawnCopperItem, Tally};
use super::{FabExtras, FabStroke};

/// The pen the board profile is drawn with: 0.1 mm.
pub(crate) const PROFILE_WIDTH_NM: i64 = 100_000;

/// Every image's marks, ordered by image.
pub(crate) type Images = BTreeMap<FabLayer, Vec<Mark>>;

pub(crate) fn collect(
    board: &PcbBoard,
    extras: &FabExtras,
    stack: &CopperStack,
    tally: &mut Tally,
) -> Images {
    let mut images = Images::new();
    let frame = FabFrame::of(board);
    let names = NetNames::first_entry(board);
    zone_fills(&mut images, extras, frame, tally);
    for (index, footprint) in board.footprints.iter().enumerate() {
        footprint_marks(
            &mut images,
            (board, &names),
            footprint,
            Some(index),
            stack,
            frame,
            tally,
        );
    }
    // Free pads (#2373) are marked as pads of the board's own frame.
    if !board.free.pads.is_empty() {
        let free = Footprint {
            pads: board.free.pads.clone(),
            ..signex_types::pcb_free::free_pad_frame()
        };
        footprint_marks(
            &mut images,
            (board, &names),
            &free,
            None,
            stack,
            frame,
            tally,
        );
    }
    tracks(&mut images, board, &names, frame, tally);
    arcs(&mut images, board, &names, frame, tally);
    vias(&mut images, board, &names, stack, frame, tally);
    board_graphics(&mut images, board, frame, tally);
    super::text::texts(&mut images, (board, &names), frame, tally);
    extra_strokes(&mut images, extras, frame, tally);
    profile(&mut images, board, frame, tally);
    super::pockets::pockets(&mut images, board, frame, tally);
    v_scores(&mut images, board, frame, tally);
    images
}

/// The copper layers items are drawn on, for the stack.
pub(crate) fn used_copper(board: &PcbBoard, extras: &FabExtras) -> Vec<CopperLayer> {
    let tokens = board
        .segments
        .iter()
        .map(|s| s.layer.as_str())
        .chain(
            board
                .vias
                .iter()
                .flat_map(|v| v.layers.iter().map(String::as_str)),
        )
        .chain(board.footprints.iter().flat_map(|f| {
            f.pads
                .iter()
                .flat_map(|p| p.layers.iter().map(String::as_str))
        }))
        .chain(board.graphics.iter().map(|g| g.layer.as_str()))
        // A footprint's copper drawings (#2912) are copper too.
        .chain(
            board
                .footprints
                .iter()
                .flat_map(|f| f.graphics.iter().map(|g| g.layer.as_str())),
        )
        .chain(board.free.arcs.iter().map(|a| a.layer.as_str()))
        .chain(
            board
                .free
                .pads
                .iter()
                .flat_map(|p| p.layers.iter().map(String::as_str)),
        );
    let named = tokens
        .filter_map(signex_types::format::parse_pcb_layer)
        .filter_map(PcbLayer::copper);
    let extra = extras
        .zone_fills
        .iter()
        .map(|f| f.layer)
        .chain(extras.strokes.iter().map(|s| s.layer))
        .filter_map(PcbLayer::copper);
    named
        .chain(extra)
        .chain(uncomputed_copper(board, extras))
        .collect()
}

/// The layers of copper that could not be computed (#4232): a pour whose
/// fill failed (#4012) and a solid zone the geometry cannot hold (#4211).
/// Their copper is in no image, but the layer is still in the board, so it
/// counts toward the stack: a set that is still written (drill files, a
/// Gerber set without the layer) numbers the layers as the board has them.
fn uncomputed_copper<'a>(
    board: &'a PcbBoard,
    extras: &'a FabExtras,
) -> impl Iterator<Item = CopperLayer> + 'a {
    let failed_pours = extras.failed_fills.iter().filter_map(|failed| {
        let zone = board.zones.iter().find(|z| z.uuid == failed.zone)?;
        zone.pcb_layer()?.copper()
    });
    let failed_zones = extras.failed_zones.iter().map(|failed| failed.copper);
    failed_pours.chain(failed_zones)
}

pub(super) fn push(images: &mut Images, layer: FabLayer, mark: Mark) {
    images.entry(layer).or_default().push(mark);
}

fn copper_layers(stack: &CopperStack, mask: u32) -> impl Iterator<Item = CopperLayer> + '_ {
    stack
        .layers()
        .iter()
        .copied()
        .filter(move |l| mask & (1 << layer_bit(*l)) != 0)
}

/// Zone fills, largest outline first: each region's holes are cleared
/// right after it, and a fill inside another's hole is smaller, so it is
/// drawn after the clear and survives it. The regions of one net on one
/// layer are merged first: a hole of one that another covers is copper,
/// and clearing it would erase that copper. A lone region, and each region
/// of no net on its own, is normalised as well (#4155): a self-crossing
/// outline is written as the outline of all it encloses, the copper the
/// design rule check sees, and a region that encloses nothing is not
/// written. Regions of no net are never merged with each other.
fn zone_fills(images: &mut Images, extras: &FabExtras, frame: FabFrame, tally: &mut Tally) {
    let mut by_net: BTreeMap<(FabLayer, String), Vec<Polygon>> = BTreeMap::new();
    let mut regions = Vec::new();
    for (layer, net, polygon) in zone_polygons(extras, frame, tally) {
        if net.is_empty() {
            let pieces = normalised(vec![polygon]);
            regions.extend(pieces.into_iter().map(|p| (layer, None, p)));
        } else {
            by_net.entry((layer, net)).or_default().push(polygon);
        }
    }
    for ((layer, net), polygons) in by_net {
        let merged = normalised(polygons);
        regions.extend(merged.into_iter().map(|p| (layer, Some(net.clone()), p)));
    }
    regions.sort_by_key(|(_, _, p)| std::cmp::Reverse(doubled_area(&p.outer).abs()));
    for (layer, net, polygon) in regions {
        push(
            images,
            layer,
            Mark::Region {
                outline: polygon.outer,
                holes: polygon.holes,
                attributes: Attributes::net(net),
            },
        );
    }
}

/// Each zone fill of `extras` in the fab frame, with its layer and net
/// name; one that does not convert is tallied as skipped.
fn zone_polygons(
    extras: &FabExtras,
    frame: FabFrame,
    tally: &mut Tally,
) -> Vec<(FabLayer, String, Polygon)> {
    let mut regions = Vec::new();
    for fill in &extras.zone_fills {
        let Some(layer) = FabLayer::of(fill.layer) else {
            continue;
        };
        let ring = |points: &[Point]| -> Result<Vec<PointNm>, GeomError> {
            points
                .iter()
                .map(|p| frame.of_mm(*p, "zone fill"))
                .collect()
        };
        let built = ring(fill.outline.as_slice()).and_then(|outline| {
            let holes = fill
                .holes
                .iter()
                .map(|h| ring(h.as_slice()))
                .collect::<Result<Vec<_>, _>>()?;
            Ok((outline, holes))
        });
        match built {
            Ok((outline, holes)) if outline.len() >= 3 => {
                let holes = holes.into_iter().filter(|h| h.len() >= 3).collect();
                let polygon = Polygon::new(outline, holes);
                regions.push((layer, fill.net_name.clone(), polygon));
            }
            _ => tally.skipped += 1,
        }
    }
    regions
}

/// A footprint's pads and drawings; `index` is its place in the board's
/// footprints, `None` for the free pads' frame.
fn footprint_marks(
    images: &mut Images,
    (board, names): (&PcbBoard, &NetNames),
    footprint: &Footprint,
    index: Option<usize>,
    stack: &CopperStack,
    frame: FabFrame,
    tally: &mut Tally,
) {
    for (pad_index, pad) in footprint.pads.iter().enumerate() {
        let key = index.map(|index| (index, pad_index));
        let net = names.pad_net(pad);
        if pad_marks(images, board, footprint, (pad, key, net), stack, frame).is_err() {
            tally.skipped += 1;
        }
    }
    let Ok(placement) = Placement::of_footprint(footprint) else {
        tally.skipped += footprint.graphics.len();
        return;
    };
    let to_fab = |p: Point| -> Result<PointNm, GeomError> {
        Ok(frame.point(placement.to_world(PointNm::from_mm(p, "graphic")?)))
    };
    // A drawing on copper is conductor of the net of the own pad it touches
    // (#2912), as the design rule check reads it; one that gives no copper
    // is left out whole. `fab::text` writes the texts.
    let copper = pcb_geom::footprint_copper_drawings(footprint);
    for (at, graphic) in footprint.graphics.iter().enumerate() {
        let Some(layer) = FabLayer::of_token(&graphic.layer) else {
            continue;
        };
        let net = match layer {
            FabLayer::Copper(on) if graphic.graphic_type != "text" => {
                match copper.iter().find(|drawing| drawing.index == at) {
                    Some(drawing) => names.get(drawing.net),
                    None => {
                        tally.skip_footprint_copper((footprint, at), (on, &board.copper_order()));
                        continue;
                    }
                }
            }
            _ => None,
        };
        let pen = Pen {
            to_fab: &to_fab,
            arc_ccw_without_mid: placement.side == Side::Bottom,
            function: board_drawing_function(layer),
            width_override: (layer == FabLayer::Profile).then_some(PROFILE_WIDTH_NM),
        };
        let drawn = draw(&Drawing::from(graphic), &pen).map(|drawn| on_net(drawn, net));
        place_drawing(images, layer, drawn, tally);
    }
}

/// `drawn` with every mark on the net `net` (#2912).
fn on_net(drawn: Drawn, net: Option<String>) -> Drawn {
    match drawn {
        Drawn::Marks(mut marks) => {
            for mark in &mut marks {
                let (Mark::Flash { attributes, .. }
                | Mark::Stroke { attributes, .. }
                | Mark::Region { attributes, .. }) = mark;
                attributes.net.clone_from(&net);
            }
            Drawn::Marks(marks)
        }
        other => other,
    }
}

fn place_drawing(
    images: &mut Images,
    layer: FabLayer,
    drawn: Result<Drawn, GeomError>,
    tally: &mut Tally,
) {
    match drawn {
        Ok(Drawn::Marks(marks)) => marks.into_iter().for_each(|m| push(images, layer, m)),
        // `fab::text` writes it.
        Ok(Drawn::Text) => {}
        Ok(Drawn::Skipped) | Err(_) => tally.skipped += 1,
    }
}

pub(super) fn graphic_function(layer: FabLayer) -> Function {
    match layer {
        FabLayer::Profile => Function::Profile,
        FabLayer::Copper(_) => Function::NonConductor,
        _ => Function::Graphic,
    }
}

/// What a board drawing or string (#2883), or a footprint's own drawing
/// (#2912), marks on `layer`: conductor on copper, as the design rule check
/// reads it; else a drawing.
pub(super) fn board_drawing_function(layer: FabLayer) -> Function {
    match layer {
        FabLayer::Copper(_) => Function::Conductor,
        _ => graphic_function(layer),
    }
}

fn pad_function(pad: &Pad) -> Function {
    match pad.pad_type {
        PadType::Smd => Function::SmdPad,
        PadType::Thru => Function::ComponentPad,
        PadType::Connect => Function::ConnectorPad,
        PadType::NpThru => Function::NonPlatedPad,
    }
}

/// The copper layers a pad is flashed on. A non-plated pad has copper only
/// on the layers it lists. A layer whose ring was removed (#3499) has no
/// flash: the plated barrel there is made by the drill and plating, and a
/// drill-sized flash would read as a pad with no annular ring.
fn pad_copper(footprint: &Footprint, pad: &Pad) -> u32 {
    let reach = match pad.pad_type {
        PadType::NpThru => layer_mask(pad.layers.iter().map(String::as_str)),
        _ => pad_layers(footprint, pad),
    };
    reach & !pad_removed_layers(footprint, pad)
}

/// The mask openings and paste of a pad: the mask and paste layers it
/// lists, or, when it lists none, its type's default (a surface pad opens
/// the mask and takes paste on its footprint's side, a connector pad only
/// opens the mask, a hole opens the mask on both faces).
pub(crate) fn pad_openings(footprint: &Footprint, pad: &Pad) -> Vec<FabLayer> {
    let listed: Vec<FabLayer> = pad
        .layers
        .iter()
        .filter_map(|t| FabLayer::of_token(t))
        .filter(|l| matches!(l, FabLayer::Mask(_) | FabLayer::Paste(_)))
        .collect();
    if !listed.is_empty() {
        return listed;
    }
    let side = match Side::of_layer(&footprint.layer) {
        Side::Top => Face::Top,
        Side::Bottom => Face::Bottom,
    };
    match pad.pad_type {
        PadType::Smd => vec![FabLayer::Mask(side), FabLayer::Paste(side)],
        PadType::Connect => vec![FabLayer::Mask(side)],
        PadType::Thru | PadType::NpThru => {
            vec![FabLayer::Mask(Face::Top), FabLayer::Mask(Face::Bottom)]
        }
    }
}

/// The mask and paste openings `pad` makes, each a pad to flash at its size
/// on its face: on the layers of [`pad_openings`], what
/// [`pcb_geom::pad_openings_on`] opens there (#3228, #4311), so a custom
/// pad whose outline shrinks apart opens each piece. A face its expansion
/// closes has none. The images draw these, and the test netlist marks a
/// pad uncovered on a face only when one is there (#4298).
pub(crate) fn pad_mask_openings(
    board: &PcbBoard,
    footprint: &Footprint,
    pad: &Pad,
) -> Vec<(FabLayer, Pad)> {
    pad_openings(footprint, pad)
        .into_iter()
        .flat_map(|layer| {
            let kind = match layer {
                FabLayer::Paste(_) => MaskKind::Paste,
                _ => MaskKind::Solder,
            };
            pcb_geom::pad_openings_on(board, pad, kind, face_copper(layer))
                .into_iter()
                .map(move |opening| (layer, opening))
        })
        .collect()
}

/// A pad's aperture at `size` (its size on the layer flashed, #2401) and
/// its centre in the fabrication frame.
pub(crate) fn pad_aperture(
    frame: FabFrame,
    footprint: &Footprint,
    pad: &Pad,
    size: Point,
) -> Result<(ApertureShape, PointNm), GeomError> {
    let at = frame.point(pad_world_center(footprint, pad)?);
    let udeg = fab_angle_udeg(pad_world_rotation_deg(footprint, pad)?);
    let w = mm_to_nm(size.x, "pad.size")?.abs();
    let h = mm_to_nm(size.y, "pad.size")?.abs();
    let upright = |w: i64, h: i64| if swaps_axes(udeg) { (h, w) } else { (w, h) };
    let shape = match pad.shape {
        PadShape::Circle => ApertureShape::Circle { diameter: w.min(h) },
        PadShape::Oval if w == h => ApertureShape::Circle { diameter: w },
        PadShape::Oval if is_quarter_turn(udeg) => {
            let (w, h) = upright(w, h);
            ApertureShape::Obround { w, h }
        }
        PadShape::Oval => ApertureShape::TurnedObround { w, h, udeg },
        PadShape::RoundRect if round_radius(pad, w, h) > 0 => ApertureShape::RoundRect {
            w,
            h,
            r: round_radius(pad, w, h),
            udeg,
        },
        PadShape::Rect | PadShape::RoundRect if is_quarter_turn(udeg) => {
            let (w, h) = upright(w, h);
            ApertureShape::Rect { w, h }
        }
        PadShape::Rect | PadShape::RoundRect => ApertureShape::TurnedRect { w, h, udeg },
        // The outline `pad_shape` places, about the flash point (#2242).
        PadShape::Trapezoid | PadShape::Custom => {
            let sized = Pad {
                size,
                ..pad.clone()
            };
            let corners = pad_shape(footprint, &sized)?
                .outline(0)
                .into_iter()
                .map(|p| frame.point(p).minus(at))
                .collect();
            ApertureShape::Outline { corners }
        }
    };
    Ok((shape, at))
}

/// The outer copper layer under a mask or paste opening: the one whose pad
/// size the opening follows.
fn face_copper(layer: FabLayer) -> CopperLayer {
    match layer {
        FabLayer::Mask(Face::Bottom) | FabLayer::Paste(Face::Bottom) => CopperLayer::Bottom,
        _ => CopperLayer::Top,
    }
}

/// A round-rect pad's corner radius in nm, as `pcb_geom::pad_shape` reads it.
fn round_radius(pad: &Pad, w: i64, h: i64) -> i64 {
    let short = w.min(h);
    ((pad.roundrect_ratio * short as f64).round() as i64).clamp(0, short / 2)
}

/// A pad's copper flashes and mask and paste openings; `key` names the
/// pad on its copper flashes, `net` is its net.
fn pad_marks(
    images: &mut Images,
    board: &PcbBoard,
    footprint: &Footprint,
    (pad, key, net): (&Pad, Option<PadKey>, Option<String>),
    stack: &CopperStack,
    frame: FabFrame,
) -> Result<(), GeomError> {
    // Every size first, so a pad the geometry refuses is skipped whole.
    let flashes = copper_layers(stack, pad_copper(footprint, pad))
        .map(|copper| {
            Ok((
                copper,
                pad_aperture(frame, footprint, pad, pad.size_on(copper))?,
            ))
        })
        .collect::<Result<Vec<_>, GeomError>>()?;
    // Each opening is the copper grown by the pad's resolved expansion
    // (#3228, #4311); one shrunk to nothing opens nothing.
    let openings = pad_mask_openings(board, footprint, pad)
        .into_iter()
        .map(|(layer, opening)| {
            let size = opening.size_on(face_copper(layer));
            Ok((layer, pad_aperture(frame, footprint, &opening, size)?))
        })
        .collect::<Result<Vec<_>, GeomError>>()?;
    let function = pad_function(pad);
    let pin = (!footprint.reference.is_empty())
        .then(|| (footprint.reference.clone(), pad.number.clone()));
    for (copper, (shape, at)) in flashes {
        let attributes = Attributes {
            net: net.clone(),
            pin: pin.clone(),
            pad: key,
            depth: None,
        };
        push(
            images,
            FabLayer::Copper(copper),
            Mark::Flash {
                shape,
                function,
                at,
                attributes,
            },
        );
    }
    for (layer, (shape, at)) in openings {
        push(
            images,
            layer,
            Mark::Flash {
                shape,
                function: Function::PadOpening,
                at,
                attributes: Attributes::default(),
            },
        );
    }
    Ok(())
}

fn tracks(
    images: &mut Images,
    board: &PcbBoard,
    names: &NetNames,
    frame: FabFrame,
    tally: &mut Tally,
) {
    for segment in &board.segments {
        let Some(layer) = FabLayer::of_token(&segment.layer) else {
            continue;
        };
        match track_marks(names, segment, layer, frame) {
            Ok(marks) => marks.into_iter().for_each(|mark| push(images, layer, mark)),
            Err(_) => tally.skipped += 1,
        }
    }
}

/// A track's marks: one round-pen stroke, or for a Square or Flat end
/// (#2575) its rectangle.
fn track_marks(
    names: &NetNames,
    segment: &Segment,
    layer: FabLayer,
    frame: FabFrame,
) -> Result<Vec<Mark>, GeomError> {
    let start = frame.of_mm(segment.start, "track.start")?;
    let end = frame.of_mm(segment.end, "track.end")?;
    let width = mm_to_nm(segment.width, "track.width")?.abs();
    let (function, attributes) = if layer.is_copper() {
        (Function::Conductor, Attributes::net(names.get(segment.net)))
    } else {
        (graphic_function(layer), Attributes::default())
    };
    let cap = segment.attributes.end_cap;
    if !cap.is_round() {
        let points = [segment.start, segment.end];
        let to_fab = |p: Point| frame.of_mm(p, "track");
        return capped_marks(&points, width, cap, function, &attributes, &to_fab);
    }
    Ok(vec![Mark::Stroke {
        width,
        function,
        start,
        steps: vec![Step::Line(end)],
        attributes,
    }])
}

/// Free arcs (#2373) as strokes along their chords, within the error the
/// copper list reads them with: conductor of their net on copper, a
/// drawing on any other layer the images have.
fn arcs(
    images: &mut Images,
    board: &PcbBoard,
    names: &NetNames,
    frame: FabFrame,
    tally: &mut Tally,
) {
    for arc in &board.free.arcs {
        let Some(layer) = FabLayer::of_token(&arc.layer) else {
            continue;
        };
        let points = arc
            .points(pcb_geom::ARC_CHORD_ERROR_MM)
            .into_iter()
            .map(|p| frame.of_mm(p, "arc"))
            .collect::<Result<Vec<_>, _>>();
        let width = mm_to_nm(arc.width, "arc.width");
        let (Ok(points), Ok(width)) = (points, width) else {
            tally.skipped += 1;
            continue;
        };
        let Some((&start, rest)) = points.split_first() else {
            continue;
        };
        let (function, attributes) = if layer.is_copper() {
            (Function::Conductor, Attributes::net(names.get(arc.net)))
        } else {
            (graphic_function(layer), Attributes::default())
        };
        // A Square or Flat arc (#2575) is its pieces.
        if !arc.end_cap.is_round() {
            let model = arc.points(pcb_geom::ARC_CHORD_ERROR_MM);
            let to_fab = |p: Point| frame.of_mm(p, "arc");
            let cap = arc.end_cap;
            match capped_marks(&model, width.abs(), cap, function, &attributes, &to_fab) {
                Ok(marks) => marks.into_iter().for_each(|mark| push(images, layer, mark)),
                Err(_) => tally.skipped += 1,
            }
            continue;
        }
        push(
            images,
            layer,
            Mark::Stroke {
                width: width.abs(),
                function,
                start,
                steps: rest.iter().copied().map(Step::Line).collect(),
                attributes,
            },
        );
    }
}

fn vias(
    images: &mut Images,
    board: &PcbBoard,
    names: &NetNames,
    stack: &CopperStack,
    frame: FabFrame,
    tally: &mut Tally,
) {
    for via in &board.vias {
        // No flash where its ring was removed (#3499), as for a pad.
        let flashed = via_layers(via) & !via_removed_layers(via);
        let flashes = copper_layers(stack, flashed)
            .map(|copper| Ok((copper, via_flash(via, copper, frame)?)))
            .collect::<Result<Vec<_>, GeomError>>();
        let Ok(flashes) = flashes else {
            tally.skipped += 1;
            continue;
        };
        let net = names.get(via.net);
        for (copper, (at, diameter)) in flashes {
            push(
                images,
                FabLayer::Copper(copper),
                Mark::Flash {
                    shape: ApertureShape::Circle { diameter },
                    function: Function::ViaPad,
                    at,
                    attributes: Attributes::net(net.clone()),
                },
            );
        }
    }
}

/// A via's centre in the fabrication frame and its pad diameter on
/// `copper` (#2401).
fn via_flash(via: &Via, copper: CopperLayer, frame: FabFrame) -> Result<(PointNm, i64), GeomError> {
    let at = frame.of_mm(via.position, "via.position")?;
    Ok((at, mm_to_nm(via.diameter_on(copper), "via.diameter")?.abs()))
}

fn board_graphics(images: &mut Images, board: &PcbBoard, frame: FabFrame, tally: &mut Tally) {
    let board_to_fab = |p: Point| frame.of_mm(p, "graphic");
    for graphic in &board.graphics {
        let Some(layer) = FabLayer::of_token(&graphic.layer) else {
            continue;
        };
        // On copper, the item the design rule check sees no copper of
        // (#2883) is left out whole and named.
        if let FabLayer::Copper(copper) = layer
            && let Err(fault) = pcb_geom::board_graphic_copper(graphic)
        {
            let item = DrawnCopperItem::Drawing {
                id: graphic.uuid,
                kind: graphic.kind(),
            };
            tally.skip_drawn_copper(item, (copper, &board.copper_order()), fault);
            continue;
        }
        let pen = Pen {
            to_fab: &board_to_fab,
            arc_ccw_without_mid: false,
            function: board_drawing_function(layer),
            width_override: (layer == FabLayer::Profile).then_some(PROFILE_WIDTH_NM),
        };
        // A line that ends Square or Flat (#2575) is its rectangle; the
        // profile keeps its router pen.
        let cap = graphic.drawn_end_cap();
        let line = graphic.start.zip(graphic.end);
        if let (false, Some((start, end)), None) = (cap.is_round(), line, pen.width_override) {
            let drawn = mm_to_nm(graphic.width, "graphic.width").and_then(|width| {
                let (points, plain, pen_fn) = ([start, end], Attributes::default(), pen.function);
                capped_marks(&points, width.abs(), cap, pen_fn, &plain, &board_to_fab)
            });
            place_drawing(images, layer, drawn.map(Drawn::Marks), tally);
            continue;
        }
        // A text frame's box; its lines are written by `fab::text`. A board
        // drawing of kind `text` is not one the board draws, and `fab::text`
        // does not write it: it is counted as skipped, never dropped.
        let drawn = match draw(&Drawing::from(graphic), &pen) {
            Ok(Drawn::Text) => Ok(Drawn::Skipped),
            other => other,
        };
        place_drawing(images, layer, drawn, tally);
    }
}

fn extra_strokes(images: &mut Images, extras: &FabExtras, frame: FabFrame, tally: &mut Tally) {
    for stroke in &extras.strokes {
        let Some(layer) = FabLayer::of(stroke.layer) else {
            continue;
        };
        match stroke_mark(stroke, layer, frame) {
            Ok(Some(mark)) => push(images, layer, mark),
            Ok(None) | Err(_) => tally.skipped += 1,
        }
    }
}

fn stroke_mark(
    stroke: &FabStroke,
    layer: FabLayer,
    frame: FabFrame,
) -> Result<Option<Mark>, GeomError> {
    let points = stroke
        .points
        .iter()
        .map(|p| frame.of_mm(*p, "stroke"))
        .collect::<Result<Vec<_>, _>>()?;
    let width = mm_to_nm(stroke.width_mm, "stroke.width")?.abs();
    let Some((&start, rest)) = points.split_first() else {
        return Ok(None);
    };
    Ok(Some(Mark::Stroke {
        width,
        function: graphic_function(layer),
        start,
        steps: rest.iter().copied().map(Step::Line).collect(),
        attributes: Attributes::default(),
    }))
}

/// The board outline and every through cutout, the board sketch's and the
/// placed parts' (#3201), on the profile image.
fn profile(images: &mut Images, board: &PcbBoard, frame: FabFrame, tally: &mut Tally) {
    let cutouts = board.cutouts();
    let rings = std::iter::once(board.outline.as_slice()).chain(
        cutouts
            .iter()
            .filter(|c| c.through)
            .map(|c| c.boundary.as_slice()),
    );
    for ring in rings {
        let points = ring
            .iter()
            .map(|p| frame.of_mm(*p, "profile"))
            .collect::<Result<Vec<_>, _>>();
        let mark = points
            .as_ref()
            .ok()
            .filter(|p| p.len() >= 3)
            .and_then(|p| Mark::closed_path(p, PROFILE_WIDTH_NM, Function::Profile));
        match mark {
            Some(mark) => push(images, FabLayer::Profile, mark),
            None if ring.is_empty() => {}
            None => tally.skipped += 1,
        }
    }
}

/// The board sketch's V-score lines (#2410), each a straight stroke with the
/// profile's pen on the V-cut image.
fn v_scores(images: &mut Images, board: &PcbBoard, frame: FabFrame, tally: &mut Tally) {
    for score in board.sketch.iter().flat_map(|s| s.v_scores.iter()) {
        match (
            frame.of_mm(score.from, "v-score"),
            frame.of_mm(score.to, "v-score"),
        ) {
            (Ok(start), Ok(end)) => push(
                images,
                FabLayer::VScore,
                Mark::Stroke {
                    width: PROFILE_WIDTH_NM,
                    function: Function::VScore,
                    start,
                    steps: vec![Step::Line(end)],
                    attributes: Attributes::default(),
                },
            ),
            _ => tally.skipped += 1,
        }
    }
}
