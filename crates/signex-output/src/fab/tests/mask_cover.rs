//! #4298: the test netlist marks a pad uncovered on a face only where the
//! mask image opens it. A pad whose own expansion shrinks its opening to
//! nothing has no flash in the mask image and is covered in the netlist;
//! the pads around it keep both.

use signex_types::pcb::PcbBoard;
use signex_types::pcb_pad_mask::MaskValue;

use super::fixture::fixture_board;
use super::{FabExtras, FabOptions, FabSet};
use crate::fab::generate;

/// An expansion that leaves no opening.
const CLOSED: MaskValue = MaskValue::Percent { pct: -100.0 };

fn generated(board: &PcbBoard) -> FabSet {
    generate(board, &FabExtras::default(), &FabOptions::all("fab")).expect("generates")
}

/// The file `name` of `set`; `None` when the set has no such file.
fn written<'a>(set: &'a FabSet, name: &str) -> Option<&'a str> {
    (set.files.iter())
        .find(|f| f.name == name)
        .map(|f| f.contents.as_str())
}

fn file<'a>(set: &'a FabSet, name: &str) -> &'a str {
    written(set, name).unwrap_or_else(|| panic!("{name} is written"))
}

/// The flashes (`D03`) of the mask image `name`. A mask image is written
/// only when it holds a mark (copper images always are), so an image that
/// is not written has none.
fn flashes<'a>(set: &'a FabSet, name: &str) -> Vec<&'a str> {
    (written(set, name).unwrap_or(""))
        .lines()
        .filter(|l| l.ends_with("D03*"))
        .collect()
}

/// The mask column (73-74) of the netlist record that starts with `code`
/// and names `pin` (`R1    -1`).
fn mask_of<'a>(netlist: &'a str, code: &str, pin: &str) -> &'a str {
    let line = (netlist.lines())
        .find(|l| l.starts_with(code) && l.get(20..).is_some_and(|rest| rest.starts_with(pin)))
        .unwrap_or_else(|| panic!("{code} {pin}: {netlist}"));
    &line[72..74]
}

/// The fixture with R1 pin 1 (an SMD pad on top) and J1 pin 1 (a drilled
/// pad) given an expansion that closes their openings.
fn with_closed_pads() -> PcbBoard {
    let mut board = fixture_board();
    for footprint in &mut board.footprints {
        let pad = &mut footprint.pads[0];
        pad.mask.solder = Some(CLOSED);
    }
    board
}

#[test]
fn a_pad_whose_expansion_closes_its_opening_is_covered_in_the_netlist() {
    let set = generated(&with_closed_pads());
    // The mask images: only R1 pin 2 opens the top; J1 opens neither face.
    assert_eq!(
        flashes(&set, "fab-soldermask-top.gbr"),
        ["X6000000Y-5000000D03*"]
    );
    // Nothing opens the bottom mask, so its image is not written at all.
    assert!(written(&set, "fab-soldermask-bottom.gbr").is_none());
    // The netlist agrees: covered on both faces (S3), R1 pin 2 still open
    // on top (S2).
    let netlist = file(&set, "fab-netlist.ipc");
    assert_eq!(mask_of(netlist, "327", "R1    -1"), "S3");
    assert_eq!(mask_of(netlist, "327", "R1    -2"), "S2");
    assert_eq!(mask_of(netlist, "317", "J1    -1"), "S3");
}

/// The opening is decided on each face: J1's drilled pad, 1.6 mm on top and
/// 1 mm on the bottom with every edge pulled in 0.5 mm, opens the top
/// (0.6 mm) and not the bottom, in the mask images and in the netlist (S2).
#[test]
fn a_drilled_pad_closed_on_the_bottom_is_open_on_the_top_only() {
    use signex_types::pcb::{LayerSizes, Point};
    let mut board = fixture_board();
    let j1 = (board.footprints.iter_mut())
        .find(|f| f.reference == "J1")
        .expect("J1");
    let pad = &mut j1.pads[0];
    pad.layer_sizes = Some(LayerSizes::TopMiddleBottom {
        top: Point::new(1.6, 1.6),
        middle: Point::new(1.6, 1.6),
        bottom: Point::new(1.0, 1.0),
    });
    pad.mask.solder = Some(MaskValue::Length { mm: -0.5 });
    let set = generated(&board);
    assert_eq!(flashes(&set, "fab-soldermask-top.gbr").len(), 3);
    assert!(written(&set, "fab-soldermask-bottom.gbr").is_none());
    let netlist = file(&set, "fab-netlist.ipc");
    assert_eq!(mask_of(netlist, "317", "J1    -1"), "S2");
}

/// A board whose pads keep their openings writes the marks it always did:
/// an SMD pad open on top, a drilled pad open on both faces.
#[test]
fn pads_with_openings_keep_their_access_marks() {
    let set = generated(&fixture_board());
    let netlist = file(&set, "fab-netlist.ipc");
    assert_eq!(mask_of(netlist, "327", "R1    -1"), "S2");
    assert_eq!(mask_of(netlist, "327", "R1    -2"), "S2");
    assert_eq!(mask_of(netlist, "317", "J1    -1"), "S0");
    assert_eq!(flashes(&set, "fab-soldermask-top.gbr").len(), 3);
    assert_eq!(flashes(&set, "fab-soldermask-bottom.gbr").len(), 1);
}

/// The two outputs agree pad by pad: a face's mask image flashes a pad
/// exactly when the netlist marks it uncovered there.
#[test]
fn the_mask_images_and_the_netlist_agree_on_every_pad() {
    for board in [fixture_board(), with_closed_pads()] {
        let set = generated(&board);
        let netlist = file(&set, "fab-netlist.ipc");
        let top = flashes(&set, "fab-soldermask-top.gbr").len();
        let bottom = flashes(&set, "fab-soldermask-bottom.gbr").len();
        // A mask image that would hold nothing is not written.
        for (name, count) in [
            ("fab-soldermask-top.gbr", top),
            ("fab-soldermask-bottom.gbr", bottom),
        ] {
            assert_eq!(written(&set, name).is_none(), count == 0, "{name}");
        }
        let marks = [
            mask_of(netlist, "327", "R1    -1"),
            mask_of(netlist, "327", "R1    -2"),
            mask_of(netlist, "317", "J1    -1"),
        ];
        // S0 open on both faces, S1 open on the bottom only, S2 on the top
        // only, S3 on neither.
        let open_top = marks.iter().filter(|m| ["S0", "S2"].contains(m)).count();
        let open_bottom = marks.iter().filter(|m| ["S0", "S1"].contains(m)).count();
        assert_eq!((open_top, open_bottom), (top, bottom), "{marks:?}");
    }
}
