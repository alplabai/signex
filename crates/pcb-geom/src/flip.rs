//! Flipping a footprint to the other board face (ADR-0005 §7).

use signex_types::format::{parse_pcb_layer, pcb_layer_token};
use signex_types::pcb::Footprint;
use signex_types::sketch::attr::PocketSide;

/// Flip `footprint` to the other face about its own y axis.
///
/// The footprint, its pads, graphics and property texts swap their sided layers
/// (top <-> bottom); a layer this build does not know is left alone. Its
/// pockets swap the face they are cut from (#3201); a through cutout has no
/// face. Local coordinates are untouched: the world transform mirrors them.
/// Rotation becomes `-rotation` (mod 360), which keeps every pad where a
/// physical turn about the vertical axis puts it, since `R(-t) M = M R(t)`
/// for the x mirror `M`.
pub fn flip_footprint(footprint: &mut Footprint) {
    flip_layer(&mut footprint.layer);
    for pad in &mut footprint.pads {
        pad.layers.iter_mut().for_each(flip_layer);
    }
    for graphic in &mut footprint.graphics {
        flip_layer(&mut graphic.layer);
    }
    for pocket in footprint.cutouts.iter_mut().filter(|c| !c.through) {
        pocket.side = match pocket.side {
            PocketSide::Top => PocketSide::Bottom,
            PocketSide::Bottom => PocketSide::Top,
        };
    }
    for layer in footprint
        .properties
        .iter_mut()
        .filter_map(|property| property.layer.as_mut())
    {
        flip_layer(layer);
    }
    // 0.0 - 0.0 keeps +0; rem_euclid maps -x into [0, 360).
    footprint.rotation = (-footprint.rotation).rem_euclid(360.0);
}

fn flip_layer(layer: &mut String) {
    if let Some(parsed) = parse_pcb_layer(layer) {
        *layer = pcb_layer_token(parsed.flipped());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transform::pad_world_center;
    use crate::units::PointNm;
    use signex_types::pcb::{Pad, PadShape, PadType, Point};
    use uuid::Uuid;

    fn footprint(rotation: f64, layer: &str) -> Footprint {
        let pad = Pad {
            uuid: Uuid::nil(),
            number: "1".into(),
            pad_type: PadType::Smd,
            shape: PadShape::Rect,
            position: Point::new(1.5, 0.75),
            size: Point::new(1.0, 1.0),
            drill: None,
            layers: vec![layer.into(), "Unknown.Layer".into()],
            net: None,
            roundrect_ratio: 0.0,
            trapezoid_delta: Default::default(),
            custom_outline: Vec::new(),
            rotation: 0.0,
            layer_sizes: None,
            removed_rings: Vec::new(),
            net_locked: false,
            thermal: Default::default(),
            mask: Default::default(),
            unknown: Default::default(),
            unknown_columns: Default::default(),
        };
        Footprint {
            uuid: Uuid::nil(),
            reference: "R1".into(),
            value: String::new(),
            footprint_id: String::new(),
            position: Point::new(10.0, 20.0),
            rotation,
            layer: layer.into(),
            locked: false,
            pads: vec![pad],
            graphics: Vec::new(),
            properties: Vec::new(),
            cutouts: Vec::new(),
            schematic_link: None,
            library_ref: None,
            component: Default::default(),
            unknown: Default::default(),
            unknown_columns: Default::default(),
        }
    }

    #[test]
    fn flip_swaps_layers_and_mirrors_the_rotation() {
        let mut fp = footprint(30.0, "TopCopper");
        flip_footprint(&mut fp);
        assert_eq!(fp.layer, "BottomCopper");
        assert_eq!(fp.pads[0].layers, ["BottomCopper", "Unknown.Layer"]);
        assert_eq!(fp.rotation, 330.0);
        assert_eq!(fp.pads[0].position, Point::new(1.5, 0.75));
        flip_footprint(&mut fp);
        assert_eq!(fp.layer, "TopCopper");
        assert_eq!(fp.rotation, 30.0);
    }

    #[test]
    fn flip_swaps_property_layers() {
        use signex_types::property::PcbProperty;
        let property = |layer: Option<&str>| PcbProperty {
            key: "Reference".into(),
            value: "R1".into(),
            position: Some(Point::new(0.5, -1.0)),
            rotation: 0.0,
            layer: layer.map(String::from),
            font_size: None,
            hidden: false,
            justify: Default::default(),
        };
        let mut fp = footprint(0.0, "TopCopper");
        fp.properties = vec![
            property(Some("TopSilkscreen")),
            property(Some("Unknown.Layer")),
            property(None),
        ];
        flip_footprint(&mut fp);
        assert_eq!(fp.properties[0].layer.as_deref(), Some("BottomSilkscreen"));
        assert_eq!(fp.properties[1].layer.as_deref(), Some("Unknown.Layer"));
        assert_eq!(fp.properties[2].layer, None);
        assert_eq!(fp.properties[0].position, Some(Point::new(0.5, -1.0)));
        flip_footprint(&mut fp);
        assert_eq!(fp.properties[0].layer.as_deref(), Some("TopSilkscreen"));
    }

    #[test]
    fn flip_mirrors_the_pad_about_the_footprint_y_axis() {
        // A turn about the vertical axis through the origin: x -> 2*ox - x.
        for rotation in [0.0, 90.0, 30.0, 270.0] {
            let mut fp = footprint(rotation, "TopCopper");
            let before = pad_world_center(&fp, &fp.pads[0]).unwrap();
            flip_footprint(&mut fp);
            let after = pad_world_center(&fp, &fp.pads[0]).unwrap();
            let ox = PointNm::from_mm(fp.position, "t").unwrap().x;
            assert!((after.x - (2 * ox - before.x)).abs() <= 1, "{rotation}");
            assert!((after.y - before.y).abs() <= 1, "{rotation}");
        }
    }

    /// #3201: a flipped part's pocket is cut from the other face, lands
    /// where the pad world transform puts its corners (mirrored about the
    /// footprint's vertical axis), and a through cutout keeps no face.
    #[test]
    fn flip_swaps_the_pocket_face_and_mirrors_it_with_the_pads() {
        use signex_types::pcb_sketch::PcbCutout;
        let cutout = |through: bool| PcbCutout {
            uuid: Uuid::nil(),
            boundary: vec![
                Point::new(0.5, 0.25),
                Point::new(2.0, 0.25),
                Point::new(2.0, 1.0),
            ],
            edge_radius: 0.0,
            through,
            depth: (!through).then_some(0.6),
            side: PocketSide::Top,
        };
        for rotation in [0.0, 90.0, 30.0] {
            let mut fp = footprint(rotation, "TopCopper");
            fp.cutouts = vec![cutout(false), cutout(true)];
            let before: Vec<PcbCutout> = fp.placed_cutouts().collect();
            flip_footprint(&mut fp);
            assert_eq!(fp.cutouts[0].side, PocketSide::Bottom);
            assert_eq!(fp.cutouts[1].side, PocketSide::Top);
            let after: Vec<PcbCutout> = fp.placed_cutouts().collect();
            let ox = fp.position.x;
            // The mirror reverses the order, so corner i meets corner n-1-i.
            for (a, b) in after[0].boundary.iter().rev().zip(&before[0].boundary) {
                assert!((a.x - (2.0 * ox - b.x)).abs() < 1e-6, "{rotation}");
                assert!((a.y - b.y).abs() < 1e-6, "{rotation}");
            }
            flip_footprint(&mut fp);
            assert_eq!(fp.cutouts[0].side, PocketSide::Top, "a flip back");
        }
    }
}
