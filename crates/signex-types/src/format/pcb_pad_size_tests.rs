//! #4433: a pad's size is 0 or more. A negative `size_x` or `size_y` drew
//! its copper at the positive size yet opened no mask or paste over it;
//! the `pads` rows and the `[free]` pads now refuse it by block, row and
//! field, and the writer refuses the same pad. Zero, a hole with no copper
//! ring, still reads and saves.

use super::board_free_tests::pad as free_pad;
use super::pcb_pad_shape_tests::{board_with, pad};
use super::tests::empty_board;
use super::*;
use crate::pcb::{DrillDef, PadShape, PadType, Point};

fn hole(n: u128, pad_type: PadType) -> crate::pcb::Pad {
    crate::pcb::Pad {
        pad_type,
        size: Point::new(0.0, 0.0),
        drill: Some(DrillDef {
            diameter: 1.0,
            shape: String::new(),
            slot: None,
        }),
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        ..pad(n, PadShape::Circle, 0.0, 0.0)
    }
}

#[test]
fn a_negative_size_in_a_pads_row_is_refused_naming_the_field() {
    let text = SnxPcb::new(board_with(vec![pad(1, PadShape::Rect, 0.0, 0.0)]))
        .write_string()
        .unwrap();
    assert!(text.contains("1500000"), "{text}");
    let err = SnxPcb::parse(&text.replace("1500000", "-1500000"))
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("\"pads\"")
            && err.contains("row 0")
            && err.contains("\"size_x\"")
            && err.contains("-1500000")
            && err.contains("a pad size must be 0 or more"),
        "{err}"
    );
}

#[test]
fn a_negative_size_in_a_free_pad_is_refused_naming_the_field() {
    let mut board = empty_board();
    board.free.pads.push(free_pad());
    let text = SnxPcb::new(board).write_string().unwrap();
    assert!(text.contains("size_y = 2000000"), "{text}");
    let err = SnxPcb::parse(&text.replace("size_y = 2000000", "size_y = -1"))
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("\"free.pads\"")
            && err.contains("row 0")
            && err.contains("\"size_y\"")
            && err.contains("a pad size must be 0 or more"),
        "{err}"
    );
}

#[test]
fn a_pad_with_a_negative_size_is_refused_on_save() {
    let mut placed = pad(1, PadShape::Rect, 0.0, 0.0);
    placed.size.x = -0.5;
    let err = SnxPcb::new(board_with(vec![placed]))
        .write_string()
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("\"pads\"")
            && err.contains("row 0")
            && err.contains("\"size_x\"")
            && err.contains("-0.5")
            && err.contains("a pad size must be 0 or more"),
        "{err}"
    );

    let mut board = empty_board();
    let mut free = free_pad();
    free.size.y = -1.0;
    board.free.pads.push(free);
    let err = SnxPcb::new(board).write_string().unwrap_err().to_string();
    assert!(
        err.contains("\"free.pads\"")
            && err.contains("row 0")
            && err.contains("\"size_y\"")
            && err.contains("a pad size must be 0 or more"),
        "{err}"
    );
}

/// Zero is a hole with no ring, plated or not, and a size that rounds to
/// 0 nm is judged as the file stores it.
#[test]
fn a_zero_size_hole_pad_saves_and_reads_back() {
    let mut tiny = hole(3, PadType::Thru);
    tiny.size = Point::new(-0.000_000_1, 0.0);
    let pads = vec![hole(1, PadType::NpThru), hole(2, PadType::Thru), tiny];
    let text = SnxPcb::new(board_with(pads)).write_string().unwrap();
    let back = SnxPcb::parse(&text).unwrap().board;
    let sizes: Vec<Point> = (back.footprints[0].pads.iter())
        .map(|pad| pad.size)
        .collect();
    assert_eq!(sizes, [Point::new(0.0, 0.0); 3]);

    let mut board = empty_board();
    let mut free = free_pad();
    free.size = Point::new(0.0, 0.0);
    board.free.pads.push(free);
    let text = SnxPcb::new(board).write_string().unwrap();
    let back = SnxPcb::parse(&text).unwrap().board;
    assert_eq!(back.free.pads[0].size, Point::new(0.0, 0.0));
}
