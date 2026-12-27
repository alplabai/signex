//! #4311: a custom pad's mask and paste openings are its outline offset by
//! its expansion, and the test netlist marks it uncovered exactly where the
//! mask image opens it.

use signex_types::pcb::{PadShape, PcbBoard, Point};
use signex_types::pcb_pad_mask::MaskValue;

use super::fixture::fixture_board;
use super::{FabExtras, FabOptions, FabSet};
use crate::fab::generate;

fn generated(board: &PcbBoard) -> FabSet {
    generate(board, &FabExtras::default(), &FabOptions::all("fab")).expect("generates")
}

fn written<'a>(set: &'a FabSet, name: &str) -> Option<&'a str> {
    (set.files.iter())
        .find(|f| f.name == name)
        .map(|f| f.contents.as_str())
}

/// The outline macros (primitive 4) of image `name`, each as its corners'
/// largest distance from the flash point along an axis, mm.
fn outline_reaches(set: &FabSet, name: &str) -> Vec<f64> {
    (written(set, name).unwrap_or(""))
        .lines()
        .filter_map(|l| l.strip_prefix("4,1,"))
        .map(|body| {
            let fields: Vec<&str> = body.trim_end_matches("*").split(',').collect();
            // The corner count, the corners (the first repeated), the turn.
            (fields[1..fields.len() - 1].iter())
                .map(|v| v.parse::<f64>().expect("a number").abs())
                .fold(0.0, f64::max)
        })
        .collect()
}

/// The mask column (73-74) of R1 pin 1's record.
fn r1_pin1_mask(set: &FabSet) -> String {
    let netlist = written(set, "fab-netlist.ipc").expect("netlist");
    let line = (netlist.lines())
        .find(|l| l.starts_with("327") && l.get(20..).is_some_and(|r| r.starts_with("R1    -1")))
        .expect("R1-1 record");
    line[72..74].to_string()
}

/// The fixture with R1 pin 1 made a custom pad with `corners` (pad-local
/// mm) in a box of `size`, solder and paste expansion `mm`.
fn with_custom_r1(corners: &[(f64, f64)], size: f64, mm: f64) -> PcbBoard {
    let mut board = fixture_board();
    let pad = &mut board.footprints[0].pads[0];
    pad.shape = PadShape::Custom;
    pad.size = Point::new(size, size);
    pad.custom_outline = corners.iter().map(|&(x, y)| Point::new(x, y)).collect();
    pad.mask.solder = Some(MaskValue::Length { mm });
    pad.mask.paste = Some(MaskValue::Length { mm });
    board
}

const SQUARE: [(f64, f64); 4] = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)];

/// An L of 0.2 mm arms in a 2 x 2 mm box: -0.15 mm leaves the box open but
/// shrinks the arms to nothing.
const THIN_L: [(f64, f64); 6] = [
    (-1.0, -1.0),
    (1.0, -1.0),
    (1.0, -0.8),
    (-0.8, -0.8),
    (-0.8, 1.0),
    (-1.0, 1.0),
];

#[test]
fn a_grown_custom_pad_opens_its_offset_outline_and_is_uncovered() {
    let drawn = generated(&with_custom_r1(&SQUARE, 1.0, 0.0));
    let grown = generated(&with_custom_r1(&SQUARE, 1.0, 0.1));
    assert_eq!(outline_reaches(&drawn, "fab-soldermask-top.gbr"), [0.5]);
    assert_eq!(outline_reaches(&grown, "fab-soldermask-top.gbr"), [0.6]);
    assert_eq!(outline_reaches(&grown, "fab-paste-top.gbr"), [0.6]);
    assert_eq!(r1_pin1_mask(&grown), "S2");
}

#[test]
fn a_custom_pad_shrunk_to_nothing_has_no_opening_and_is_covered() {
    let set = generated(&with_custom_r1(&THIN_L, 2.0, -0.15));
    assert!(outline_reaches(&set, "fab-soldermask-top.gbr").is_empty());
    assert!(outline_reaches(&set, "fab-paste-top.gbr").is_empty());
    assert_eq!(r1_pin1_mask(&set), "S3");
}
