//! #4298: the solder mask openings the silkscreen checks read leave out a
//! pad whose own expansion leaves no opening, a custom pad's outline
//! included, as the mask Gerber has no opening for it.

use signex_types::pcb::{PadShape, PadType, PcbBoard, Point};
use signex_types::pcb_pad_mask::MaskValue;

use super::silk::pad_mask_openings;
use super::tests::{board, footprint, pad};

/// U1 with one custom 1 x 1 mm pad on top; `closed` gives it an expansion
/// that leaves no opening.
fn with_custom_pad(closed: bool) -> PcbBoard {
    let mut custom = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    custom.shape = PadShape::Custom;
    custom.custom_outline = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)]
        .map(|(x, y)| Point::new(x, y))
        .to_vec();
    if closed {
        custom.mask.solder = Some(MaskValue::Percent { pct: -100.0 });
    }
    board(vec![footprint(1, vec![custom])], vec![], vec![])
}

#[test]
fn a_custom_pad_whose_expansion_closes_its_opening_opens_nothing() {
    assert_eq!(pad_mask_openings(&with_custom_pad(false)).len(), 1);
    assert!(pad_mask_openings(&with_custom_pad(true)).is_empty());
}

/// The opening is decided on each face: a pad whose base size closes under
/// its expansion but whose top size stays open opens the top, as the top
/// mask image flashes it.
#[test]
fn a_pad_open_on_its_top_size_opens_the_top_though_its_base_closes() {
    use signex_types::pcb::LayerSizes;
    use signex_types::pcb_layer::BoardSide;
    let mut layered = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    layered.size = Point::new(0.3, 0.3);
    layered.layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: Point::new(1.5, 1.5),
        middle: Point::new(0.3, 0.3),
        bottom: Point::new(0.3, 0.3),
    });
    layered.mask.solder = Some(MaskValue::Length { mm: -0.2 });
    let b = board(vec![footprint(1, vec![layered])], vec![], vec![]);
    let openings = pad_mask_openings(&b);
    assert_eq!(openings.len(), 1);
    assert_eq!(openings[0].side, BoardSide::Top);
}

/// A rectangular pad shrunk to nothing opens nothing either.
#[test]
fn a_pad_shrunk_to_nothing_opens_nothing() {
    let mut closed = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    closed.mask.solder = Some(MaskValue::Percent { pct: -100.0 });
    let b = board(vec![footprint(1, vec![closed])], vec![], vec![]);
    assert!(pad_mask_openings(&b).is_empty());
}
