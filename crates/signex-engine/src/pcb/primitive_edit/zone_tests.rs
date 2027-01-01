//! #2393 — area fields: one replace per edit, a keepout keeps its kind of
//! layer and has no net, a pour's clearance is never negative.

use signex_types::pcb::{NetDef, PcbBoard};
use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};
use signex_types::zone_keepout::KEEPOUT_FILL;
use signex_types::zone_pour::POUR_FILL;

use super::*;
use crate::pcb::tests::{ZONE_1, board, id};

fn with_fill(fill: &str) -> PcbBoard {
    let mut b = board();
    b.zones[0].fill_type = fill.into();
    b.nets.push(NetDef {
        number: 4,
        name: "GND".into(),
    });
    b
}

fn edit(b: &mut PcbBoard, e: ZoneEdit) -> Result<bool, PrimitiveEditRefusal> {
    let command = zone_edit_command(b, &[id(ZONE_1)], e)?;
    let changed = command.is_some();
    if let Some(command) = command {
        command.apply(b).expect("applies");
    }
    Ok(changed)
}

#[test]
fn a_copper_area_takes_a_net_with_its_name_and_a_copper_layer() {
    let mut b = with_fill("solid");
    assert_eq!(edit(&mut b, ZoneEdit::Net(4)), Ok(true));
    assert_eq!((b.zones[0].net, b.zones[0].net_name.as_str()), (4, "GND"));
    assert_eq!(
        edit(&mut b, ZoneEdit::Layer(PcbLayer::Copper(CopperLayer::Top))),
        Ok(true)
    );
    assert_eq!(b.zones[0].layer, "TopCopper");
    let keepout_layer = PcbLayer::Technical(TechnicalLayer::KeepoutTop);
    assert_eq!(
        edit(&mut b, ZoneEdit::Layer(keepout_layer)),
        Err(PrimitiveEditRefusal::LayerNotAllowed)
    );
    assert_eq!(
        edit(&mut b, ZoneEdit::Clearance(0.3)),
        Ok(false),
        "only a pour has a clearance"
    );
}

/// #4380: a pour's own edge clearance is set from 0 and cleared; a
/// negative or non-finite one is refused, and other areas have none.
#[test]
fn a_pours_edge_clearance_is_set_and_cleared() {
    let mut b = with_fill(POUR_FILL);
    assert_eq!(edit(&mut b, ZoneEdit::EdgeClearance(Some(0.5))), Ok(true));
    assert_eq!(b.zones[0].edge_clearance, Some(0.5));
    assert_eq!(edit(&mut b, ZoneEdit::EdgeClearance(Some(0.0))), Ok(true));
    assert_eq!(b.zones[0].edge_clearance, Some(0.0), "0 is a value");
    assert_eq!(
        edit(&mut b, ZoneEdit::EdgeClearance(Some(-0.1))),
        Err(PrimitiveEditRefusal::Negative)
    );
    for bad in [f64::INFINITY, f64::NAN] {
        assert_eq!(
            edit(&mut b, ZoneEdit::EdgeClearance(Some(bad))),
            Err(PrimitiveEditRefusal::NonFinite),
            "{bad}"
        );
    }
    assert_eq!(
        edit(&mut b, ZoneEdit::EdgeClearance(Some(2.0e6))),
        Err(PrimitiveEditRefusal::TooLarge),
        "2 km: the geometry holds 1 km"
    );
    assert_eq!(
        b.zones[0].edge_clearance,
        Some(0.0),
        "a refusal changes nothing"
    );
    assert_eq!(edit(&mut b, ZoneEdit::EdgeClearance(None)), Ok(true));
    assert_eq!(b.zones[0].edge_clearance, None);
    let mut solid = with_fill("solid");
    assert_eq!(
        edit(&mut solid, ZoneEdit::EdgeClearance(Some(0.5))),
        Ok(false),
        "only a pour keeps an edge clearance"
    );
}

#[test]
fn a_keepout_has_no_net_and_may_sit_on_a_keep_out_layer() {
    let mut b = with_fill(KEEPOUT_FILL);
    assert_eq!(edit(&mut b, ZoneEdit::Net(4)), Ok(false));
    let keepout_layer = PcbLayer::Technical(TechnicalLayer::KeepoutTop);
    assert_eq!(edit(&mut b, ZoneEdit::Layer(keepout_layer)), Ok(true));
}

/// #4355: a keepout takes what it keeps out as one step; all copper is
/// kept as no set; a set with no kind is refused; another area ignores it.
#[test]
fn a_keepout_takes_its_kinds_and_refuses_an_empty_set() {
    use signex_types::sketch::attr::KeepoutKinds;
    let vias = KeepoutKinds {
        no_vias: true,
        ..KeepoutKinds::default()
    };
    let mut b = with_fill(KEEPOUT_FILL);
    assert_eq!(edit(&mut b, ZoneEdit::KeepoutKinds(vias)), Ok(true));
    assert_eq!(b.zones[0].keepout_forbids, Some(vias));
    assert_eq!(
        edit(&mut b, ZoneEdit::KeepoutKinds(KeepoutKinds::default())),
        Err(PrimitiveEditRefusal::NoKeepoutKind)
    );
    assert_eq!(b.zones[0].keepout_forbids, Some(vias));
    assert_eq!(
        edit(&mut b, ZoneEdit::KeepoutKinds(KeepoutKinds::ALL_COPPER)),
        Ok(true)
    );
    assert_eq!(b.zones[0].keepout_forbids, None);

    let mut region = with_fill("solid");
    assert_eq!(edit(&mut region, ZoneEdit::KeepoutKinds(vias)), Ok(false));
    assert_eq!(region.zones[0].keepout_forbids, None);
}

/// #4357 review: ticking No Vias on a vias-only and a tracks-only keepout
/// together sets vias on each own set and touches no other kind; clearing
/// the last kind of one of them is refused for all.
#[test]
fn one_kind_ticked_on_keepouts_of_differing_sets_changes_only_that_kind() {
    use signex_types::sketch::attr::KeepoutKinds;
    let vias = KeepoutKinds {
        no_vias: true,
        ..KeepoutKinds::default()
    };
    let tracks = KeepoutKinds {
        no_routing: true,
        ..KeepoutKinds::default()
    };
    let mut b = with_fill(KEEPOUT_FILL);
    b.zones[0].keepout_forbids = Some(vias);
    let other = uuid::Uuid::from_u128(0x4357);
    let mut second = b.zones[0].clone();
    second.uuid = other;
    second.keepout_forbids = Some(tracks);
    b.zones.push(second);
    let both = [id(ZONE_1), other];
    let toggled = |b: &mut PcbBoard, name, on| {
        let edit = ZoneEdit::KeepoutKind { name, on };
        let command = zone_edit_command(b, &both, edit)?;
        if let Some(command) = command {
            command.apply(b).expect("applies");
        }
        Ok::<_, PrimitiveEditRefusal>(())
    };

    assert_eq!(toggled(&mut b, "vias", true), Ok(()));
    assert_eq!(b.zones[0].keepout_forbids, Some(vias));
    let tracks_and_vias = KeepoutKinds {
        no_vias: true,
        ..tracks
    };
    assert_eq!(b.zones[1].keepout_forbids, Some(tracks_and_vias));

    assert_eq!(
        toggled(&mut b, "vias", false),
        Err(PrimitiveEditRefusal::NoKeepoutKind),
        "the vias-only keepout would keep nothing out"
    );
    assert_eq!(b.zones[1].keepout_forbids, Some(tracks_and_vias));
}

#[test]
fn a_pour_takes_a_clearance_and_minimum_width_never_below_zero() {
    let mut b = with_fill(POUR_FILL);
    assert_eq!(edit(&mut b, ZoneEdit::Clearance(0.3)), Ok(true));
    assert_eq!(edit(&mut b, ZoneEdit::MinThickness(0.2)), Ok(true));
    assert_eq!((b.zones[0].clearance, b.zones[0].min_thickness), (0.3, 0.2));
    assert_eq!(
        edit(&mut b, ZoneEdit::Clearance(-1.0)),
        Err(PrimitiveEditRefusal::Negative)
    );
    assert_eq!(
        edit(&mut b, ZoneEdit::MinThickness(f64::NAN)),
        Err(PrimitiveEditRefusal::NonFinite)
    );
}

/// #4371: a pour takes a neck width in one replace, never below zero; other
/// areas have none and are left as they are.
#[test]
fn a_pour_takes_a_neck_width_in_one_replace() {
    let mut b = with_fill(POUR_FILL);
    assert_eq!(edit(&mut b, ZoneEdit::NeckWidth(0.2)), Ok(true));
    assert_eq!(b.zones[0].neck_width, 0.2);
    assert_eq!(
        edit(&mut b, ZoneEdit::NeckWidth(-0.1)),
        Err(PrimitiveEditRefusal::Negative)
    );
    assert_eq!(
        edit(&mut b, ZoneEdit::NeckWidth(f64::NAN)),
        Err(PrimitiveEditRefusal::NonFinite)
    );
    let mut solid = with_fill("solid");
    assert_eq!(edit(&mut solid, ZoneEdit::NeckWidth(0.2)), Ok(false));
}

/// #2216: a pour takes a whole-number priority and its island rules; other
/// areas have none and are left as they are.
#[test]
fn a_pour_takes_a_priority_and_island_rules() {
    let mut b = with_fill(POUR_FILL);
    assert_eq!(edit(&mut b, ZoneEdit::Priority(3.0)), Ok(true));
    assert_eq!(edit(&mut b, ZoneEdit::MinIslandArea(2.5)), Ok(true));
    assert_eq!(edit(&mut b, ZoneEdit::RemoveDeadIslands(true)), Ok(true));
    let zone = &b.zones[0];
    assert_eq!(
        (
            zone.priority,
            zone.min_island_area,
            zone.remove_dead_islands
        ),
        (3, 2.5, true)
    );
    assert_eq!(
        edit(&mut b, ZoneEdit::Priority(1.5)),
        Err(PrimitiveEditRefusal::NotWhole)
    );
    assert_eq!(
        edit(&mut b, ZoneEdit::Priority(-1.0)),
        Err(PrimitiveEditRefusal::Negative)
    );
    assert_eq!(
        edit(&mut b, ZoneEdit::MinIslandArea(-0.5)),
        Err(PrimitiveEditRefusal::Negative)
    );
    let mut solid = with_fill("solid");
    assert_eq!(edit(&mut solid, ZoneEdit::Priority(2.0)), Ok(false));
    assert_eq!(
        edit(&mut solid, ZoneEdit::RemoveDeadIslands(true)),
        Ok(false)
    );
}

/// #2523: Shelve is one replace and its exact inverse undoes it; a fill,
/// region or keepout has nothing to shelve.
#[test]
fn a_pour_is_shelved_in_one_step_and_undone_exactly() {
    let b = with_fill(POUR_FILL);
    let command = zone_edit_command(&b, &[id(ZONE_1)], ZoneEdit::Shelved(true))
        .expect("allowed")
        .expect("a change");
    let mut engine = crate::pcb::BoardEngine::new(b.clone(), 1);
    engine.execute(command).expect("applies");
    assert!(engine.board().zones[0].is_shelved_pour());
    assert_eq!(
        zone_edit_command(engine.board(), &[id(ZONE_1)], ZoneEdit::Shelved(true)),
        Ok(None),
        "shelving a shelved pour changes nothing"
    );
    engine.undo().expect("undo").expect("a step");
    assert_eq!(
        engine.board().zones,
        b.zones,
        "the inverse restores the board"
    );

    let mut solid = with_fill("solid");
    assert_eq!(edit(&mut solid, ZoneEdit::Shelved(true)), Ok(false));
    let mut keepout = with_fill(KEEPOUT_FILL);
    assert_eq!(edit(&mut keepout, ZoneEdit::Shelved(true)), Ok(false));
}

/// #2506: Unfill is one replace and its exact inverse undoes it; the pour
/// keeps its outline and is not shelved; a fill, region or keepout has
/// nothing to unfill.
#[test]
fn a_pour_is_unfilled_in_one_step_and_undone_exactly() {
    let b = with_fill(POUR_FILL);
    let command = zone_edit_command(&b, &[id(ZONE_1)], ZoneEdit::Unfilled(true))
        .expect("allowed")
        .expect("a change");
    let mut engine = crate::pcb::BoardEngine::new(b.clone(), 1);
    engine.execute(command).expect("applies");
    let zone = &engine.board().zones[0];
    assert!(zone.is_unfilled_pour() && !zone.is_shelved_pour());
    assert_eq!(zone.outline, b.zones[0].outline, "the outline stays");
    assert_eq!(
        zone_edit_command(engine.board(), &[id(ZONE_1)], ZoneEdit::Unfilled(true)),
        Ok(None),
        "unfilling an unfilled pour changes nothing"
    );
    engine.undo().expect("undo").expect("a step");
    assert_eq!(
        engine.board().zones,
        b.zones,
        "the inverse restores the board"
    );

    let mut solid = with_fill("solid");
    assert_eq!(edit(&mut solid, ZoneEdit::Unfilled(true)), Ok(false));
    let mut keepout = with_fill(KEEPOUT_FILL);
    assert_eq!(edit(&mut keepout, ZoneEdit::Unfilled(true)), Ok(false));
    let mut shelved = with_fill(POUR_FILL);
    shelved.zones[0].shelved = true;
    assert_eq!(
        edit(&mut shelved, ZoneEdit::Unfilled(true)),
        Ok(false),
        "a shelved pour has nothing to unfill"
    );
}

/// #2578 / #2579: a pour's corners, fill mode and hatch are set together as
/// one replace, undone exactly; a negative size is refused and nothing
/// moves; a fill, region or keepout has none.
#[test]
fn a_pours_corners_and_hatch_are_one_step_and_undone_exactly() {
    use signex_types::zone_pour_shape::{PourCorners, PourFillMode};
    let b = with_fill(POUR_FILL);
    let edits = [
        ZoneEdit::Corners(PourCorners::Rounded),
        ZoneEdit::CornerSize(0.5),
        ZoneEdit::FillMode(PourFillMode::Hatched),
        ZoneEdit::HatchWidth(0.3),
        ZoneEdit::HatchGap(0.6),
    ];
    let command = zone_edits_command(&b, &[id(ZONE_1)], &edits)
        .expect("allowed")
        .expect("a change");
    let mut engine = crate::pcb::BoardEngine::new(b.clone(), 1);
    engine.execute(command).expect("applies");
    let zone = &engine.board().zones[0];
    assert_eq!(
        (zone.corners, zone.corner_size, zone.fill_mode),
        (PourCorners::Rounded, 0.5, PourFillMode::Hatched)
    );
    assert_eq!((zone.hatch_width, zone.hatch_gap), (0.3, 0.6));
    engine.undo().expect("undo").expect("one step");
    assert_eq!(
        engine.board().zones,
        b.zones,
        "the inverse restores all five"
    );

    for bad in [
        ZoneEdit::CornerSize(-0.1),
        ZoneEdit::HatchWidth(-1.0),
        ZoneEdit::HatchGap(-1.0),
    ] {
        let refused = zone_edits_command(
            &b,
            &[id(ZONE_1)],
            &[ZoneEdit::Corners(PourCorners::Chamfer), bad],
        );
        assert_eq!(refused, Err(PrimitiveEditRefusal::Negative), "{bad:?}");
    }
    let mut nan = b.clone();
    assert_eq!(
        edit(&mut nan, ZoneEdit::CornerSize(f64::NAN)),
        Err(PrimitiveEditRefusal::NonFinite)
    );

    let mut solid = with_fill("solid");
    assert_eq!(
        edit(&mut solid, ZoneEdit::Corners(PourCorners::Chamfer)),
        Ok(false)
    );
    assert_eq!(
        edit(&mut solid, ZoneEdit::FillMode(PourFillMode::Hatched)),
        Ok(false)
    );
    let mut keepout = with_fill(KEEPOUT_FILL);
    assert_eq!(edit(&mut keepout, ZoneEdit::HatchWidth(0.3)), Ok(false));
}

/// #2580: Thermal Relief on seeds a gap and spoke width that are no length
/// with the defaults; the width and gap are lengths above 0; a fill, region
/// or keepout has no relief.
#[test]
fn a_pour_switches_thermal_relief_and_takes_a_spoke_width_and_air_gap() {
    use signex_types::pcb::{PCB_THERMAL_BRIDGE_MM, PCB_THERMAL_GAP_MM};
    let mut b = with_fill(POUR_FILL);
    b.zones[0].thermal_gap = 0.0;
    b.zones[0].thermal_width = 0.0;
    assert_eq!(edit(&mut b, ZoneEdit::ThermalRelief(true)), Ok(true));
    let zone = &b.zones[0];
    assert!(zone.thermal_relief);
    assert_eq!(
        (zone.thermal_gap, zone.thermal_width),
        (PCB_THERMAL_GAP_MM, PCB_THERMAL_BRIDGE_MM)
    );
    assert_eq!(edit(&mut b, ZoneEdit::ThermalSpokeWidth(0.4)), Ok(true));
    assert_eq!(edit(&mut b, ZoneEdit::ThermalAirGap(0.3)), Ok(true));
    assert_eq!(
        (b.zones[0].thermal_width, b.zones[0].thermal_gap),
        (0.4, 0.3)
    );
    assert_eq!(edit(&mut b, ZoneEdit::ThermalRelief(false)), Ok(true));
    assert_eq!(
        (b.zones[0].thermal_width, b.zones[0].thermal_gap),
        (0.4, 0.3),
        "off keeps the width and gap"
    );
    for bad in [0.0, -0.1] {
        assert_eq!(
            edit(&mut b, ZoneEdit::ThermalAirGap(bad)),
            Err(PrimitiveEditRefusal::NotPositive)
        );
    }
    assert_eq!(
        edit(&mut b, ZoneEdit::ThermalSpokeWidth(f64::NAN)),
        Err(PrimitiveEditRefusal::NonFinite)
    );
    let mut solid = with_fill("solid");
    assert_eq!(edit(&mut solid, ZoneEdit::ThermalRelief(true)), Ok(false));
}

/// #2580: several edits on the pours are one replace, undone exactly; one
/// refused edit refuses them all.
#[test]
fn thermal_relief_edits_together_are_one_step() {
    let b = with_fill(POUR_FILL);
    let edits = [
        ZoneEdit::ThermalRelief(true),
        ZoneEdit::ThermalSpokeWidth(0.35),
        ZoneEdit::ThermalAirGap(0.45),
    ];
    let command = zone_edits_command(&b, &[id(ZONE_1)], &edits)
        .expect("allowed")
        .expect("a change");
    let mut engine = crate::pcb::BoardEngine::new(b.clone(), 1);
    engine.execute(command).expect("applies");
    let zone = &engine.board().zones[0];
    assert_eq!(
        (zone.thermal_relief, zone.thermal_width, zone.thermal_gap),
        (true, 0.35, 0.45)
    );
    engine.undo().expect("undo").expect("a step");
    assert_eq!(engine.board().zones, b.zones);
    let refused = [ZoneEdit::ThermalRelief(true), ZoneEdit::ThermalAirGap(0.0)];
    assert_eq!(
        zone_edits_command(&b, &[id(ZONE_1)], &refused),
        Err(PrimitiveEditRefusal::NotPositive)
    );
}

/// `set_pour_properties`: the priority and island rules of a pour set
/// together are one replace whose inverse undoes all of them; one refused
/// value refuses the lot.
#[test]
fn several_pour_fields_are_one_replace_and_one_refusal_refuses_all() {
    let mut b = with_fill(POUR_FILL);
    let before = b.zones[0].clone();
    let edits = [
        ZoneEdit::Priority(2.0),
        ZoneEdit::MinIslandArea(1.5),
        ZoneEdit::RemoveDeadIslands(true),
    ];
    let command = zone_edits_command(&b, &[id(ZONE_1)], &edits)
        .expect("allowed")
        .expect("a change");
    assert!(matches!(
        command,
        crate::pcb::BoardCommand::ReplaceItems { .. }
    ));
    let applied = command.apply(&mut b).expect("applies");
    let zone = &b.zones[0];
    assert_eq!(
        (
            zone.priority,
            zone.min_island_area,
            zone.remove_dead_islands
        ),
        (2, 1.5, true)
    );
    applied.inverse.apply(&mut b).expect("undoes");
    assert_eq!(b.zones[0], before);

    let refused = [ZoneEdit::Priority(2.0), ZoneEdit::MinIslandArea(-1.0)];
    assert_eq!(
        zone_edits_command(&b, &[id(ZONE_1)], &refused),
        Err(PrimitiveEditRefusal::Negative)
    );
    assert_eq!(b.zones[0], before);
}
