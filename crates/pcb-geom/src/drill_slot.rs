//! A pad's exact slotted drill on the board (#3128): the one hole shape the
//! drill files, DRC and the board views read, so each cuts the same slot.
//! The slot turns inside the pad's own frame, then with the pad and its
//! footprint (mirrored on the bottom side), as every pad point does.

use signex_types::pcb::{Footprint, Pad};

use crate::shape::Shape;
use crate::transform::{Placement, pad_world_center, pad_world_rotation_deg, rotate, sin_cos_deg};
use crate::units::{GeomError, PointNm, mm_to_nm};

/// The slot `pad`'s drill cuts, a capsule between its end-cap centres as
/// wide as the drill; `None` for a pad without an exact slot (no drill, a
/// round one, or an older `oval` drill whose slot follows the pad). A slot
/// that cannot be cut is [`GeomError::Unrepresentable`].
pub fn pad_drill_slot(footprint: &Footprint, pad: &Pad) -> Result<Option<Shape>, GeomError> {
    let Some((drill, slot)) = pad.drill.as_ref().and_then(|d| Some((d, d.slot?))) else {
        return Ok(None);
    };
    if slot.fault(drill.diameter).is_some() || !pad.rotation.is_finite() {
        return Err(GeomError::Unrepresentable("pad.drill.slot"));
    }
    let width = mm_to_nm(drill.diameter, "pad.drill")?.abs();
    let length = mm_to_nm(slot.length, "pad.drill.slot")?.abs();
    let (sin, cos) = sin_cos_deg(slot.rotation);
    let tip = rotate(PointNm::new((length - width).max(0) / 2, 0), sin, cos);
    let (sin, cos) = sin_cos_deg(pad.rotation);
    let position = PointNm::from_mm(pad.position, "pad.position")?;
    let placement = Placement::of_footprint(footprint)?;
    let end = |local: PointNm| placement.to_world(rotate(local, sin, cos).plus(position));
    Ok(Some(Shape::Capsule {
        a: end(PointNm::new(-tip.x, -tip.y)),
        b: end(tip),
        radius: width / 2,
    }))
}

/// The hole `pad`'s drill cuts, the one outline the drill file, the
/// plated barrel of a removed ring (#3499), DRC and the board views read:
/// its exact slot ([`pad_drill_slot`]); for an older `oval` drill with no
/// slot, a slot along the pad's longer side, as long as the drill plus the
/// pad's length less its width (keeping the ring the pad has across it);
/// else a disc of the drill. `None` without a drill or for a zero one.
pub fn pad_hole_shape(footprint: &Footprint, pad: &Pad) -> Result<Option<Shape>, GeomError> {
    let Some(drill) = &pad.drill else {
        return Ok(None);
    };
    let diameter = mm_to_nm(drill.diameter, "pad.drill")?.abs();
    if diameter == 0 {
        return Ok(None);
    }
    if let Some(slot) = pad_drill_slot(footprint, pad)? {
        return Ok(Some(slot));
    }
    let center = pad_world_center(footprint, pad)?;
    let w = mm_to_nm(pad.size.x, "pad.size")?.abs();
    let h = mm_to_nm(pad.size.y, "pad.size")?.abs();
    let reach = (w.max(h) - w.min(h)) / 2;
    if drill.shape != "oval" || reach == 0 {
        return Ok(Some(Shape::Disc {
            center,
            radius: diameter / 2,
        }));
    }
    let (sin, cos) = pad_world_rotation_deg(footprint, pad)?
        .to_radians()
        .sin_cos();
    let (ax, ay) = if w > h { (1.0, 0.0) } else { (0.0, 1.0) };
    let tip = PointNm::new(
        ((ax * cos - ay * sin) * reach as f64).round() as i64,
        ((ax * sin + ay * cos) * reach as f64).round() as i64,
    );
    Ok(Some(Shape::Capsule {
        a: center.minus(tip),
        b: center.plus(tip),
        radius: diameter / 2,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use signex_types::pcb::{DrillDef, PadShape, PadType, Point};
    use signex_types::pcb_drill_slot::DrillSlot;

    fn slotted(rotation: f64, slot_rotation: f64) -> Pad {
        Pad {
            uuid: uuid::Uuid::nil(),
            number: "1".into(),
            pad_type: PadType::Thru,
            shape: PadShape::Oval,
            position: Point::new(1.0, 0.0),
            size: Point::new(3.0, 2.0),
            drill: Some(DrillDef {
                diameter: 1.0,
                shape: "oval".into(),
                slot: Some(DrillSlot {
                    length: 3.0,
                    rotation: slot_rotation,
                }),
            }),
            layers: Vec::new(),
            net: None,
            roundrect_ratio: 0.0,
            trapezoid_delta: Point::ZERO,
            custom_outline: Vec::new(),
            rotation,
            layer_sizes: None,
            removed_rings: Vec::new(),
            net_locked: false,
            thermal: Default::default(),
            mask: Default::default(),
            unknown: Default::default(),
            unknown_columns: Default::default(),
        }
    }

    fn footprint(layer: &str, rotation: f64) -> Footprint {
        Footprint {
            uuid: uuid::Uuid::nil(),
            reference: "J1".into(),
            value: String::new(),
            footprint_id: String::new(),
            position: Point::new(10.0, 20.0),
            rotation,
            layer: layer.into(),
            locked: false,
            pads: Vec::new(),
            graphics: Vec::new(),
            properties: Vec::new(),
            cutouts: Vec::new(),
            keepouts: Vec::new(),
            schematic_link: None,
            library_ref: None,
            component: Default::default(),
            unknown: Default::default(),
            unknown_columns: Default::default(),
        }
    }

    fn ends(shape: Shape) -> (PointNm, PointNm, i64) {
        match shape {
            Shape::Capsule { a, b, radius } => (a, b, radius),
            other => panic!("expected a capsule, got {other:?}"),
        }
    }

    #[test]
    fn the_slot_turns_by_its_own_turn_then_the_pad_and_the_footprint() {
        // Slot along the pad's y (90), pad turned 90, footprint 0: along -x.
        let pad = slotted(90.0, 90.0);
        let shape = pad_drill_slot(&footprint("TopCopper", 0.0), &pad).unwrap();
        let (a, b, radius) = ends(shape.unwrap());
        assert_eq!(radius, 500_000);
        assert_eq!(a, PointNm::new(12_000_000, 20_000_000));
        assert_eq!(b, PointNm::new(10_000_000, 20_000_000));
    }

    #[test]
    fn a_bottom_side_footprint_mirrors_the_slot() {
        let pad = slotted(0.0, 0.0);
        let shape = pad_drill_slot(&footprint("BottomCopper", 0.0), &pad).unwrap();
        let (a, b, _) = ends(shape.unwrap());
        // Pad centre at x = 1 mirrors to x = -1; the slot spans ±1 mm about it.
        assert_eq!(a, PointNm::new(10_000_000, 20_000_000));
        assert_eq!(b, PointNm::new(8_000_000, 20_000_000));
    }

    #[test]
    fn a_round_or_older_oval_drill_has_no_exact_slot() {
        let mut pad = slotted(0.0, 0.0);
        pad.drill.as_mut().unwrap().slot = None;
        assert_eq!(
            pad_drill_slot(&footprint("TopCopper", 0.0), &pad).unwrap(),
            None
        );
    }

    #[test]
    fn a_slot_shorter_than_its_drill_is_refused() {
        let mut pad = slotted(0.0, 0.0);
        pad.drill.as_mut().unwrap().slot.as_mut().unwrap().length = 0.5;
        assert!(pad_drill_slot(&footprint("TopCopper", 0.0), &pad).is_err());
    }
}
