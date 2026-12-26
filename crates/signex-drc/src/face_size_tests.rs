//! #4308: the silkscreen and mask checks size each face of a pad by its
//! size on that face, as the mask image and the 3D view do, not by its base
//! size.

use signex_types::pcb::{LayerSizes, PadType, PcbBoard, Point};
use signex_types::pcb_layer::BoardSide;
use signex_types::pcb_pad_mask::MaskValue;

use super::silk::{exposed_pads, pad_mask_openings};
use super::tests::{board, footprint, pad};

const MM: i64 = 1_000_000;

/// Whether `nm` is `want` nm, give or take the 2 nm the mm to nm rounding
/// of a grown size may move it.
fn about(nm: i64, want: i64) -> bool {
    (nm - want).abs() <= 2
}

/// U1 with one rectangular pad on top: 0.3 mm at its base, 1.5 mm on its
/// top face; `solder` its own mask expansion.
fn layered(solder: Option<MaskValue>) -> PcbBoard {
    let mut layered = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    layered.size = Point::new(0.3, 0.3);
    layered.layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: Point::new(1.5, 1.5),
        middle: Point::new(0.3, 0.3),
        bottom: Point::new(0.3, 0.3),
    });
    layered.mask.solder = solder;
    board(vec![footprint(1, vec![layered])], vec![], vec![])
}

#[test]
fn a_per_layer_pad_is_its_top_size_on_the_top_face() {
    let pieces = exposed_pads(&layered(None));
    assert_eq!(pieces.len(), 1);
    assert_eq!(pieces[0].side, BoardSide::Top);
    let extent = pieces[0].shape.aabb();
    let (w, h) = (extent.width(), extent.height());
    assert!(about(w, 3 * MM / 2) && about(h, 3 * MM / 2), "{w} x {h}");
}

/// The base shrinks past zero under a 0.2 mm smaller mask, but the top
/// face is open at 1.1 mm, as the top mask image flashes it.
#[test]
fn a_pad_whose_base_shrinks_past_zero_opens_its_top_at_the_top_size() {
    let pieces = pad_mask_openings(&layered(Some(MaskValue::Length { mm: -0.2 })));
    assert_eq!(pieces.len(), 1);
    assert_eq!(pieces[0].side, BoardSide::Top);
    let extent = pieces[0].shape.aabb();
    let (w, h) = (extent.width(), extent.height());
    assert!(
        about(w, 11 * MM / 10) && about(h, 11 * MM / 10),
        "{w} x {h}"
    );
}
