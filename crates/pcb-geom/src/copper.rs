//! The copper of a board with the copper layers each item reaches: the
//! netted list the ratsnest and the design-rule check both read
//! ([`collect_copper`]), and the copper of no net ([`no_net_copper`], #2515)
//! the check and the router measure against every net but never connect.

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{
    BoardText, Footprint, PCB_DEFAULT_TEXT_SIZE_MM, Pad, PadType, PcbBoard, Via, ViaType,
};
use signex_types::pcb_free::free_pad_frame;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};

use crate::drawn_copper::{board_graphic_copper, board_text_copper, drawn_copper};
use crate::drill_slot::pad_hole_shape;
use crate::footprint_copper::footprint_drawn_copper;
use crate::free::arc_shapes;
use crate::index::{ItemRef, Rejected, track_shape, via_shape};
use crate::pick_filter::PickKind;
use crate::rect::RectNm;
use crate::shape::Shape;
use crate::transform::{Side, pad_shape, pad_world_center};
use crate::units::{GeomError, PointNm, mm_to_nm};

/// A copper item with its net (0: no net) and where it touches other
/// copper.
pub struct CopperItem {
    pub item: ItemRef,
    pub net: u32,
    /// Bit `n` set: the copper layer with [`layer_bit`] `n`.
    pub layers: u32,
    /// The item's copper; it joins any same-net copper it overlaps.
    pub shape: Shape,
    /// Set for a pad: its centre, where a ratsnest line ends.
    pub pad_center: Option<PointNm>,
}

/// Which copper a collection takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Nets {
    /// Copper of a numbered net.
    Numbered,
    /// Copper of no net.
    NoNet,
}

impl Nets {
    fn takes(self, net: u32) -> bool {
        (net != 0) == (self == Nets::Numbered)
    }
}

/// The copper of a numbered net: what the ratsnest connects. A footprint's
/// copper drawing that touches one of its own pads is copper of that pad's
/// net (#2912).
pub fn collect_copper(board: &PcbBoard) -> Vec<CopperItem> {
    board_copper(board, Nets::Numbered, &mut Vec::new())
}

/// The copper a design rule check reads: [`collect_copper`],
/// [`no_net_copper`], and each pad, free pad or via whose copper did not
/// convert, so it is listed as unchecked rather than left out unsaid.
pub struct CheckedCopper {
    pub netted: Vec<CopperItem>,
    pub no_net: Vec<CopperItem>,
    pub rejected: Vec<Rejected>,
}

/// The board's [`CheckedCopper`].
pub fn checked_copper(board: &PcbBoard) -> CheckedCopper {
    let mut rejected = Vec::new();
    let netted = board_copper(board, Nets::Numbered, &mut rejected);
    let mut no_net = board_copper(board, Nets::NoNet, &mut rejected);
    no_net.extend(drawn_copper(board));
    CheckedCopper {
        netted,
        no_net,
        rejected,
    }
}

/// The copper of no net (#2515): pads, free pads, tracks, copper arcs and
/// vias of net 0, the footprint copper drawings that touch no pad of a net
/// (#2912), then every board drawing and string on copper
/// ([`drawn_copper`]). Copper of no net never makes a connection, so the
/// ratsnest does not read this list; the design rule check measures it
/// against every net's copper and the board edge, and the router keeps
/// clear of it. An unplated pad of no net is copper only on the copper
/// layers it lists, as the Gerber flashes it.
pub fn no_net_copper(board: &PcbBoard) -> Vec<CopperItem> {
    let mut items = board_copper(board, Nets::NoNet, &mut Vec::new());
    items.extend(drawn_copper(board));
    items
}

/// The [`no_net_copper`] that may reach into `bounds` (#3498): every item
/// of no net and board drawing, and the board strings whose glyphs could
/// reach it, so the glyphs of strings far off are never laid out.
pub(crate) fn no_net_copper_near(board: &PcbBoard, bounds: &RectNm) -> Vec<CopperItem> {
    let mut items = board_copper(board, Nets::NoNet, &mut Vec::new());
    for graphic in &board.graphics {
        let layers = layer_mask(std::iter::once(graphic.layer.as_str()));
        if let (true, Ok(shapes)) = (layers != 0, board_graphic_copper(graphic)) {
            let kind = graphic.kind().map_or(PickKind::Other, PickKind::of_graphic);
            let item = ItemRef::Graphic {
                graphic: graphic.uuid,
                kind,
            };
            items.extend(no_net_pieces(item, layers, shapes));
        }
    }
    for text in &board.texts {
        let layers = layer_mask(std::iter::once(text.layer.as_str()));
        if layers == 0 || !text_may_reach(text, bounds) {
            continue;
        }
        if let Ok(shapes) = board_text_copper(text) {
            items.extend(no_net_pieces(ItemRef::Text(text.uuid), layers, shapes));
        }
    }
    // Designators and comments on copper (#4383), as `drawn_copper` lists
    // them; one that could not reach `bounds` is not laid out.
    for footprint in &board.footprints {
        let near = crate::drawn_copper::footprint_text_copper_items(footprint, Some(bounds));
        for (item, layers, shapes) in near {
            items.extend(no_net_pieces(item, layers, shapes));
        }
    }
    items.retain(|item| item.shape.aabb().intersects(bounds));
    items
}

fn no_net_pieces(item: ItemRef, layers: u32, shapes: Vec<Shape>) -> Vec<CopperItem> {
    let piece = |shape| CopperItem {
        item,
        net: 0,
        layers,
        shape,
        pad_center: None,
    };
    shapes.into_iter().map(piece).collect()
}

/// Whether a board string's glyphs could reach `bounds`: a box round its
/// position as wide every way as its characters set end to end, generous
/// for any rotation and justification.
fn text_may_reach(text: &BoardText, bounds: &RectNm) -> bool {
    let Ok(at) = PointNm::from_mm(text.position, "text.position") else {
        return true;
    };
    let size = text.font_size.abs();
    ink_may_reach(at, (&text.text, size), (text.glyphs(), &text.face), bounds)
}

/// Whether a text anchored `at`, of `content` set `size_mm` high, with its
/// drawn glyphs and face, could reach `bounds`: the box of
/// [`text_may_reach`], for a board string and a footprint text alike.
pub(crate) fn ink_may_reach(
    at: PointNm,
    (content, size_mm): (&str, f64),
    (glyphs, face): (
        Option<&signex_types::pcb_text_face::DrawnGlyphs>,
        &signex_types::pcb_text_face::BoardTextFace,
    ),
    bounds: &RectNm,
) -> bool {
    let size = size_mm.abs().max(PCB_DEFAULT_TEXT_SIZE_MM);
    let chars = content.chars().count() as f64 + 2.0;
    // TrueType glyphs know their own width, which a wide face may set past
    // the stroke estimate; an inverted box reaches its margin further
    // (#4383).
    let stroked = size * chars * 2.0;
    let width = glyphs.map_or(stroked, |glyphs| {
        stroked.max((glyphs.width_mm.abs() + size * 2.0) * 2.0)
    });
    let margin = if face.inverted {
        face.inverted_margin_mm(size)
    } else {
        0.0
    };
    let Ok(reach) = mm_to_nm(width + margin, "text.reach") else {
        return true;
    };
    RectNm::around(at, reach, reach).intersects(bounds)
}

/// The copper layers a pad of the `nets` collection reaches: for no net,
/// an unplated pad only on the copper layers it lists.
fn pad_reach(footprint: &Footprint, pad: &Pad, nets: Nets) -> u32 {
    match (nets, pad.pad_type) {
        (Nets::NoNet, PadType::NpThru) => layer_mask(pad.layers.iter().map(String::as_str)),
        _ => pad_layers(footprint, pad),
    }
}

/// The `nets` collection of the board's copper; a pad or via whose copper
/// does not convert goes to `rejected`.
fn board_copper(board: &PcbBoard, nets: Nets, rejected: &mut Vec<Rejected>) -> Vec<CopperItem> {
    let mut nodes = Vec::new();
    for footprint in &board.footprints {
        for pad in &footprint.pads {
            let net = pad.net_number();
            let layers = pad_reach(footprint, pad, nets);
            if !nets.takes(net) || layers == 0 {
                continue;
            }
            let item = ItemRef::Pad {
                footprint: footprint.uuid,
                pad: pad.uuid,
            };
            match pad_copper(footprint, pad) {
                Ok((center, pieces)) => {
                    push_pieces(&mut nodes, (item, net, layers), pieces, Some(center));
                }
                Err(error) => rejected.push(Rejected { item, error }),
            }
        }
    }
    // A footprint's own drawings on copper (#2912), each of the net of the
    // first of its pads it touches.
    nodes.extend(
        footprint_drawn_copper(board)
            .into_iter()
            .filter(|drawn| nets.takes(drawn.net)),
    );
    for segment in &board.segments {
        let layers = layer_mask(std::iter::once(segment.layer.as_str()));
        if !nets.takes(segment.net) || layers == 0 {
            continue;
        }
        if let Ok(shape) = track_shape(segment) {
            nodes.push(CopperItem {
                item: ItemRef::Track(segment.uuid),
                net: segment.net,
                layers,
                shape,
                pad_center: None,
            });
        }
    }
    free_copper(board, nets, &mut nodes, rejected);
    for via in &board.vias {
        let layers = via_layers(via);
        if !nets.takes(via.net) || layers == 0 {
            continue;
        }
        let item = ItemRef::Via(via.uuid);
        match via_pieces(via) {
            Ok(pieces) => push_pieces(&mut nodes, (item, via.net, layers), pieces, None),
            Err(error) => rejected.push(Rejected { item, error }),
        }
    }
    nodes
}

/// A pad's centre and its copper pieces ([`pad_pieces`]).
fn pad_copper(footprint: &Footprint, pad: &Pad) -> Result<(PointNm, Vec<(u32, Shape)>), GeomError> {
    Ok((
        pad_world_center(footprint, pad)?,
        pad_pieces(footprint, pad)?,
    ))
}

/// One [`CopperItem`] per piece of a pad's or via's copper ([`pad_pieces`]
/// / [`via_pieces`]) on the layers it reaches, so a per-layer size and a
/// removed ring's bare barrel (#3499) are what is checked and connected.
/// The pieces share the item's identity; the first alone holds
/// `pad_center`, so a pad ends ratsnest lines once.
fn push_pieces(
    nodes: &mut Vec<CopperItem>,
    (item, net, layers): (ItemRef, u32, u32),
    pieces: Vec<(u32, Shape)>,
    pad_center: Option<PointNm>,
) {
    let mut center = pad_center;
    for (mask, shape) in pieces {
        let on = mask & layers;
        if on == 0 {
            continue;
        }
        nodes.push(CopperItem {
            item,
            net,
            layers: on,
            shape,
            pad_center: center.take(),
        });
    }
}

/// The free pads and copper arcs (#2373) of the `nets` collection. A free
/// pad is a pad in the board's frame, ending ratsnest lines like a
/// footprint pad; an arc is one item per chord, all with its identity. A
/// free pad whose copper does not convert goes to `rejected`.
fn free_copper(
    board: &PcbBoard,
    nets: Nets,
    nodes: &mut Vec<CopperItem>,
    rejected: &mut Vec<Rejected>,
) {
    let frame = free_pad_frame();
    for pad in &board.free.pads {
        let net = pad.net_number();
        let layers = pad_reach(&frame, pad, nets);
        if !nets.takes(net) || layers == 0 {
            continue;
        }
        let item = ItemRef::FreePad(pad.uuid);
        match pad_copper(&frame, pad) {
            Ok((center, pieces)) => push_pieces(nodes, (item, net, layers), pieces, Some(center)),
            Err(error) => rejected.push(Rejected { item, error }),
        }
    }
    for arc in &board.free.arcs {
        let layers = layer_mask(std::iter::once(arc.layer.as_str()));
        if !nets.takes(arc.net) || layers == 0 {
            continue;
        }
        for shape in arc_shapes(arc).unwrap_or_default() {
            nodes.push(CopperItem {
                item: ItemRef::Arc(arc.uuid),
                net: arc.net,
                layers,
                shape,
                pad_center: None,
            });
        }
    }
}

/// A through via reaches every copper layer; a blind or micro via the span
/// between the outermost layers it names.
pub fn via_layers(via: &Via) -> u32 {
    match via.via_type {
        ViaType::Through => u32::MAX,
        ViaType::Blind | ViaType::Micro => span_mask(via.layers.iter().map(String::as_str)),
    }
}

/// The copper a via has: its [`via_pieces_full`], and on a layer whose
/// ring Remove Unused Pad Shapes took off (#3499) only the plated barrel,
/// a disc of the drill's size, so a pour or a clearance check still keeps
/// clear of the hole there.
pub fn via_pieces(via: &Via) -> Result<Vec<(u32, Shape)>, GeomError> {
    let removed = via_removed_layers(via);
    let pieces = via_pieces_full(via)?;
    if removed == 0 {
        return Ok(pieces);
    }
    let center = PointNm::from_mm(via.position, "via.position")?;
    let radius = (mm_to_nm(via.drill, "via.drill")? / 2).abs();
    let barrel = (radius > 0).then_some(Shape::Disc { center, radius });
    Ok(with_barrel(pieces, removed, barrel))
}

/// A via's copper per group of the layers it reaches that share one
/// diameter (#2401), every ring included: one piece, its [`via_shape`], for
/// a via without per-layer sizes. The layers are a [`layer_bit`] mask.
/// Whether a removed ring is still used reads these (#3499).
pub fn via_pieces_full(via: &Via) -> Result<Vec<(u32, Shape)>, GeomError> {
    let layers = via_layers(via);
    if via.layer_sizes.is_none() {
        return Ok(vec![(layers, via_shape(via)?)]);
    }
    let center = PointNm::from_mm(via.position, "via.position")?;
    let mut pieces: Vec<(u32, Shape)> = Vec::new();
    for layer in copper_layers(layers) {
        let radius = (mm_to_nm(via.diameter_on(layer), "via.diameter")? / 2).abs();
        let bit = 1 << layer_bit(layer);
        match pieces
            .iter_mut()
            .find(|(_, shape)| matches!(shape, Shape::Disc { radius: r, .. } if *r == radius))
        {
            Some((mask, _)) => *mask |= bit,
            None => pieces.push((bit, Shape::Disc { center, radius })),
        }
    }
    Ok(pieces)
}

/// The copper a pad has: its [`pad_pieces_full`], and on a layer whose
/// ring Remove Unused Pad Shapes took off (#3499) only the plated barrel:
/// the hole its drill cuts ([`pad_hole_shape`]: an exact slot, an older
/// oval drill's slot, or a disc of the drill).
pub fn pad_pieces(footprint: &Footprint, pad: &Pad) -> Result<Vec<(u32, Shape)>, GeomError> {
    let removed = pad_removed_layers(footprint, pad);
    let pieces = pad_pieces_full(footprint, pad)?;
    if removed == 0 {
        return Ok(pieces);
    }
    let barrel = pad_hole_shape(footprint, pad)?;
    Ok(with_barrel(pieces, removed, barrel))
}

/// The [`layer_bit`] mask of the layers whose ring Remove Unused Pad
/// Shapes took off `via` (#3499). A stale token (outside the span) takes
/// no effect.
pub fn via_removed_layers(via: &Via) -> u32 {
    bits(via.effective_rings()) & via_layers(via)
}

/// [`via_removed_layers`] for a pad of `footprint`: a stale token, or any
/// token on a surface or unplated pad, takes no effect.
pub fn pad_removed_layers(footprint: &Footprint, pad: &Pad) -> u32 {
    bits(pad.effective_rings()) & pad_layers(footprint, pad)
}

/// The [`layer_bit`] mask of `layers`.
fn bits(layers: Vec<CopperLayer>) -> u32 {
    layers
        .into_iter()
        .fold(0, |mask, layer| mask | 1 << layer_bit(layer))
}

/// `pieces` with the layers of the [`layer_bit`] mask `removed` taken off
/// each, a piece left on no layer dropped, and `barrel` on those layers.
fn with_barrel(
    pieces: Vec<(u32, Shape)>,
    removed: u32,
    barrel: Option<Shape>,
) -> Vec<(u32, Shape)> {
    let mut kept: Vec<(u32, Shape)> = pieces
        .into_iter()
        .filter_map(|(mask, shape)| {
            let kept = mask & !removed;
            (kept != 0).then_some((kept, shape))
        })
        .collect();
    kept.extend(barrel.map(|shape| (removed, shape)));
    kept
}

/// A pad's copper per group of the layers it reaches that share one size
/// (#2401), every ring included: one piece, its [`pad_shape`], for a pad
/// without per-layer sizes. The layers are a [`layer_bit`] mask.
pub fn pad_pieces_full(footprint: &Footprint, pad: &Pad) -> Result<Vec<(u32, Shape)>, GeomError> {
    let layers = pad_layers(footprint, pad);
    if pad.layer_sizes.is_none() {
        return Ok(vec![(layers, pad_shape(footprint, pad)?)]);
    }
    let mut pieces: Vec<(u32, Shape)> = Vec::new();
    for layer in copper_layers(layers) {
        let shape = pad_shape(footprint, &pad.sized_on(layer))?;
        let bit = 1 << layer_bit(layer);
        match pieces.iter_mut().find(|(_, s)| *s == shape) {
            Some((mask, _)) => *mask |= bit,
            None => pieces.push((bit, shape)),
        }
    }
    Ok(pieces)
}

/// The copper of `pieces` (from [`pad_pieces`] or [`via_pieces`]) on any
/// layer of the [`layer_bit`] mask `layers`.
pub fn pieces_on(pieces: Vec<(u32, Shape)>, layers: u32) -> impl Iterator<Item = Shape> {
    pieces
        .into_iter()
        .filter(move |(mask, _)| mask & layers != 0)
        .map(|(_, shape)| shape)
}

/// A through-hole pad reaches every copper layer; a surface pad the copper
/// layers it lists, or its footprint's side when it lists none.
pub fn pad_layers(footprint: &Footprint, pad: &Pad) -> u32 {
    if pad.pad_type == PadType::Thru {
        return u32::MAX;
    }
    match layer_mask(pad.layers.iter().map(String::as_str)) {
        0 => match Side::of_layer(&footprint.layer) {
            Side::Top => 1 << layer_bit(CopperLayer::Top),
            Side::Bottom => 1 << layer_bit(CopperLayer::Bottom),
        },
        mask => mask,
    }
}

/// Bit position of a copper layer: top 0, inner `n` at `n`, bottom 31.
pub fn layer_bit(layer: CopperLayer) -> u32 {
    match layer {
        CopperLayer::Top => 0,
        CopperLayer::Inner(inner) => u32::from(inner.index()),
        CopperLayer::Bottom => 31,
    }
}

fn copper_bits<'a>(names: impl Iterator<Item = &'a str>) -> impl Iterator<Item = u32> {
    names
        .filter_map(parse_pcb_layer)
        .filter_map(PcbLayer::copper)
        .map(layer_bit)
}

pub fn layer_mask<'a>(names: impl Iterator<Item = &'a str>) -> u32 {
    copper_bits(names).fold(0, |mask, bit| mask | 1 << bit)
}

/// Every copper layer from the topmost to the bottommost one named.
pub(crate) fn span_mask<'a>(names: impl Iterator<Item = &'a str>) -> u32 {
    let bits: Vec<u32> = copper_bits(names).collect();
    match (bits.iter().min(), bits.iter().max()) {
        (Some(&lo), Some(&hi)) => (lo..=hi).fold(0, |mask, bit| mask | 1 << bit),
        _ => 0,
    }
}

/// The copper layers of a bit mask such as `Violation::layers`, top to
/// bottom.
pub fn copper_layers(mask: u32) -> Vec<CopperLayer> {
    CopperLayer::all()
        .filter(|&layer| mask & (1 << layer_bit(layer)) != 0)
        .collect()
}

/// The net of the netted copper under `at` on any copper layer in `layers`
/// (a [`layer_bit`] mask): the net a new track or via there joins. `None`
/// over bare board or copper of no net. Where copper of two nets overlaps,
/// the first one listed by [`collect_copper`] wins: pads, then footprint
/// copper drawings (#2912), then tracks, then vias.
pub fn net_at(board: &PcbBoard, at: PointNm, layers: u32) -> Option<u32> {
    collect_copper(board)
        .into_iter()
        .find(|item| item.layers & layers != 0 && item.shape.contains(at, 0))
        .map(|item| item.net)
}

#[cfg(test)]
#[path = "copper_rings_tests.rs"]
mod rings_tests;

#[cfg(test)]
#[path = "copper_collect_rings_tests.rs"]
mod collect_rings_tests;

#[cfg(test)]
mod tests {
    use signex_types::pcb::{Point, Segment};
    use uuid::Uuid;

    use super::*;

    fn board() -> PcbBoard {
        let track = Segment {
            locked: false,
            attributes: Default::default(),
            uuid: Uuid::from_u128(2),
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 0.0),
            width: 0.5,
            layer: "TopCopper".into(),
            net: 3,
            unknown_columns: Default::default(),
        };
        PcbBoard {
            sketch: None,
            uuid: Uuid::nil(),
            version: 1,
            generator: String::new(),
            thickness: 1.6,
            outline: Vec::new(),
            layers: Vec::new(),
            setup: None,
            nets: Vec::new(),
            footprints: Vec::new(),
            segments: vec![track],
            vias: Vec::new(),
            zones: Vec::new(),
            graphics: Vec::new(),
            texts: Vec::new(),
            stackup: None,
            rooms: Vec::new(),
            free: Default::default(),
            options: Default::default(),
            unknown: Default::default(),
        }
    }

    fn at(x: f64, y: f64) -> PointNm {
        PointNm::from_mm(Point::new(x, y), "at").unwrap()
    }

    /// #2515: the copper of no net is its own list; the netted list, which
    /// the ratsnest and `net_at` read, holds none of it.
    #[test]
    fn copper_of_no_net_is_listed_apart_from_the_netted_copper() {
        use crate::route::test_board::{board as route_board, pad_at, track_at};

        let mut unnetted = pad_at(1, 0.0, 5.0, 1.0, 0);
        unnetted.pads[0].net = None;
        let mut hole = pad_at(2, 5.0, 5.0, 1.0, 0);
        hole.pads[0].pad_type = PadType::NpThru;
        hole.pads[0].layers.clear();
        let mut board = route_board(
            vec![unnetted, hole, pad_at(3, 10.0, 5.0, 1.0, 4)],
            vec![
                track_at(10, (0.0, 0.0), (10.0, 0.0), 0),
                track_at(11, (0.0, 2.0), (10.0, 2.0), 4),
            ],
        );
        board.texts.push(signex_types::pcb::BoardText {
            uuid: Uuid::from_u128(20),
            text: "A".into(),
            position: Point::new(5.0, 8.0),
            layer: "TopCopper".into(),
            font_size: 1.0,
            rotation: 0.0,
            locked: false,
            face: Default::default(),
            mirrored: None,
            drawn_glyphs: None,
        });
        let ids = |items: Vec<CopperItem>| {
            let mut ids: Vec<ItemRef> = items.into_iter().map(|c| c.item).collect();
            ids.dedup();
            ids
        };
        let pad = |n: u128| ItemRef::Pad {
            footprint: Uuid::from_u128(4000 + n),
            pad: Uuid::from_u128(5000 + n),
        };
        assert_eq!(
            ids(no_net_copper(&board)),
            [
                pad(1),
                ItemRef::Track(Uuid::from_u128(10)),
                ItemRef::Text(Uuid::from_u128(20)),
            ],
            "an unplated pad listing no copper layer is no copper"
        );
        assert_eq!(
            ids(collect_copper(&board)),
            [pad(3), ItemRef::Track(Uuid::from_u128(11))]
        );
        let top = 1 << layer_bit(CopperLayer::Top);
        assert_eq!(net_at(&board, at(5.0, 0.0), top), None, "no-net track");
        assert_eq!(net_at(&board, at(5.0, 2.0), top), Some(4));
    }

    #[test]
    fn net_at_finds_the_copper_under_the_point_on_the_layers_asked() {
        let board = board();
        let top = 1 << layer_bit(CopperLayer::Top);
        let bottom = 1 << layer_bit(CopperLayer::Bottom);
        assert_eq!(net_at(&board, at(5.0, 0.2), top), Some(3));
        assert_eq!(net_at(&board, at(5.0, 0.2), bottom), None, "other layer");
        assert_eq!(net_at(&board, at(5.0, 1.0), top), None, "bare board");
    }

    #[test]
    fn a_via_with_a_smaller_inner_size_has_one_piece_per_size() {
        let mut via = signex_types::pcb::Via {
            uuid: Uuid::from_u128(4),
            position: Point::new(0.0, 0.0),
            diameter: 0.6,
            drill: 0.3,
            layers: vec!["TopCopper".into(), "BottomCopper".into()],
            net: 1,
            via_type: ViaType::Through,
            locked: false,
            layer_sizes: None,
            removed_rings: Vec::new(),
            unknown_columns: Default::default(),
            attributes: Default::default(),
        };
        assert_eq!(via_pieces(&via).unwrap().len(), 1);
        via.layer_sizes = Some(signex_types::pcb::LayerSizes::TopMiddleBottom {
            top: 0.6,
            middle: 0.4,
            bottom: 0.6,
        });
        let pieces = via_pieces(&via).unwrap();
        let outer = (1 << layer_bit(CopperLayer::Top)) | (1 << layer_bit(CopperLayer::Bottom));
        let radius = |mask: u32| {
            pieces
                .iter()
                .find(|(m, _)| *m == mask)
                .map(|(_, s)| match s {
                    Shape::Disc { radius, .. } => *radius,
                    _ => 0,
                })
        };
        assert_eq!(pieces.len(), 2);
        assert_eq!(radius(outer), Some(300_000));
        assert_eq!(radius(!outer), Some(200_000), "every inner layer");
    }
}
