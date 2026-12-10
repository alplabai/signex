//! Hole checks (#2435): hole size, annular ring and hole-to-hole spacing of
//! every via and pad hole, and vias in (or too near) surface-mount pads.
//! Only a limit a written rule sets is checked. See `docs/DRC_RULES.md`,
//! "The base rules".

use std::collections::BTreeMap;

use signex_types::pcb::{Footprint, Pad, PadShape, PadType, PcbBoard, Point};
use signex_types::pcb_free::free_pad_frame;
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_stack::board_copper_layers;

use pcb_geom::{
    ItemRef, PointNm, Shape, layer_bit, mm_to_nm, pad_drill_slot, pad_hole_shape, pad_layers,
    pad_removed_layers, pad_shape, pad_world_center, via_layers, via_pieces, via_removed_layers,
};

use crate::limits::Object;
use crate::near::{gap_under, near_pairs};
use crate::user_rules::LimitKind;
use crate::{DrcRules, Violation};

/// One drilled hole.
struct Hole {
    object: Object,
    /// The drill diameter, nm.
    drill: i64,
    /// The narrowest copper ring around it, nm; `None` for a hole without
    /// plated copper.
    ring: Option<i64>,
    /// The layers [`Hole::ring`] is read on: the object's, less those whose
    /// ring Remove Unused Pad Shapes took off (#3499), where only the
    /// barrel is left and no ring is checked.
    ring_layers: u32,
    /// A slot's cut, an exact one (#3128) or an older oval drill's
    /// (`pcb_geom::pad_hole_shape`); `None` for a round hole at `object.at`.
    slot: Option<Shape>,
}

impl Hole {
    fn cut(&self) -> Shape {
        self.slot.clone().unwrap_or(Shape::Disc {
            center: self.object.at,
            radius: self.drill / 2,
        })
    }
}

/// Every hole finding of `board`, unsorted.
pub(crate) fn violations(board: &PcbBoard, rules: &DrcRules) -> Vec<Violation> {
    let mut found = Vec::new();
    let sizes = [
        LimitKind::MinHoleSize,
        LimitKind::MaxHoleSize,
        LimitKind::MinAnnularRing,
        LimitKind::MinHoleToHole,
    ];
    if sizes.iter().any(|&k| rules.sets(k)) {
        let holes = holes(board);
        for hole in &holes {
            if !via_drill_ruled(hole, rules) {
                hole.object
                    .check(rules, LimitKind::MinHoleSize, hole.drill, &mut found);
            }
            hole.object
                .check(rules, LimitKind::MaxHoleSize, hole.drill, &mut found);
            if let Some(ring) = hole.ring {
                let on_rings = Object {
                    layers: hole.ring_layers,
                    ..hole.object
                };
                on_rings.check(rules, LimitKind::MinAnnularRing, ring, &mut found);
            }
        }
        if rules.sets(LimitKind::MinHoleToHole) {
            hole_to_hole(&holes, rules, &mut found);
        }
    }
    if rules.sets(LimitKind::MinViaPadGap) {
        vias_in_pads(board, rules, &mut found);
    }
    found
}

/// A via whose drill a via `drill` rule already limits: its minimum is that
/// rule's, so a too-small drill is one via-drill finding, not two.
fn via_drill_ruled(hole: &Hole, rules: &DrcRules) -> bool {
    let o = &hole.object;
    matches!(o.item, ItemRef::Via(_))
        && rules
            .object_limit(LimitKind::MinViaDrill, o.net, o.layers)
            .is_some()
}

fn holes(board: &PcbBoard) -> Vec<Hole> {
    let copper = board_copper_layers(&board.layers);
    let mut out = Vec::new();
    for via in &board.vias {
        let removed = via_removed_layers(via);
        // The narrowest ring among the layers that keep one.
        let kept: Vec<CopperLayer> = copper
            .iter()
            .copied()
            .filter(|&layer| removed & (1 << layer_bit(layer)) == 0)
            .collect();
        let (Ok(at), Ok(drill), Ok(ring)) = (
            PointNm::from_mm(via.position, "via position"),
            mm_to_nm(via.drill, "via drill"),
            mm_to_nm(via.min_diameter(&kept), "via diameter"),
        ) else {
            continue;
        };
        let layers = via_layers(via);
        out.push(Hole {
            object: Object {
                item: ItemRef::Via(via.uuid),
                net: via.net,
                layers,
                at,
            },
            drill,
            ring: Some((ring - drill) / 2),
            ring_layers: match removed {
                0 => layers,
                _ => layers & kept.iter().fold(0, |m, &l| m | 1 << layer_bit(l)),
            },
            slot: None,
        });
    }
    for footprint in &board.footprints {
        for pad in &footprint.pads {
            let item = ItemRef::Pad {
                footprint: footprint.uuid,
                pad: pad.uuid,
            };
            out.extend(pad_hole(&copper, footprint, pad, item));
        }
    }
    let frame = free_pad_frame();
    for pad in &board.free.pads {
        out.extend(pad_hole(&copper, &frame, pad, ItemRef::FreePad(pad.uuid)));
    }
    out
}

fn pad_hole(
    copper: &[CopperLayer],
    footprint: &Footprint,
    pad: &Pad,
    item: ItemRef,
) -> Option<Hole> {
    let drill = pad.drill.as_ref().filter(|d| d.diameter > 0.0)?;
    let drill = mm_to_nm(drill.diameter, "pad drill").ok()?;
    let at = pad_world_center(footprint, pad).ok()?;
    let plated = pad.pad_type == PadType::Thru;
    // A hole goes through the board: an unplated one is read on every
    // layer, so a board-wide rule applies to it.
    let layers = match pad_layers(footprint, pad) {
        0 => u32::MAX,
        layers => layers,
    };
    let ring_layers = layers & !pad_removed_layers(footprint, pad);
    let exact_slot = pad_drill_slot(footprint, pad).ok()?.is_some();
    // The narrowest ring over the layers that keep one, each read with the
    // pad's size there.
    let mut sizes: Vec<Point> = copper
        .iter()
        .filter(|&&layer| ring_layers & (1 << layer_bit(layer)) != 0)
        .map(|&layer| pad.size_on(layer))
        .collect();
    if sizes.is_empty() {
        sizes.push(pad.size);
    }
    let mut ring = i64::MAX;
    for size in sizes {
        let on_layer = if exact_slot {
            slot_ring(pad, size, drill)?
        } else {
            // A round hole, or an older oval drill's slot, which keeps
            // the ring the pad has across it.
            let across = mm_to_nm(size.x.abs().min(size.y.abs()), "pad size").ok()?;
            (across - drill) / 2
        };
        ring = ring.min(on_layer);
    }
    // The hole the drill file cuts (#3499): an older oval drill's slot
    // too, not a disc.
    let slot = match pad_hole_shape(footprint, pad).ok()? {
        Some(cut @ Shape::Capsule { .. }) => Some(cut),
        _ => None,
    };
    Some(Hole {
        object: Object {
            item,
            net: pad.net.as_ref().map_or(0, |n| n.number),
            layers,
            at,
        },
        drill,
        ring: plated.then_some(ring),
        ring_layers,
        slot,
    })
}

/// The narrowest copper left around `pad`'s exact slot (#3128), `drill` nm
/// wide, on a layer where the pad is `size`: the slot's reach along each
/// pad axis against the pad's half size there, or against the radius of a
/// round pad. A rectangle's corners and an oval's sides are read as the
/// pad's box, so a slot turned off the pad's axes may read a wider ring
/// than it has.
fn slot_ring(pad: &Pad, size: Point, drill: i64) -> Option<i64> {
    let slot = pad.drill.as_ref()?.slot?;
    let half_w = mm_to_nm(size.x, "pad size").ok()?.abs() / 2;
    let half_h = mm_to_nm(size.y, "pad size").ok()?.abs() / 2;
    let radius = drill / 2;
    let reach = (mm_to_nm(slot.length, "pad drill slot").ok()? - drill).max(0) / 2;
    if pad.shape == PadShape::Circle {
        return Some(half_w.min(half_h) - reach - radius);
    }
    let turn = slot.rotation.to_radians();
    let along = |part: f64| (reach as f64 * part.abs()).round() as i64;
    Some((half_w - along(turn.cos()) - radius).min(half_h - along(turn.sin()) - radius))
}

/// Two holes closer, edge to edge, than the larger of their two limits.
fn hole_to_hole(holes: &[Hole], rules: &DrcRules, found: &mut Vec<Violation>) {
    let limit = |hole: &Hole| {
        rules.object_limit(
            LimitKind::MinHoleToHole,
            hole.object.net,
            hole.object.layers,
        )
    };
    let limits: Vec<_> = holes.iter().map(limit).collect();
    let discs: Vec<Shape> = holes.iter().map(Hole::cut).collect();
    let reach = rules.widest_limit(LimitKind::MinHoleToHole);
    for (i, j) in near_pairs(&discs, reach, |i, j| {
        holes[i].object.item != holes[j].object.item
    }) {
        let side = match (&limits[i], &limits[j]) {
            (Some(a), Some(b)) if b.0 > a.0 => b,
            (Some(a), _) => a,
            (None, Some(b)) => b,
            (None, None) => continue,
        };
        let Some((gap, at)) = gap_under(&discs[i], &discs[j], side.0) else {
            continue;
        };
        let (a, b) = (&holes[i].object, &holes[j].object);
        let ((first, second), nets) = if a.item <= b.item {
            ((a, b), (a.net, b.net))
        } else {
            ((b, a), (b.net, a.net))
        };
        found.push(Violation {
            kind: LimitKind::MinHoleToHole.violation(),
            items: vec![first.item, second.item],
            nets,
            layers: shared(a.layers, b.layers),
            at,
            measured_nm: gap,
            required_nm: side.0,
            keepout: None,
            rule: Some(side.1.clone()),
        });
    }
}

/// The layers two items share, or either's when they share none.
fn shared(a: u32, b: u32) -> u32 {
    match a & b {
        0 => a | b,
        both => both,
    }
}

/// A via whose copper meets, or comes closer than its limit to, a
/// surface-mount pad of its own net (or of no net) on a shared layer.
fn vias_in_pads(board: &PcbBoard, rules: &DrcRules, found: &mut Vec<Violation>) {
    let mut pads: Vec<(ItemRef, u32, u32, Shape)> = Vec::new();
    let mut add = |footprint: &Footprint, pad: &Pad, item: ItemRef| {
        if pad.pad_type != PadType::Smd {
            return;
        }
        if let Ok(shape) = pad_shape(footprint, pad) {
            let net = pad.net.as_ref().map_or(0, |n| n.number);
            pads.push((item, net, pad_layers(footprint, pad), shape));
        }
    };
    for footprint in &board.footprints {
        for pad in &footprint.pads {
            let item = ItemRef::Pad {
                footprint: footprint.uuid,
                pad: pad.uuid,
            };
            add(footprint, pad, item);
        }
    }
    let frame = free_pad_frame();
    for pad in &board.free.pads {
        add(&frame, pad, ItemRef::FreePad(pad.uuid));
    }
    // The pads' shapes, then each via's copper on each layer: the bare
    // barrel where its ring was removed (#3499).
    let mut shapes: Vec<Shape> = pads.iter().map(|(.., shape)| shape.clone()).collect();
    let mut pieces: Vec<ViaPiece> = Vec::new();
    for (v, via) in board.vias.iter().enumerate() {
        let layers = via_layers(via);
        let Ok(copper) = via_pieces(via) else {
            continue;
        };
        let Some((limit, rule)) = rules.object_limit(LimitKind::MinViaPadGap, via.net, layers)
        else {
            continue;
        };
        for (on, disc) in copper {
            pieces.push(ViaPiece {
                via: v,
                on,
                limit,
                rule: rule.clone(),
            });
            shapes.push(disc);
        }
    }
    let n = pads.len();
    let reach = rules.widest_limit(LimitKind::MinViaPadGap);
    // The closest piece of each via to each pad, the first piece on a tie.
    let mut closest: BTreeMap<(usize, usize), (i64, usize, PointNm)> = BTreeMap::new();
    for (p, s) in near_pairs(&shapes, reach, |i, j| i < n && j >= n) {
        let piece = &pieces[s - n];
        let via = &board.vias[piece.via];
        let (_, net, pad_layers, shape) = &pads[p];
        if via_layers(via) & pad_layers == 0
            || (*net != 0 && *net != via.net)
            || piece.on & pad_layers == 0
        {
            continue;
        }
        let Some((gap, at)) = gap_under(&shapes[s], shape, piece.limit) else {
            continue;
        };
        let held = closest.entry((piece.via, p)).or_insert((gap, s, at));
        if (gap, s) < (held.0, held.1) {
            *held = (gap, s, at);
        }
    }
    for ((v, p), (gap, s, at)) in closest {
        let (via, piece) = (&board.vias[v], &pieces[s - n]);
        let (pad, _, pad_layers, _) = &pads[p];
        let mut items = vec![ItemRef::Via(via.uuid), *pad];
        items.sort_unstable();
        found.push(Violation {
            kind: LimitKind::MinViaPadGap.violation(),
            items,
            nets: (via.net, via.net),
            layers: via_layers(via) & pad_layers,
            at,
            measured_nm: gap,
            required_nm: piece.limit,
            keepout: None,
            rule: Some(piece.rule.clone()),
        });
    }
}

/// One piece of a via's copper in the via-in-pad check: the via's place
/// in the board's list, the layers the piece is on, and the via's limit.
struct ViaPiece {
    via: usize,
    on: u32,
    limit: i64,
    rule: String,
}
