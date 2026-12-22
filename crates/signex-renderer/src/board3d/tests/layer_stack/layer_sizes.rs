//! #2728: each copper layer of a via or pad in 3D shows its own per-layer
//! size (#2401), not the stored size, and each face's mask opens round it.

use signex_types::pcb::LayerSizes;

use super::*;

#[test]
fn each_face_of_a_via_shows_its_own_size() {
    let mut board = board();
    // Stored 0.6 mm; 1.2 mm on top, 0.9 mm on the bottom.
    board.vias[0].layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: 1.2,
        middle: 0.5,
        bottom: 0.9,
    });
    let scene = layers_of(&board);
    // 0.5 mm from the centre: inside the top ring, outside the bottom one.
    let wide = [40.5, -20.0];
    assert_eq!(seen(&scene, wide, Face::Top), colors().finish);
    assert_eq!(seen(&scene, wide, Face::Bottom), colors().mask);
    // 0.4 mm from the centre: past the stored ring, inside the bottom one.
    let bottom = [40.4, -20.0];
    assert_eq!(seen(&scene, bottom, Face::Bottom), colors().finish);
}

#[test]
fn a_pad_shows_its_size_on_its_face() {
    let mut board = board();
    // U1's top pad: stored 2 x 1 mm at (10, 10); 4 x 1 mm on top.
    board.footprints[0].pads[0].layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: Point::new(4.0, 1.0),
        middle: Point::new(2.0, 1.0),
        bottom: Point::new(2.0, 1.0),
    });
    let scene = layers_of(&board);
    assert_eq!(seen(&scene, [11.5, -10.0], Face::Top), colors().finish);
}

#[test]
fn each_face_of_a_through_hole_pad_shows_its_own_size() {
    use signex_types::pcb::DrillDef;

    let mut board = board();
    // At (15, 10): stored 1.5 mm round; 2.4 mm on top, 1.8 mm on the bottom.
    let mut through = pad("TopCopper");
    through.pad_type = PadType::Thru;
    through.shape = PadShape::Circle;
    through.position = Point::new(5.0, 0.0);
    through.size = Point::new(1.5, 1.5);
    through.drill = Some(DrillDef {
        diameter: 0.8,
        shape: String::new(),
        slot: None,
    });
    through.layers = vec!["TopCopper".into(), "BottomCopper".into()];
    through.layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: Point::new(2.4, 2.4),
        middle: Point::new(1.2, 1.2),
        bottom: Point::new(1.8, 1.8),
    });
    board.footprints[0].pads.push(through);
    let scene = layers_of(&board);
    // 1.05 mm from the centre: inside the top copper, outside the bottom.
    let wide = [16.05, -10.0];
    assert_eq!(seen(&scene, wide, Face::Top), colors().finish);
    assert_eq!(seen(&scene, wide, Face::Bottom), colors().mask);
    // 0.85 mm from the centre: past the stored size, inside the bottom.
    let bottom = [15.85, -10.0];
    assert_eq!(seen(&scene, bottom, Face::Bottom), colors().finish);
}
