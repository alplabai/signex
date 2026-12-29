//! Solder mask and paste checks (#2435): a strip of mask between two
//! openings narrower than a rule's minimum (a sliver), and manual mask and
//! paste expansions outside a rule's range. The openings are the exposed
//! pads grown by their resolved expansion (#3228), the vias not tented on
//! that side and the tracks with a manual mask expansion not tented on
//! their own side (#2581), each grown by its manual expansion, and the
//! filled drawings on a mask layer, over their area (#4326). An item that
//! follows the rule has no expansion of its own to check. Board-wide rules
//! only.

use std::collections::HashMap;

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{Footprint, Pad, PadShape, PcbBoard};
use signex_types::pcb_layer::{BoardSide, CopperLayer, PcbLayer, TechnicalLayer};
use signex_types::pcb_pad_mask::{MaskKind, MaskValue};
use signex_types::pcb_route_attrs::ViaMaskSide;

use pcb_geom::{
    ItemRef, PointNm, Shape, board_graphic_placement, footprint_graphic_placement, layer_bit,
    layer_mask, mm_to_nm, pad_layers, pad_world_center, solid_area, track_shape, via_layers,
    via_removed_layers, via_shape,
};

use crate::grown::GrownOpenings;
use crate::limits::Object;
use crate::near::{CutShapes, near_pairs};
use crate::silk::{Piece, graphic_pick_kind, mask_openings_in};
use crate::user_rules::LimitKind;
use crate::{DrcRules, Violation};

/// The mask checks, the pads' openings read from the run's one sweep.
pub(crate) fn violations(
    board: &PcbBoard,
    rules: &DrcRules,
    grown: &GrownOpenings,
) -> Vec<Violation> {
    let mut found = Vec::new();
    if let Some(limit) = rules.board_limit(LimitKind::MinMaskSliver) {
        found.extend(slivers(&openings(board, grown), &limit));
    }
    expansions(board, rules, &mut found);
    found
}

/// Each pair of openings on one side whose mask strip between them is
/// wider than nothing and narrower than `limit`; openings that touch or
/// overlap leave no strip. An item opens once per side, but a custom pad
/// its expansion shrinks apart opens each piece (#4311): the web between
/// two pieces of one pad is measured too, a finding naming that pad once.
fn slivers(openings: &[Piece], (limit, rule): &(i64, String)) -> Vec<Violation> {
    let shapes: Vec<Shape> = openings.iter().map(|p| p.shape.clone()).collect();
    // `near_pairs` never pairs an opening with itself.
    let pairs = near_pairs(&shapes, *limit, |i, j| openings[i].side == openings[j].side);
    let mut worst: HashMap<Vec<ItemRef>, Violation> = HashMap::new();
    let cut = CutShapes::new(&shapes);
    for (i, j) in pairs {
        if cut.overlaps(i, j) {
            continue;
        }
        let gap = cut.separation(i, j);
        if !gap.is_under(*limit) {
            continue;
        }
        // Overlap was excluded above. A positive strip below 1 nm is
        // still a sliver even though its reported width rounds down to 0.
        let width = gap.distance_nm();
        let (a, b) = (&openings[i], &openings[j]);
        let mut items = vec![a.owner, b.owner];
        items.sort_unstable();
        items.dedup();
        if worst.get(&items).is_some_and(|v| v.measured_nm <= width) {
            continue;
        }
        let nets = if a.owner <= b.owner {
            (a.net, b.net)
        } else {
            (b.net, a.net)
        };
        worst.insert(
            items.clone(),
            Violation {
                kind: LimitKind::MinMaskSliver.violation(),
                items,
                nets,
                layers: 0,
                at: gap.midpoint(),
                measured_nm: width,
                required_nm: *limit,
                keepout: None,
                rule: Some(rule.clone()),
                length_group: None,
            },
        );
    }
    worst.into_values().collect()
}

pub(crate) fn openings(board: &PcbBoard, grown: &GrownOpenings) -> Vec<Piece> {
    let mut out = mask_openings_in(grown);
    for via in &board.vias {
        let Ok(Shape::Disc { center, radius }) = via_shape(via) else {
            continue;
        };
        let removed = via_removed_layers(via);
        let sides = [
            (via.attributes.top, BoardSide::Top, CopperLayer::Top),
            (
                via.attributes.bottom,
                BoardSide::Bottom,
                CopperLayer::Bottom,
            ),
        ];
        for (mask, side, copper) in sides {
            if mask.tented {
                continue;
            }
            let grow = manual_nm(mask.expansion.manual_mm()).unwrap_or(0);
            let drill = mm_to_nm(via.drill, "via drill").unwrap_or(0) / 2;
            // A side whose ring was removed (#3499) opens round the bare
            // barrel: from the hole's edge.
            let bare = removed & (1 << layer_bit(copper)) != 0;
            let base = if via.attributes.from_hole_edge || bare {
                drill
            } else {
                radius
            };
            out.push(Piece {
                owner: ItemRef::Via(via.uuid),
                net: via.net,
                side,
                shape: Shape::Disc {
                    center,
                    radius: (base + grow).max(0),
                },
            });
        }
    }
    for segment in &board.segments {
        // An inner, rule-following or tented track has no opening (#2581).
        let Some((side, grow)) = segment
            .mask_opening_mm()
            .and_then(|(side, mm)| Some((side, manual_nm(Some(mm))?)))
        else {
            continue;
        };
        // A Square or Flat track (#2575) is a rectangle: its opening grows
        // on every side.
        let shape = match track_shape(segment) {
            Ok(Shape::Capsule { a, b, radius }) => Shape::Capsule {
                a,
                b,
                radius: (radius + grow).max(0),
            },
            Ok(Shape::Rect {
                center,
                half_w,
                half_h,
                rotation_deg,
            }) => Shape::Rect {
                center,
                half_w: (half_w + grow).max(0),
                half_h: (half_h + grow).max(0),
                rotation_deg,
            },
            _ => continue,
        };
        out.push(Piece {
            owner: ItemRef::Track(segment.uuid),
            net: segment.net,
            side,
            shape,
        });
    }
    out.extend(drawn_openings(board));
    out
}

/// The filled drawings on a solder mask layer, in a footprint or on the
/// board: each opens the mask over its area (#4326), the one the Gerber
/// fills (`pcb_geom::solid_area`). An unfilled one is not an opening here.
fn drawn_openings(board: &PcbBoard) -> Vec<Piece> {
    let mut out = Vec::new();
    for footprint in &board.footprints {
        for graphic in &footprint.graphics {
            let Some(side) = mask_side(&graphic.layer) else {
                continue;
            };
            let Ok(Some(placed)) = footprint_graphic_placement(footprint, graphic) else {
                continue;
            };
            out.extend(solid_area(&placed).map(|shape| Piece {
                owner: ItemRef::Footprint(footprint.uuid),
                net: 0,
                side,
                shape,
            }));
        }
    }
    for graphic in &board.graphics {
        let Some(side) = mask_side(&graphic.layer) else {
            continue;
        };
        let Ok(Some(placed)) = board_graphic_placement(graphic) else {
            continue;
        };
        out.extend(solid_area(&placed).map(|shape| Piece {
            owner: ItemRef::Graphic {
                graphic: graphic.uuid,
                kind: graphic_pick_kind(graphic),
            },
            net: 0,
            side,
            shape,
        }));
    }
    out
}

/// The side of the solder mask layer `layer` names; `None` for any other.
fn mask_side(layer: &str) -> Option<BoardSide> {
    match parse_pcb_layer(layer)? {
        PcbLayer::Technical(TechnicalLayer::SolderMaskTop) => Some(BoardSide::Top),
        PcbLayer::Technical(TechnicalLayer::SolderMaskBottom) => Some(BoardSide::Bottom),
        _ => None,
    }
}

fn manual_nm(mm: Option<f64>) -> Option<i64> {
    mm.and_then(|mm| mm_to_nm(mm, "mask expansion").ok())
}

/// Manual mask expansions of vias and tracks (each side not tented) and of
/// placed pads, and manual paste expansions of tracks and placed pads,
/// against the rules' range.
fn expansions(board: &PcbBoard, rules: &DrcRules, found: &mut Vec<Violation>) {
    let mask = [LimitKind::MinMaskExpansion, LimitKind::MaxMaskExpansion];
    let paste = [LimitKind::MinPasteExpansion, LimitKind::MaxPasteExpansion];
    let checks_mask = mask.iter().any(|&k| rules.sets(k));
    let checks_paste = paste.iter().any(|&k| rules.sets(k));
    if !checks_mask && !checks_paste {
        return;
    }
    pad_expansions(
        board,
        rules,
        [(checks_mask, mask), (checks_paste, paste)],
        found,
    );
    for via in &board.vias {
        let Ok(at) = PointNm::from_mm(via.position, "via position") else {
            continue;
        };
        let object = Object {
            item: ItemRef::Via(via.uuid),
            net: via.net,
            layers: via_layers(via),
            at,
        };
        if !checks_mask {
            continue;
        }
        // One finding per value: both sides alike say it once.
        let mut values: Vec<i64> = [via.attributes.top, via.attributes.bottom]
            .into_iter()
            .filter_map(untented_manual)
            .collect();
        values.dedup();
        for nm in values {
            for kind in mask {
                object.check(rules, kind, nm, found);
            }
        }
    }
    for segment in &board.segments {
        let (Ok(a), Ok(b)) = (
            PointNm::from_mm(segment.start, "track start"),
            PointNm::from_mm(segment.end, "track end"),
        ) else {
            continue;
        };
        let object = Object {
            item: ItemRef::Track(segment.uuid),
            net: segment.net,
            layers: layer_mask(std::iter::once(segment.layer.as_str())),
            at: PointNm::new(a.x + (b.x - a.x) / 2, a.y + (b.y - a.y) / 2),
        };
        let attributes = segment.attributes;
        // A side the mask covers has no opening to size (#2581), as a via's.
        let tented = segment.is_tented_on_its_side();
        let solder = attributes.solder_mask.manual_mm().filter(|_| !tented);
        let values = [
            (checks_mask, solder, mask),
            (checks_paste, attributes.paste_mask.manual_mm(), paste),
        ];
        for (checks, mm, kinds) in values {
            let Some(nm) = manual_nm(mm).filter(|_| checks) else {
                continue;
            };
            for kind in kinds {
                object.check(rules, kind, nm, found);
            }
        }
    }
}

/// The own solder mask and paste expansion of each placed pad (#3228),
/// measured as its opening's edges move (`limit_edges_mm`, #4327), against
/// the kinds `checks` turns on, one row per pad and kind. A pad that
/// follows the rule has none of its own.
fn pad_expansions(
    board: &PcbBoard,
    rules: &DrcRules,
    checks: [(bool, [LimitKind; 2]); 2],
    found: &mut Vec<Violation>,
) {
    for footprint in &board.footprints {
        for pad in &footprint.pads {
            if pad.mask.is_rule() {
                continue;
            }
            let Ok(at) = pad_world_center(footprint, pad) else {
                continue;
            };
            let object = Object {
                item: ItemRef::Pad {
                    footprint: footprint.uuid,
                    pad: pad.uuid,
                },
                net: pad.net_number(),
                layers: pad_layers(footprint, pad),
                at,
            };
            let own = [MaskKind::Solder, MaskKind::Paste];
            for (kind, (on, kinds)) in own.into_iter().zip(checks) {
                let Some(value) = pad.mask.get(kind).filter(|_| on) else {
                    continue;
                };
                let edges: Vec<i64> = (limit_edges_mm(footprint, pad, value).into_iter())
                    .filter_map(|edge| manual_nm(Some(edge)))
                    .collect();
                for limit in kinds {
                    // One row per pad: the face that breaks the limit
                    // worst (#4335), never one per face that reads alike.
                    let mut broken = Vec::new();
                    for &nm in &edges {
                        object.check(rules, limit, nm, &mut broken);
                    }
                    found.extend(
                        (broken.into_iter()).max_by_key(|v| (v.measured_nm - v.required_nm).abs()),
                    );
                }
            }
        }
    }
}

/// The edge movements an expansion limit measures on `pad` (#4327): a box
/// pad opens per axis and keeps its smaller per-edge growth (#3228); a
/// custom pad's outline moves by one offset, read as the outline reads it
/// (`MaskValue::edge_mm`), over its size on each outer face it has copper
/// on (`pad_layers`, so a pad with no copper token takes its footprint's
/// side), each distinct value once.
fn limit_edges_mm(footprint: &Footprint, pad: &Pad, value: MaskValue) -> Vec<f64> {
    if pad.shape != PadShape::Custom {
        return vec![value.box_edge_mm(pad.size)];
    }
    let layers = pad_layers(footprint, pad);
    let mut edges = Vec::new();
    for copper in [CopperLayer::Top, CopperLayer::Bottom] {
        if layers & (1 << layer_bit(copper)) == 0 {
            continue;
        }
        let edge = value.edge_mm(pad.size_on(copper));
        if !edges.contains(&edge) {
            edges.push(edge);
        }
    }
    edges
}

fn untented_manual(side: ViaMaskSide) -> Option<i64> {
    if side.tented {
        return None;
    }
    manual_nm(side.expansion.manual_mm())
}
