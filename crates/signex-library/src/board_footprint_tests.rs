use signex_types::object_id::UuidV7Ids;
use signex_types::part::FootprintResolveError;
use signex_types::pcb::{self, PadType};

use super::*;
use crate::primitive::footprint::{ChamferedCorners, FpCutout, Polygon, StepAttachment};

fn pad(number: &str, kind: PadKind, shape: PadShape, layers: &[&str]) -> Pad {
    Pad {
        number: number.into(),
        kind,
        shape,
        size: [1.2, 0.7],
        position: [-0.75, 0.1],
        rotation: 30.0,
        layers: layers.iter().map(|l| LayerId::new(*l)).collect(),
        ..Pad::default()
    }
}

fn library(pads: Vec<Pad>) -> Footprint {
    let mut fp = Footprint::empty("SOT-23");
    fp.pads = pads;
    fp
}

fn convert_one(pad: Pad) -> Result<pcb::Pad, FootprintResolveError> {
    board_footprint(&library(vec![pad]), &mut UuidV7Ids)
        .map(|fp| fp.pads.into_iter().next().unwrap())
}

#[test]
fn every_pad_kind_maps_to_its_board_type() {
    let cases = [
        (PadKind::Smd, PadType::Smd),
        (PadKind::Tht, PadType::Thru),
        (PadKind::NptHole, PadType::NpThru),
        (PadKind::ConnectorPad, PadType::Connect),
        (PadKind::Castellated, PadType::Thru),
        (PadKind::Fiducial, PadType::Smd),
    ];
    for (kind, expected) in cases {
        let board = convert_one(pad("1", kind, PadShape::Rect, &["F.Cu"])).unwrap();
        assert_eq!(board.pad_type, expected, "{kind:?}");
    }
}

#[test]
fn every_held_shape_maps_and_keeps_its_corner_ratio() {
    let cases = [
        (PadShape::Round, pcb::PadShape::Circle, 0.0),
        (PadShape::Rect, pcb::PadShape::Rect, 0.0),
        (PadShape::Oval, pcb::PadShape::Oval, 0.0),
        (
            PadShape::RoundRect { radius_ratio: 0.25 },
            pcb::PadShape::RoundRect,
            0.25,
        ),
    ];
    for (shape, expected, ratio) in cases {
        let board = convert_one(pad("1", PadKind::Smd, shape.clone(), &["F.Cu"])).unwrap();
        assert_eq!(
            (board.shape, board.roundrect_ratio),
            (expected, ratio),
            "{shape:?}"
        );
    }
}

#[test]
fn shapes_the_board_cannot_hold_are_refused() {
    let cases = [
        (
            PadShape::Chamfered {
                chamfer_ratio: 0.2,
                corners: ChamferedCorners::all(),
            },
            "pad shape",
            "chamfered",
        ),
        (
            PadShape::Custom(Polygon::new(vec![[0.0, 0.0], [1.0, 0.0]])),
            "custom_outline",
            "pad 1: a custom pad outline needs at least 3 corners",
        ),
        (
            PadShape::Trapezoid { delta: [3.0, 0.0] },
            "trapezoid_delta",
            "pad 1: a trapezoid delta must be less than twice the side it narrows",
        ),
        (
            PadShape::RoundRect { radius_ratio: 0.7 },
            "pad corner ratio",
            "0.7",
        ),
    ];
    for (shape, what, value) in cases {
        assert_eq!(
            convert_one(pad("1", PadKind::Smd, shape, &["F.Cu"])),
            Err(FootprintResolveError::Unconvertible {
                what,
                value: value.into()
            })
        );
    }
}

#[test]
fn a_trapezoid_and_a_custom_pad_keep_their_parameters() {
    let trapezoid = convert_one(pad(
        "1",
        PadKind::Smd,
        PadShape::Trapezoid { delta: [0.0, 0.4] },
        &["F.Cu"],
    ))
    .unwrap();
    assert_eq!(
        (trapezoid.shape, trapezoid.trapezoid_delta),
        (pcb::PadShape::Trapezoid, Point { x: 0.0, y: 0.4 })
    );
    let outline = vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
    let custom = convert_one(pad(
        "2",
        PadKind::Smd,
        PadShape::Custom(Polygon::new(outline)),
        &["F.Cu"],
    ))
    .unwrap();
    assert_eq!(custom.shape, pcb::PadShape::Custom);
    assert_eq!(
        custom.custom_outline,
        [
            Point { x: 0.0, y: 0.0 },
            Point { x: 1.0, y: 0.0 },
            Point { x: 0.0, y: 1.0 }
        ]
    );
}

#[test]
fn size_position_rotation_and_drill_are_carried_exactly() {
    let mut tht = pad("2", PadKind::Tht, PadShape::Round, &["*.Cu", "*.Mask"]);
    tht.drill = Some(Drill {
        diameter: 0.8,
        slot_length: None,
    });
    let board = convert_one(tht).unwrap();
    assert_eq!(board.number, "2");
    assert_eq!(board.size, Point { x: 1.2, y: 0.7 });
    assert_eq!(board.position, Point { x: -0.75, y: 0.1 });
    assert_eq!(board.rotation, 30.0);
    assert_eq!(board.drill.map(|d| d.diameter), Some(0.8));
    assert_eq!(
        board.layers,
        [
            "TopCopper",
            "BottomCopper",
            "TopSolderMask",
            "BottomSolderMask"
        ]
    );
    assert_eq!(board.net, None);
}

#[test]
fn a_slot_and_a_copper_offset_are_refused() {
    let mut slot = pad("1", PadKind::Tht, PadShape::Oval, &["*.Cu"]);
    slot.drill = Some(Drill {
        diameter: 0.8,
        slot_length: Some(2.0),
    });
    assert!(matches!(
        convert_one(slot),
        Err(FootprintResolveError::Unconvertible {
            what: "slotted drill of length",
            ..
        })
    ));
    let mut offset = pad("1", PadKind::Smd, PadShape::Rect, &["F.Cu"]);
    offset.copper_offset_x_mm = Some(0.1);
    assert!(matches!(
        convert_one(offset),
        Err(FootprintResolveError::Unconvertible {
            what: "pad copper offset",
            ..
        })
    ));
}

#[test]
fn layer_tokens_read_through_the_board_layer_model() {
    let board = convert_one(pad(
        "1",
        PadKind::Smd,
        PadShape::Rect,
        &["F.Cu", "TopCopper", "F.Mask", "F.Paste", "In2.Cu", "B.Cu"],
    ))
    .unwrap();
    assert_eq!(
        board.layers,
        [
            "TopCopper",
            "TopSolderMask",
            "TopPaste",
            "Inner2Copper",
            "BottomCopper"
        ],
        "each layer once, board tokens kept"
    );
}

#[test]
fn the_stock_librarys_named_layer_tokens_map_to_board_layers() {
    // The bundled stock footprints write their pad layers this way (#1312).
    let smd = convert_one(pad(
        "1",
        PadKind::Smd,
        PadShape::Rect,
        &["Top Layer", "Top Solder", "Top Paste"],
    ))
    .unwrap();
    assert_eq!(smd.layers, ["TopCopper", "TopSolderMask", "TopPaste"]);
    let bottom = convert_one(pad(
        "1",
        PadKind::Smd,
        PadShape::Rect,
        &["Bottom Layer", "Bottom Solder", "Bottom Paste"],
    ))
    .unwrap();
    assert_eq!(
        bottom.layers,
        ["BottomCopper", "BottomSolderMask", "BottomPaste"]
    );
    let through = convert_one(pad(
        "1",
        PadKind::Smd,
        PadShape::Rect,
        &["Multi-Layer", "Top Solder", "Bottom Solder"],
    ))
    .unwrap();
    assert_eq!(
        through.layers,
        [
            "TopCopper",
            "BottomCopper",
            "TopSolderMask",
            "BottomSolderMask"
        ]
    );
}

#[test]
fn the_named_overlay_tokens_map_to_the_silkscreen_layers() {
    use signex_types::pcb_layer::{PcbLayer, TechnicalLayer as T};
    assert_eq!(
        pcb_layers("Top Overlay").unwrap(),
        [PcbLayer::Technical(T::SilkscreenTop)]
    );
    assert_eq!(
        pcb_layers("Bottom Overlay").unwrap(),
        [PcbLayer::Technical(T::SilkscreenBottom)]
    );
}

#[test]
fn an_unknown_layer_token_is_refused_never_guessed() {
    for token in [
        "F.Copper",
        "In02.Cu",
        "In.Cu",
        "Dwgs.User",
        "topcopper",
        "top layer",
        "Top Copper",
        "",
    ] {
        assert_eq!(
            convert_one(pad("1", PadKind::Smd, PadShape::Rect, &[token])),
            Err(FootprintResolveError::Unconvertible {
                what: "footprint layer",
                value: token.into()
            }),
            "{token:?}"
        );
    }
}

#[test]
fn silk_fab_and_courtyard_land_on_their_board_layers() {
    let mut fp = library(Vec::new());
    let line = FpGraphic::drawn(
        FpGraphicKind::Line {
            from: [-1.0, 0.5],
            to: [1.0, 0.5],
        },
        0.12,
        false,
    );
    let filled = FpGraphic::drawn(
        FpGraphicKind::Polygon {
            vertices: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        },
        0.0,
        true,
    );
    fp.silk_f = vec![line.clone()];
    fp.silk_b = vec![line.clone()];
    fp.fab_f = vec![filled];
    fp.fab_b = vec![FpGraphic::drawn(
        FpGraphicKind::Circle {
            center: [0.0, 0.0],
            radius: 0.4,
        },
        0.1,
        false,
    )];
    fp.courtyard = Polygon::new(vec![[-2.0, -2.0], [2.0, -2.0], [2.0, 2.0]]);
    let board = board_footprint(&fp, &mut UuidV7Ids).unwrap();
    let layers: Vec<_> = board
        .graphics
        .iter()
        .map(|g| (g.graphic_type.as_str(), g.layer.as_str()))
        .collect();
    assert_eq!(
        layers,
        [
            ("line", "TopSilkscreen"),
            ("line", "BottomSilkscreen"),
            ("poly", "TopFab"),
            ("circle", "BottomFab"),
            ("poly", "TopCourtyard"),
        ]
    );
    let silk = &board.graphics[0];
    assert_eq!(silk.start, Some(Point { x: -1.0, y: 0.5 }));
    assert_eq!(silk.end, Some(Point { x: 1.0, y: 0.5 }));
    assert_eq!(silk.width, 0.12);
    assert_eq!(board.graphics[2].fill, "solid");
    assert_eq!(board.graphics[3].radius, 0.4);
    assert_eq!(board.graphics[4].points.len(), 3);
}

/// Mockup row 124: the courtyard is stroked at the footprint's courtyard
/// line width, its default when the footprint names none.
#[test]
fn the_courtyard_takes_the_footprint_courtyard_line_width() {
    use crate::primitive::footprint::DEFAULT_COURTYARD_LINE_WIDTH_MM;
    let mut fp = library(Vec::new());
    fp.courtyard = Polygon::new(vec![[-2.0, -2.0], [2.0, -2.0], [2.0, 2.0]]);
    let width = |fp: &Footprint| board_footprint(fp, &mut UuidV7Ids).unwrap().graphics[0].width;
    assert_eq!(width(&fp), DEFAULT_COURTYARD_LINE_WIDTH_MM);
    fp.generated.courtyard_line_width_mm = 0.1524;
    assert_eq!(width(&fp), 0.1524);
}

#[test]
fn an_arc_keeps_its_sweep_through_the_middle_point() {
    let mut fp = library(Vec::new());
    fp.silk_f = vec![FpGraphic::drawn(
        FpGraphicKind::Arc {
            center: [0.0, 0.0],
            radius: 1.0,
            start_deg: 300.0,
            end_deg: 60.0,
        },
        0.1,
        false,
    )];
    let arc = &board_footprint(&fp, &mut UuidV7Ids).unwrap().graphics[0];
    let mid = arc.mid.unwrap();
    // 300 -> 60 is the 120 degree sweep through 0, so the middle is at +x.
    assert!(
        (mid.x - 1.0).abs() < 1e-12 && mid.y.abs() < 1e-12,
        "{mid:?}"
    );
}

#[test]
fn a_framed_text_and_a_feature_the_board_cannot_hold_are_refused() {
    let mut fp = library(Vec::new());
    fp.silk_f = vec![FpGraphic::drawn(
        FpGraphicKind::Text {
            position: [0.0, 0.0],
            content: "X".into(),
            size: 1.0,
            frame: Some((2.0, 1.0)),
        },
        0.1,
        false,
    )];
    assert!(matches!(
        board_footprint(&fp, &mut UuidV7Ids),
        Err(FootprintResolveError::Unconvertible {
            what: "framed footprint text",
            ..
        })
    ));
    let mut fp = library(Vec::new());
    fp.cutouts = vec![FpCutout {
        boundary: Polygon::default(),
        edge_radius_mm: 0.0,
        through: true,
        depth_mm: None,
        side: Default::default(),
    }];
    // #3201: a cutout is carried, but one with no outline is refused.
    assert_eq!(
        board_footprint(&fp, &mut UuidV7Ids),
        Err(FootprintResolveError::Unconvertible {
            what: "footprint cutout with fewer than three corners",
            value: "0".into()
        })
    );
}

fn rectangle() -> Polygon {
    Polygon::new(vec![[-1.0, -0.5], [1.0, -0.5], [1.0, 0.5], [-1.0, 0.5]])
}

/// #3201 (footprint-owned, Caner 2026-11-30): a footprint's pockets and
/// plain cutouts come onto the board footprint in its own frame, each with
/// its depth, side and edge radius, so they move with the part.
#[test]
fn a_footprint_pocket_and_cutout_are_carried_in_the_footprint_frame() {
    let cutout = |depth_mm: Option<f64>, side| FpCutout {
        boundary: rectangle(),
        edge_radius_mm: 0.2,
        through: depth_mm.is_none(),
        depth_mm,
        side,
    };
    let mut fp = library(Vec::new());
    fp.cutouts = vec![
        cutout(None, PocketSide::Top),
        cutout(Some(0.5), PocketSide::Bottom),
    ];
    let board = board_footprint(&fp, &mut UuidV7Ids).unwrap();
    assert_eq!(board.cutouts.len(), 2);
    let corners: Vec<[f64; 2]> = board.cutouts[1]
        .boundary
        .iter()
        .map(|p| [p.x, p.y])
        .collect();
    assert_eq!(corners, rectangle().points, "the footprint frame, as drawn");
    let kept = |c: &PcbCutout| (c.through, c.depth, c.side, c.edge_radius);
    assert_eq!(kept(&board.cutouts[0]), (true, None, PocketSide::Top, 0.2));
    assert_eq!(
        kept(&board.cutouts[1]),
        (false, Some(0.5), PocketSide::Bottom, 0.2)
    );
    assert_ne!(board.cutouts[0].uuid, board.cutouts[1].uuid);
}

/// A footprint whose sketch holds one Line tagged as a cutout with `attr`,
/// and no baked cutout: the bake skipped it.
fn sketched_cutout(attr: signex_sketch::attr::BoardCutoutAttr) -> Footprint {
    use signex_sketch::SketchData;
    use signex_sketch::entity::{Entity, EntityKind};
    use signex_sketch::id::SketchEntityId;
    use signex_sketch::plane::{Plane, PlaneId, PlaneKind};
    let plane = PlaneId::new();
    let mut sketch = SketchData {
        planes: vec![Plane {
            id: plane,
            kind: PlaneKind::BoardTop,
        }],
        ..SketchData::default()
    };
    let (a, b) = (SketchEntityId::new(), SketchEntityId::new());
    sketch
        .entities
        .push(Entity::new(a, plane, EntityKind::Point { x: 0.0, y: 0.0 }));
    sketch
        .entities
        .push(Entity::new(b, plane, EntityKind::Point { x: 3.0, y: 0.0 }));
    let mut line = Entity::new(
        SketchEntityId::new(),
        plane,
        EntityKind::Line { start: a, end: b },
    );
    line.board_cutout = Some(attr);
    sketch.entities.push(line);
    let mut fp = library(Vec::new());
    fp.sketch = Some(sketch);
    fp
}

/// #3301: a pocket whose depth failed to bake leaves no cutout, but the
/// sketch still marks it a pocket, so the footprint is refused as one
/// rather than placed with no pocket and no message.
#[test]
fn a_sketch_pocket_whose_depth_failed_to_bake_is_still_refused() {
    let fp = sketched_cutout(signex_sketch::attr::BoardCutoutAttr {
        through: false,
        depth_expr: Some("missing_param".into()),
        ..Default::default()
    });
    assert!(fp.cutouts.is_empty(), "the bake left no cutout");
    assert_eq!(
        board_footprint(&fp, &mut UuidV7Ids),
        Err(FootprintResolveError::Unconvertible {
            what: POCKET_NOT_BAKED,
            value: "1".into()
        })
    );
}

#[test]
fn a_through_sketch_cutout_alone_is_not_a_pocket() {
    let fp = sketched_cutout(signex_sketch::attr::BoardCutoutAttr::default());
    let refused_as_pocket = matches!(
        board_footprint(&fp, &mut UuidV7Ids),
        Err(FootprintResolveError::Unconvertible { what, .. }) if what == POCKET_NOT_BAKED
    );
    assert!(!refused_as_pocket);
}

/// #3301 nits, now that cutouts are placed (#3201): a pocket with no depth
/// yet is carried as a pocket with no depth (every output names it and
/// leaves it out), and a through cutout that kept a bottom side or a depth
/// is carried as a plain through cutout.
#[test]
fn a_cutout_is_a_pocket_by_not_being_through() {
    let cutout = |through: bool, depth_mm, side| FpCutout {
        boundary: rectangle(),
        edge_radius_mm: 0.0,
        through,
        depth_mm,
        side,
    };
    let mut fp = library(Vec::new());
    fp.cutouts = vec![
        cutout(false, None, PocketSide::Top),
        cutout(true, Some(0.4), PocketSide::Bottom),
    ];
    let board = board_footprint(&fp, &mut UuidV7Ids).unwrap();
    let kept = |c: &PcbCutout| (c.through, c.depth, c.side);
    assert_eq!(kept(&board.cutouts[0]), (false, None, PocketSide::Top));
    assert_eq!(kept(&board.cutouts[1]), (true, None, PocketSide::Top));
}

/// A cutout corner or depth that is not a number is refused, not placed.
#[test]
fn a_cutout_value_that_is_not_a_number_is_refused() {
    let mut fp = library(Vec::new());
    fp.cutouts = vec![FpCutout {
        boundary: Polygon::new(vec![[0.0, 0.0], [f64::NAN, 0.0], [1.0, 1.0]]),
        edge_radius_mm: 0.0,
        through: true,
        depth_mm: None,
        side: PocketSide::Top,
    }];
    assert!(matches!(
        board_footprint(&fp, &mut UuidV7Ids),
        Err(FootprintResolveError::Unconvertible {
            what: "footprint cutout value that is not a number",
            ..
        })
    ));
}

#[test]
fn the_board_footprint_is_top_side_at_the_origin_with_empty_texts() {
    let lib = library(vec![pad("1", PadKind::Smd, PadShape::Rect, &["F.Cu"])]);
    let board = board_footprint(&lib, &mut UuidV7Ids).unwrap();
    assert_eq!(board.footprint_id, "SOT-23");
    assert_eq!(board.layer, "TopCopper");
    assert_eq!(
        (board.position, board.rotation),
        (Point { x: 0.0, y: 0.0 }, 0.0)
    );
    assert_eq!((board.schematic_link, board.library_ref), (None, None));
    let texts: Vec<_> = board
        .properties
        .iter()
        .map(|p| (p.key.as_str(), p.value.as_str(), p.layer.as_deref()))
        .collect();
    assert_eq!(
        texts,
        [
            ("Reference", "", Some("TopSilkscreen")),
            ("Value", "", Some("TopFab"))
        ]
    );
    assert_ne!(board.uuid, lib.uuid, "each placement gets its own uuid");
    let again = board_footprint(&lib, &mut UuidV7Ids).unwrap();
    assert_ne!(again.pads[0].uuid, board.pads[0].uuid);
}

#[test]
fn pad_settings_the_board_cannot_hold_are_refused() {
    use signex_sketch::attr::{ElectricalType, PadFeature, TestpointFlags};
    type Set = fn(&mut Pad);
    let cases: [(&str, Set); 9] = [
        ("pad tented on top", |p| p.mask_tented_top = true),
        ("pad tented on bottom", |p| p.mask_tented_bottom = true),
        ("pad without paste on top", |p| p.paste_enabled_top = false),
        ("pad without paste on bottom", |p| {
            p.paste_enabled_bottom = false
        }),
        ("pad without thermal relief", |p| p.thermal_relief = false),
        ("pad top feature", |p| {
            p.feature_top = PadFeature::Counterbore
        }),
        ("pad bottom feature", |p| {
            p.feature_bottom = PadFeature::Countersink
        }),
        ("pad test point", |p| {
            p.testpoint = TestpointFlags {
                top_fab: true,
                ..TestpointFlags::default()
            }
        }),
        ("pad electrical type", |p| {
            p.electrical_type = ElectricalType::Source
        }),
    ];
    for (what, set) in cases {
        let mut p = pad("7", PadKind::Smd, PadShape::Rect, &["F.Cu"]);
        set(&mut p);
        assert_eq!(
            convert_one(p),
            Err(FootprintResolveError::Unconvertible {
                what,
                value: "7".into()
            })
        );
    }
}

#[test]
fn margins_are_not_carried_and_do_not_refuse() {
    let mut p = pad("1", PadKind::Smd, PadShape::Rect, &["F.Cu"]);
    p.solder_mask_margin = Some(0.05);
    p.paste_margin = Some(-0.02);
    p.mask_margin_top = Some(0.1);
    p.paste_margin_bottom = Some(0.1);
    assert!(convert_one(p).is_ok());
}

#[test]
fn a_non_zero_anchor_is_refused() {
    let mut anchor = library(Vec::new());
    anchor.anchor = [0.5, 0.0];
    assert_eq!(
        board_footprint(&anchor, &mut UuidV7Ids),
        Err(FootprintResolveError::Unconvertible {
            what: "footprint anchor",
            value: "[0.5, 0.0]".into()
        })
    );
}

/// Maintainer decision (Caner, 2026-11-09): a 3D body or STEP model is not
/// copied to the board and does not refuse the footprint; the board reaches
/// it through `library_ref`.
#[test]
fn a_3d_body_and_a_step_model_convert_without_being_copied() {
    let mut fp = library(vec![pad("1", PadKind::Smd, PadShape::Rect, &["F.Cu"])]);
    fp.body_3d.height_mm = 2.5;
    fp.step_attachment = Some(StepAttachment {
        content_hash: "ab".into(),
        filename: "SOT-23.step".into(),
        offset_xyz: [0.0; 3],
        rotation_xyz: [0.0; 3],
    });
    let plain = board_footprint(
        &library(vec![pad("1", PadKind::Smd, PadShape::Rect, &["F.Cu"])]),
        &mut UuidV7Ids,
    )
    .unwrap();
    let board = board_footprint(&fp, &mut UuidV7Ids).unwrap();
    assert_eq!(board.pads.len(), 1);
    assert_eq!(
        (&board.graphics, &board.properties, &board.footprint_id),
        (&plain.graphics, &plain.properties, &plain.footprint_id),
        "nothing of the 3D model is copied into the board footprint"
    );
    assert!(board.unknown.is_empty() && board.unknown_columns.is_empty());
}

/// A preview draws what the board holds of every pad (#2348): a pad setting
/// that leaves the copper alone does not hide it, a feature the board refuses
/// does not hide the other pads, and a pad the board cannot hold is named.
#[test]
fn a_drawn_footprint_keeps_every_pad_the_board_can_hold() {
    let mut tented = pad("1", PadKind::Smd, PadShape::Rect, &["F.Cu"]);
    tented.mask_tented_top = true;
    let chamfered = PadShape::Chamfered {
        chamfer_ratio: 0.2,
        corners: ChamferedCorners::all(),
    };
    let mut fp = library(vec![
        tented.clone(),
        pad("2", PadKind::Smd, chamfered, &["F.Cu"]),
        pad("3", PadKind::Tht, PadShape::Round, &["*.Cu"]),
    ]);
    fp.cutouts.push(FpCutout {
        boundary: Polygon::default(),
        edge_radius_mm: 0.0,
        through: true,
        depth_mm: None,
        side: Default::default(),
    });
    assert!(
        board_footprint(&fp, &mut UuidV7Ids).is_err(),
        "the board refuses to place it"
    );

    let drawn = drawn_board_footprint(&fp, &mut UuidV7Ids);
    let numbers: Vec<&str> = drawn
        .footprint
        .pads
        .iter()
        .map(|p| p.number.as_str())
        .collect();
    assert_eq!(numbers, ["1", "3"]);
    assert_eq!(drawn.unheld_pads, [1]);
    assert!(drawn.footprint.graphics.is_empty());
    let mut held = tented;
    held.mask_tented_top = false;
    let placed = convert_one(held).unwrap();
    let preview = &drawn.footprint.pads[0];
    assert_eq!(
        (
            preview.shape,
            preview.position,
            preview.size,
            preview.rotation
        ),
        (placed.shape, placed.position, placed.size, placed.rotation),
        "the same copper the board places"
    );
    assert_eq!(preview.layers, placed.layers);
}

#[test]
fn the_type_height_and_description_come_to_the_board() {
    let mut fp = library(vec![pad("1", PadKind::Smd, PadShape::Rect, &["F.Cu"])]);
    fp.component_type = ComponentType::Mechanical;
    fp.height_mm = Some(1.8);
    fp.description = "Standoff M3".into();
    let board = board_footprint(&fp, &mut UuidV7Ids).unwrap();
    assert_eq!(
        *board.component,
        pcb::ComponentAttributes {
            component_type: pcb::ComponentType::Mechanical,
            height_mm: 1.8,
            description: "Standoff M3".into(),
            ..pcb::ComponentAttributes::default()
        }
    );
}

#[test]
fn a_negative_library_height_is_left_unset() {
    let mut fp = library(vec![pad("1", PadKind::Smd, PadShape::Rect, &["F.Cu"])]);
    fp.height_mm = Some(-2.0);
    assert_eq!(
        board_footprint(&fp, &mut UuidV7Ids)
            .unwrap()
            .component
            .height_mm,
        0.0
    );
}

/// Mockup row 124: the generated strokes reach the board's top layers.
#[test]
fn generated_strokes_are_placed_on_the_top_silk_and_fab() {
    let stroke = |width| {
        let kind = FpGraphicKind::Line {
            from: [0.0, 0.0],
            to: [1.0, 0.0],
        };
        FpGraphic::drawn(kind, width, false)
    };
    let mut fp = library(vec![pad("1", PadKind::Smd, PadShape::Rect, &["F.Cu"])]);
    fp.generated.silk = vec![stroke(0.12)];
    fp.generated.assembly = vec![stroke(0.1)];
    let board = board_footprint(&fp, &mut UuidV7Ids).unwrap();
    let layer_of = |width: f64| {
        let graphic = board.graphics.iter().find(|g| g.width == width).unwrap();
        graphic.layer.clone()
    };
    let token = |layer| pcb_layer_token(PcbLayer::Technical(layer));
    assert_eq!(layer_of(0.12), token(TechnicalLayer::SilkscreenTop));
    assert_eq!(layer_of(0.1), token(TechnicalLayer::FabTop));
}

/// #2593: a pad's own thermal relief values are carried to the board pad,
/// where a pour connecting to it reads them.
#[test]
fn a_pads_own_thermal_relief_values_are_carried() {
    use signex_types::pad_thermal::PadThermal;
    let mut tht = pad("1", PadKind::Tht, PadShape::Round, &["*.Cu", "*.Mask"]);
    tht.drill = Some(Drill {
        diameter: 0.8,
        slot_length: None,
    });
    tht.thermal = PadThermal {
        air_gap: Some(0.4),
        spoke_width: None,
        spokes: Some(2),
    };
    assert_eq!(convert_one(tht.clone()).unwrap().thermal, tht.thermal);
}

/// A library pad whose thermal value the board file cannot store (under
/// 1 nm) is refused as it is placed, naming the pad and the value, rather
/// than placed and then refused by every save of the board.
#[test]
fn a_thermal_value_the_board_cannot_store_is_refused_naming_the_pad() {
    let mut tiny = pad("3", PadKind::Smd, PadShape::Rect, &["F.Cu"]);
    tiny.thermal.air_gap = Some(4e-7);
    let refused = convert_one(tiny).unwrap_err();
    let FootprintResolveError::Unconvertible { what, value } = &refused else {
        panic!("{refused:?}");
    };
    assert_eq!(*what, "air_gap");
    assert!(value.starts_with("pad 3:"), "{value}");
    let mut fine = pad("4", PadKind::Smd, PadShape::Rect, &["F.Cu"]);
    fine.thermal.air_gap = Some(0.3);
    assert_eq!(convert_one(fine).unwrap().thermal.air_gap, Some(0.3));
}

fn layer_line(layer: &str) -> FpLayerGraphic {
    FpLayerGraphic {
        layer: LayerId::new(layer),
        graphic: FpGraphic::drawn(
            FpGraphicKind::Line {
                from: [-1.0, 1.5],
                to: [1.0, 1.5],
            },
            0.1,
            false,
        ),
    }
}

/// #3133: a graphic on a mechanical, assembly or documentation layer lands
/// on that board layer, after the silkscreen and fab and before the
/// courtyard.
#[test]
fn graphics_on_other_layers_land_on_the_same_board_layers() {
    let mut fp = library(Vec::new());
    fp.silk_f = vec![layer_line("unused").graphic];
    fp.layer_graphics = [
        "Mechanical1",
        "TopAssembly",
        "BottomAssembly",
        "Mechanical13",
        "Notes",
    ]
    .map(layer_line)
    .to_vec();
    fp.layer_graphics[1].graphic.filled = true;
    fp.courtyard = Polygon::new(vec![[-2.0, -2.0], [2.0, -2.0], [2.0, 2.0]]);
    let board = board_footprint(&fp, &mut UuidV7Ids).unwrap();
    let layers: Vec<_> = board.graphics.iter().map(|g| g.layer.as_str()).collect();
    assert_eq!(
        layers,
        [
            "TopSilkscreen",
            "Mechanical1",
            "TopAssembly",
            "BottomAssembly",
            "Mechanical13",
            "Notes",
            "TopCourtyard",
        ]
    );
    let mech = &board.graphics[1];
    assert_eq!(mech.graphic_type, "line");
    assert_eq!(mech.start, Some(Point { x: -1.0, y: 1.5 }));
    assert_eq!(mech.width, 0.1);
    assert_eq!(board.graphics[2].fill, "solid");
}

/// A layer id the board does not know, and a copper layer, refuse the
/// footprint naming the layer: nothing is placed without its graphics.
#[test]
fn a_graphic_on_an_unknown_or_copper_layer_is_refused_naming_it() {
    for (layer, expected) in [
        ("Mechanical40", "footprint graphic layer"),
        ("F.Fab", "footprint graphic layer"),
        ("TopCopper", "footprint graphic on a copper layer"),
        ("Inner2Copper", "footprint graphic on a copper layer"),
    ] {
        let mut fp = library(Vec::new());
        fp.layer_graphics = vec![layer_line(layer)];
        match board_footprint(&fp, &mut UuidV7Ids) {
            Err(FootprintResolveError::Unconvertible { what, value }) => {
                assert_eq!((what, value.as_str()), (expected, layer));
            }
            other => panic!("{layer}: {other:?}"),
        }
    }
}

/// Placement names the mechanical layers a board's layer table lacks, each
/// once; technical layers are on every board and never named.
#[test]
fn the_mechanical_layers_a_board_does_not_list_are_named_once() {
    let mut fp = library(Vec::new());
    fp.layer_graphics = [
        "Mechanical13",
        "Mechanical1",
        "TopAssembly",
        "Mechanical13",
        "Mechanical2",
    ]
    .map(layer_line)
    .to_vec();
    let board = board_footprint(&fp, &mut UuidV7Ids).unwrap();
    let def = |id: u8, name: &str| LayerDef {
        id,
        name: name.into(),
        layer_type: String::new(),
        display_name: String::new(),
    };
    let listed = [def(0, "TopCopper"), def(1, "Mechanical1")];
    let missing: Vec<u8> = unlisted_mechanical_layers(&board, &listed)
        .into_iter()
        .map(MechanicalLayer::index)
        .collect();
    assert_eq!(missing, [2, 13]);
    let all = [
        def(0, "Mechanical1"),
        def(1, "Mechanical2"),
        def(2, "Mechanical13"),
    ];
    assert!(unlisted_mechanical_layers(&board, &all).is_empty());
}
