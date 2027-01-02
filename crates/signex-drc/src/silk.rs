//! Silkscreen checks (#2435): silkscreen over or too near an exposed pad,
//! and the silkscreen of two owners (two parts, or a part and a board
//! drawing or string) too near each other. A part's silkscreen is measured
//! by the strokes of its drawings, and a filled drawing's area (#4326); a
//! board string by the ink it prints ([`board_text_silk`]). A part's own
//! texts are not measured yet. Board-wide rules only.

use std::collections::HashMap;

use signex_types::format::parse_pcb_layer;
use signex_types::pcb::{BoardGraphic, Footprint, Pad, PcbBoard};
use signex_types::pcb_free::free_pad_frame;
use signex_types::pcb_layer::{BoardSide, CopperLayer, PcbLayer};

use pcb_geom::{
    ItemRef, PickKind, Rejected, Shape, board_graphic_placement, board_graphic_strokes,
    board_text_silk, footprint_graphic_placement, graphic_strokes, layer_bit, pad_layers,
    pad_shape, solid_area,
};

use crate::grown::GrownOpenings;
use crate::near::{CutShapes, near_pairs, near_pairs_across};
use crate::user_rules::LimitKind;
use crate::{DrcRules, Violation};

/// One piece of silkscreen or one exposed pad, on one side.
pub(crate) struct Piece {
    pub(crate) owner: ItemRef,
    pub(crate) net: u32,
    pub(crate) side: BoardSide,
    pub(crate) shape: Shape,
}

pub(crate) fn violations(board: &PcbBoard, rules: &DrcRules) -> Vec<Violation> {
    let to_pad = rules.board_limit(LimitKind::MinSilkToPad);
    let to_silk = rules.board_limit(LimitKind::MinSilkToSilk);
    if to_pad.is_none() && to_silk.is_none() {
        return Vec::new();
    }
    let silk = silk_pieces(board);
    let mut found = Vec::new();
    if let Some(limit) = to_pad {
        let pads = exposed_pads(board);
        found.extend(between(&silk, &pads, LimitKind::MinSilkToPad, &limit));
    }
    if let Some(limit) = to_silk {
        found.extend(between(&silk, &silk, LimitKind::MinSilkToSilk, &limit));
    }
    found
}

/// The closest approach of each pair of owners, `a` against `b` (the same
/// list for silk against silk), on one side, under `limit`.
fn between(
    a: &[Piece],
    b: &[Piece],
    kind: LimitKind,
    (limit, rule): &(i64, String),
) -> Vec<Violation> {
    let same = std::ptr::eq(a, b);
    let mut shapes: Vec<Shape> = a.iter().map(|p| p.shape.clone()).collect();
    if !same {
        shapes.extend(b.iter().map(|p| p.shape.clone()));
    }
    let n = a.len();
    let piece = |i: usize| if same || i < n { &a[i] } else { &b[i - n] };
    let wanted = |i: usize, j: usize| {
        let (p, q) = (piece(i), piece(j));
        // Board drawings and strings are not checked against each other:
        // a frame drawn line by line touches itself at every corner.
        let part = |o: ItemRef| matches!(o, ItemRef::Footprint(_));
        let owners = !same || part(p.owner) || part(q.owner);
        owners && p.side == q.side && p.owner != q.owner
    };
    // Two lists are swept one against the other only: silk against silk
    // is never asked for when the check is silk to pad.
    let pairs = if same {
        near_pairs(&shapes, *limit, wanted)
    } else {
        near_pairs_across(&shapes, n, *limit, wanted)
    };
    let mut worst: HashMap<Vec<ItemRef>, Violation> = HashMap::new();
    let cut = CutShapes::new(&shapes);
    for (i, j) in pairs {
        let Some((gap, at)) = cut.gap_under(i, j, *limit) else {
            continue;
        };
        let (p, q) = (piece(i), piece(j));
        let mut items = vec![p.owner, q.owner];
        items.sort_unstable();
        if worst.get(&items).is_some_and(|v| v.measured_nm <= gap) {
            continue;
        }
        let net = if same { 0 } else { q.net };
        worst.insert(
            items.clone(),
            Violation {
                kind: kind.violation(),
                items,
                nets: (net, net),
                layers: 0,
                at,
                measured_nm: gap,
                required_nm: *limit,
                keepout: None,
                rule: Some(rule.clone()),
                length_group: None,
                courtyard: None,
            },
        );
    }
    worst.into_values().collect()
}

/// How a board drawing picks: a polygon is no kind the Graphics tools
/// draw, so it picks as other, as in the copper index.
pub(crate) fn graphic_pick_kind(graphic: &BoardGraphic) -> PickKind {
    graphic.kind().map_or(PickKind::Other, PickKind::of_graphic)
}

/// The overlay side `layer` names; `None` for any other layer.
fn overlay_side(layer: &str) -> Option<BoardSide> {
    parse_pcb_layer(layer)
        .filter(|l| l.is_overlay())
        .and_then(PcbLayer::side)
}

pub(crate) fn silk_pieces(board: &PcbBoard) -> Vec<Piece> {
    let mut out = Vec::new();
    for footprint in &board.footprints {
        for graphic in &footprint.graphics {
            let Some(side) = overlay_side(&graphic.layer) else {
                continue;
            };
            let Ok(Some(placed)) = footprint_graphic_placement(footprint, graphic) else {
                continue;
            };
            // A filled drawing is measured by its area too (#4326).
            let mut shapes = graphic_strokes(&placed);
            shapes.extend(solid_area(&placed));
            out.extend(shapes.into_iter().map(|shape| Piece {
                owner: ItemRef::Footprint(footprint.uuid),
                net: 0,
                side,
                shape,
            }));
        }
    }
    for graphic in &board.graphics {
        let Some(side) = overlay_side(&graphic.layer) else {
            continue;
        };
        let Ok(Some(placed)) = board_graphic_placement(graphic) else {
            continue;
        };
        let owner = ItemRef::Graphic {
            graphic: graphic.uuid,
            kind: graphic_pick_kind(graphic),
        };
        let mut shapes = board_graphic_strokes(graphic, &placed, graphic_strokes(&placed));
        shapes.extend(solid_area(&placed));
        out.extend(shapes.into_iter().map(|shape| Piece {
            owner,
            net: 0,
            side,
            shape,
        }));
    }
    for text in &board.texts {
        let Some(side) = overlay_side(&text.layer) else {
            continue;
        };
        let Ok(shapes) = board_text_silk(text) else {
            continue;
        };
        out.extend(shapes.into_iter().map(|shape| Piece {
            owner: ItemRef::Text(text.uuid),
            net: 0,
            side,
            shape,
        }));
    }
    out
}

/// Every pad with copper on an outer layer, on that side: what a mask
/// opening exposes.
pub(crate) fn exposed_pads(board: &PcbBoard) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut add = |footprint: &Footprint, pad: &Pad, owner: ItemRef| {
        let layers = pad_layers(footprint, pad);
        let faces = [
            (BoardSide::Top, CopperLayer::Top),
            (BoardSide::Bottom, CopperLayer::Bottom),
        ];
        for (side, copper) in faces {
            if layers & (1 << layer_bit(copper)) == 0 {
                continue;
            }
            // Each face's shape at that face's size (#4308).
            let Ok(shape) = pad_shape(footprint, &pad.sized_on(copper)) else {
                continue;
            };
            out.push(Piece {
                owner,
                net: pad.net_number(),
                side,
                shape,
            });
        }
    };
    for footprint in &board.footprints {
        for pad in &footprint.pads {
            let owner = ItemRef::Pad {
                footprint: footprint.uuid,
                pad: pad.uuid,
            };
            add(footprint, pad, owner);
        }
    }
    let frame = free_pad_frame();
    for pad in &board.free.pads {
        add(&frame, pad, ItemRef::FreePad(pad.uuid));
    }
    out
}

/// Every pad's solder mask opening on each side the fabrication images open
/// it (#4335): the copper grown by the pad's resolved expansion (#3228), at
/// that face's size (#4308), as the mask image and the 3D view draw it;
/// none where the expansion closes it (#4298), each piece of a custom pad's
/// offset outline (#4311). From the run's one sweep.
pub(crate) fn mask_openings_in(grown: &GrownOpenings) -> Vec<Piece> {
    let mut out = Vec::new();
    for at in &grown.pads {
        for piece in &at.openings {
            let Some(Ok(shape)) = &piece.shape else {
                continue;
            };
            out.push(Piece {
                owner: at.owner,
                net: at.net,
                side: piece.grown.side,
                shape: shape.clone(),
            });
        }
    }
    out
}

/// [`mask_openings_in`] of a sweep of `board` alone.
#[cfg(test)]
pub(crate) fn pad_mask_openings(board: &PcbBoard) -> Vec<Piece> {
    mask_openings_in(&GrownOpenings::of(board))
}

/// The pads whose solder mask opening the mask and silkscreen checks could
/// not build, so could not measure (#4335): each named once, with why.
pub(crate) fn unmeasured_mask_openings(grown: &GrownOpenings) -> Vec<Rejected> {
    let mut unmeasured: Vec<Rejected> = Vec::new();
    for at in &grown.pads {
        let failed = (at.openings.iter()).find_map(|piece| match &piece.shape {
            Some(Err(error)) => Some(*error),
            _ => None,
        });
        if let Some(error) = failed
            && !unmeasured.iter().any(|r| r.item == at.owner)
        {
            unmeasured.push(Rejected {
                item: at.owner,
                error,
            });
        }
    }
    unmeasured
}
