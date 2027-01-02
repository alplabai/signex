use signex_types::pcb::{PadShape, Point};
use signex_types::pcb_layer::CopperLayer;
use uuid::Uuid;

use super::*;
use crate::pcb::BoardCommand;
use crate::pcb::tests::{FP_A, SEG_1, SEG_2, VIA_1, board, id};

const PAD_A1: &str = "00000000-0000-0000-0000-0000000000a1";

fn run(board: &mut signex_types::pcb::PcbBoard, command: Option<BoardCommand>) {
    command.expect("a change").apply(board).expect("applies");
}

#[test]
fn moving_the_location_moves_every_track_by_one_step() {
    let mut b = board();
    let tracks = [id(SEG_1), id(SEG_2)];
    let corner = track_location(b.segments.iter().take(2)).unwrap();
    assert_eq!(corner, Point::new(0.0, 0.0));
    let command = track_edit_command(&b, &tracks, TrackEdit::LocationX(5.0)).unwrap();
    run(&mut b, command);
    assert_eq!(b.segments[0].start.x, 5.0);
    assert_eq!(b.segments[0].end.x, 6.0);
    assert_eq!(b.segments[1].start.x, 6.0);
    assert_eq!(b.segments[1].end.x, 7.0);
    assert_eq!(b.segments[2].start.x, 2.0, "an unselected track stays");
}

#[test]
fn an_edit_that_changes_nothing_builds_no_command() {
    let b = board();
    let same = track_edit_command(&b, &[id(SEG_1)], TrackEdit::Layer(CopperLayer::Top));
    assert_eq!(same, Ok(None));
    let gone = track_edit_command(&b, &[Uuid::from_u128(0xdead)], TrackEdit::Width(1.0));
    assert_eq!(gone, Err(PrimitiveEditRefusal::Gone));
    let nan = via_edit_command(&b, &[id(VIA_1)], ViaEdit::X(f64::NAN));
    assert_eq!(nan, Err(PrimitiveEditRefusal::NonFinite));
}

#[test]
fn a_pad_moves_and_turns_on_the_board_through_its_footprint() {
    let mut b = board();
    b.footprints[0].rotation = 90.0;
    b.footprints[0].position = Point::new(10.0, 20.0);
    let pad = [(id(FP_A), id(PAD_A1))];
    let command = pad_edit_command(&b, &pad, &PadEdit::X(12.0)).unwrap();
    run(&mut b, command);
    let fp = &b.footprints[0];
    let world = pcb_geom::pad_world_center(fp, &fp.pads[0]).unwrap().to_mm();
    assert!((world.x - 12.0).abs() < 1e-6, "{world:?}");
    let command = pad_edit_command(&b, &pad, &PadEdit::Rotation(135.0)).unwrap();
    run(&mut b, command);
    let fp = &b.footprints[0];
    assert_eq!(fp.pads[0].rotation, 45.0);
    assert_eq!(
        pcb_geom::pad_world_rotation_deg(fp, &fp.pads[0]).unwrap(),
        135.0
    );
}

#[test]
fn a_pad_of_a_locked_footprint_or_without_a_hole_is_refused() {
    let mut b = board();
    let pad = [(id(FP_A), id(PAD_A1))];
    assert_eq!(
        pad_edit_command(&b, &pad, &PadEdit::HoleSize(0.3)),
        Err(PrimitiveEditRefusal::NoHole("1".into()))
    );
    b.footprints[0].locked = true;
    assert_eq!(
        pad_edit_command(&b, &pad, &PadEdit::Shape(PadShape::Circle)),
        Err(PrimitiveEditRefusal::Locked("U1".into()))
    );
}

#[test]
fn a_pad_of_a_footprint_that_locks_its_primitives_is_refused() {
    let mut b = board();
    let pad = [(id(FP_A), id(PAD_A1))];
    b.footprints[0].component.lock_primitives = true;
    assert_eq!(
        pad_edit_command(&b, &pad, &PadEdit::SizeX(2.0)),
        Err(PrimitiveEditRefusal::PrimitivesLocked("U1".into()))
    );
    b.footprints[0].component.lock_primitives = false;
    assert!(
        pad_edit_command(&b, &pad, &PadEdit::SizeX(2.0))
            .unwrap()
            .is_some()
    );
}

/// #2384: the location is the corner at the bottom left of the screen, the
/// greatest model y, so it reads as the lower-left once Y is shown upward.
#[test]
fn the_location_is_the_lower_left_corner_as_shown() {
    let mut b = board();
    b.segments[0].end = Point::new(1.0, 4.0);
    let corner = track_location(b.segments.iter().take(1)).unwrap();
    assert_eq!(corner, Point::new(0.0, 4.0));
    let command = track_edit_command(&b, &[id(SEG_1)], TrackEdit::LocationY(10.0)).unwrap();
    run(&mut b, command);
    assert_eq!((b.segments[0].start.y, b.segments[0].end.y), (6.0, 10.0));
}

/// #2378: a locked track takes only its unlock; a mask edit is one replace
/// whose inverse puts the old setting back.
#[test]
fn a_locked_track_refuses_edits_but_its_unlock() {
    use signex_types::pcb::MaskExpansion;
    let mut b = board();
    let track = [id(SEG_1)];
    let lock = track_edit_command(&b, &track, TrackEdit::Locked(true)).unwrap();
    run(&mut b, lock);
    assert!(b.segments[0].locked);
    assert_eq!(
        track_edit_command(&b, &track, TrackEdit::Width(1.0)),
        Err(PrimitiveEditRefusal::ItemLocked)
    );
    let unlock = track_edit_command(&b, &track, TrackEdit::Locked(false)).unwrap();
    run(&mut b, unlock);
    let mask = MaskExpansion::Manual { mm: 0.05 };
    let command = track_edit_command(&b, &track, TrackEdit::SolderMask(mask))
        .unwrap()
        .expect("a change");
    let applied = command.apply(&mut b).expect("applies");
    assert_eq!(b.segments[0].attributes.solder_mask, mask);
    applied.inverse.apply(&mut b).expect("undo applies");
    assert_eq!(b.segments[0].attributes.solder_mask, MaskExpansion::Rule);
}

/// #2575: an end cap is one replace whose inverse puts Round back; a
/// locked track refuses it.
#[test]
fn a_track_end_cap_is_one_step_and_a_locked_track_refuses_it() {
    use signex_types::pcb_end_cap::EndCap;
    let mut b = board();
    let track = [id(SEG_1)];
    let command = track_edit_command(&b, &track, TrackEdit::EndCap(EndCap::Square))
        .unwrap()
        .expect("a change");
    let applied = command.apply(&mut b).expect("applies");
    assert_eq!(b.segments[0].attributes.end_cap, EndCap::Square);
    assert_eq!(b.segments[1].attributes.end_cap, EndCap::Round, "one track");
    applied.inverse.apply(&mut b).expect("undo applies");
    assert_eq!(b.segments[0].attributes.end_cap, EndCap::Round);
    let lock = track_edit_command(&b, &track, TrackEdit::Locked(true)).unwrap();
    run(&mut b, lock);
    assert_eq!(
        track_edit_command(&b, &track, TrackEdit::EndCap(EndCap::Flat)),
        Err(PrimitiveEditRefusal::ItemLocked)
    );
}

#[test]
fn via_tenting_and_masks_are_stored_and_a_nan_mask_is_refused() {
    use signex_types::pcb::MaskExpansion;
    let mut b = board();
    let via = [id(VIA_1)];
    // A via with no mask settings is covered (#4469): tenting it changes
    // nothing, opening the top is stored.
    assert_eq!(
        via_edit_command(&b, &via, ViaEdit::TentedBottom(true)),
        Ok(None)
    );
    let open = via_edit_command(&b, &via, ViaEdit::TentedTop(false)).unwrap();
    run(&mut b, open);
    let top = MaskExpansion::Manual { mm: 0.1 };
    let mask = via_edit_command(&b, &via, ViaEdit::SolderMaskTop(top)).unwrap();
    run(&mut b, mask);
    let a = b.vias[0].attributes;
    assert!(a.bottom.tented && !a.top.tented);
    assert_eq!(a.top.expansion, top);
    let nan = MaskExpansion::Manual { mm: f64::NAN };
    assert_eq!(
        via_edit_command(&b, &via, ViaEdit::SolderMaskBottom(nan)),
        Err(PrimitiveEditRefusal::NonFinite)
    );
    let lock = via_edit_command(&b, &via, ViaEdit::Locked(true)).unwrap();
    run(&mut b, lock);
    assert_eq!(
        via_edit_command(&b, &via, ViaEdit::X(3.0)),
        Err(PrimitiveEditRefusal::ItemLocked)
    );
}

/// #2242: each layer's copper is built from its own size, so a per-layer
/// size too small for a trapezoid's delta is refused like the pad's own.
#[test]
fn a_per_layer_size_too_small_for_the_trapezoid_delta_is_refused() {
    use signex_types::pcb::LayerSizes;
    use signex_types::pcb_pad_shape::PadShapeFault;
    let mut b = board();
    let pad = [(id(FP_A), id(PAD_A1))];
    b.footprints[0].pads[0].size = Point::new(1.0, 1.0);
    let trapezoid = PadEdit::Geometry {
        shape: PadShape::Trapezoid,
        trapezoid_delta: Point::new(1.5, 0.0),
        custom_outline: Vec::new(),
    };
    let command = pad_edit_command(&b, &pad, &trapezoid).unwrap();
    run(&mut b, command);
    let narrow_inner = LayerSizes::TopMiddleBottom {
        top: Point::new(1.0, 1.0),
        middle: Point::new(0.5, 1.0),
        bottom: Point::new(1.0, 1.0),
    };
    let refused = Err(PrimitiveEditRefusal::PadShape(PadShapeFault::DeltaTooWide));
    assert_eq!(
        pad_edit_command(&b, &pad, &PadEdit::Sizes(Some(narrow_inner))),
        refused
    );
    let stacked = LayerSizes::TopMiddleBottom {
        top: Point::new(1.0, 1.0),
        middle: Point::new(0.9, 1.0),
        bottom: Point::new(1.0, 1.0),
    };
    let command = pad_edit_command(&b, &pad, &PadEdit::Sizes(Some(stacked))).unwrap();
    run(&mut b, command);
    assert_eq!(
        pad_edit_command(&b, &pad, &PadEdit::LayerSizeX(CopperLayer::Bottom, 0.7)),
        refused
    );
}

/// #2593: a pad's own thermal relief values are set one by one, back to the
/// pour with `Some(None)`, and a value no pour can use is refused.
#[test]
fn a_pad_takes_its_own_thermal_relief_values_and_refuses_unusable_ones() {
    use signex_types::pad_thermal::{PadThermal, PadThermalFault};
    let mut b = board();
    let pad = [(id(FP_A), id(PAD_A1))];
    let set = PadEdit::Thermal {
        air_gap: Some(Some(0.3)),
        spoke_width: None,
        spokes: Some(Some(2)),
    };
    let command = pad_edit_command(&b, &pad, &set).unwrap();
    run(&mut b, command);
    let want = PadThermal {
        air_gap: Some(0.3),
        spokes: Some(2),
        ..PadThermal::RULE
    };
    assert_eq!(b.footprints[0].pads[0].thermal, want);
    let back = PadEdit::Thermal {
        air_gap: Some(None),
        spoke_width: None,
        spokes: None,
    };
    let command = pad_edit_command(&b, &pad, &back).unwrap();
    run(&mut b, command);
    assert_eq!(b.footprints[0].pads[0].thermal.air_gap, None);
    assert_eq!(
        b.footprints[0].pads[0].thermal.spokes,
        Some(2),
        "left as it was"
    );
    let too_many = PadEdit::Thermal {
        air_gap: None,
        spoke_width: None,
        spokes: Some(Some(9)),
    };
    assert_eq!(
        pad_edit_command(&b, &pad, &too_many),
        Err(PrimitiveEditRefusal::PadThermal(PadThermalFault::Spokes))
    );
}

/// #3228: Manual starts at the value the rule gives the pad, a typed value
/// replaces it, Rule drops it again, and a value the file cannot store is
/// refused. Each is one command.
#[test]
fn a_pads_own_mask_expansion_starts_at_the_rule_and_goes_back_to_it() {
    use signex_types::pcb_pad_mask::{MaskKind, MaskValue};
    let mut b = board();
    b.options.mask_expansion.paste = MaskValue::Percent { pct: -40.0 };
    let pad = [(id(FP_A), id(PAD_A1))];
    let manual = PadEdit::MaskManual(MaskKind::Paste);
    let command = pad_edit_command(&b, &pad, &manual).unwrap();
    run(&mut b, command);
    assert_eq!(
        b.footprints[0].pads[0].mask.paste,
        Some(MaskValue::Percent { pct: -40.0 })
    );
    assert_eq!(b.footprints[0].pads[0].mask.solder, None, "solder kept");
    let typed = PadEdit::Mask(MaskKind::Paste, Some(MaskValue::Percent { pct: -20.0 }));
    let command = pad_edit_command(&b, &pad, &typed).unwrap();
    run(&mut b, command);
    let pad_now = &b.footprints[0].pads[0];
    assert_eq!(
        b.pad_mask_value(pad_now, MaskKind::Paste),
        MaskValue::Percent { pct: -20.0 }
    );
    assert_eq!(
        pad_edit_command(&b, &pad, &manual),
        Ok(None),
        "already manual: no step"
    );
    let rule = PadEdit::Mask(MaskKind::Paste, None);
    let command = pad_edit_command(&b, &pad, &rule).unwrap();
    run(&mut b, command);
    assert!(b.footprints[0].pads[0].mask.is_rule());
    let bad = PadEdit::Mask(MaskKind::Solder, Some(MaskValue::Percent { pct: 300.0 }));
    assert_eq!(
        pad_edit_command(&b, &pad, &bad),
        Err(PrimitiveEditRefusal::PadMask)
    );
}
