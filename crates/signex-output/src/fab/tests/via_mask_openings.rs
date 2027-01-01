//! #4469: a via is covered unless a side is marked open. A side marked open
//! flashes a round opening on that side's solder mask image, and the test
//! netlist marks the via uncovered there; a via with no mask settings
//! writes the mask images it always did.

use signex_types::pcb::{LayerDef, MaskExpansion, PcbBoard, ViaType};
use signex_types::pcb_pad_mask::MaskValue;

use super::fixture::fixture_board;
use super::{FabSet, file, generated};

const TOP: &str = "fab-soldermask-top.gbr";
const BOTTOM: &str = "fab-soldermask-bottom.gbr";

/// The fixture via's flash; nothing else of the fixture sits there.
const VIA_AT: &str = "X15000000Y-5000000D03*";

/// Whether the mask image `name` opens the fixture via.
fn opens(set: &FabSet, name: &str) -> bool {
    file(set, name).is_some_and(|image| image.lines().any(|l| l == VIA_AT))
}

/// The diameters, as written, of the via openings the mask image `name`
/// defines.
fn opening_sizes<'a>(set: &'a FabSet, name: &str) -> Vec<&'a str> {
    let lines: Vec<&str> = file(set, name).unwrap_or("").lines().collect();
    (lines.windows(2))
        .filter(|w| w[0] == "%TA.AperFunction,Other,ViaOpening*%")
        .filter_map(|w| w[1].split_once("C,"))
        .map(|(_, size)| size.trim_end_matches("*%"))
        .collect()
}

/// The mask field (columns 73-74) of the netlist's via record.
fn via_access(set: &FabSet) -> String {
    let netlist = file(set, "fab-netlist.ipc").expect("the test netlist");
    let line = (netlist.lines())
        .find(|l| l.starts_with("317") && l.get(20..).is_some_and(|r| r.starts_with("VIA")))
        .unwrap_or_else(|| panic!("a via record: {netlist}"));
    line[72..74].to_string()
}

fn open_on(top: bool, bottom: bool) -> PcbBoard {
    let mut board = fixture_board();
    let via = &mut board.vias[0].attributes;
    via.top.tented = !top;
    via.bottom.tented = !bottom;
    board
}

#[test]
fn a_via_with_no_mask_settings_writes_the_mask_images_it_always_did() {
    let board = fixture_board();
    assert!(board.vias[0].attributes.is_default());
    let mut without = board.clone();
    without.vias.clear();
    let (with_via, without_via) = (generated(&board), generated(&without));
    for name in [TOP, BOTTOM] {
        assert_eq!(file(&with_via, name), file(&without_via, name), "{name}");
        assert!(opening_sizes(&with_via, name).is_empty(), "{name}");
    }
    assert_eq!(via_access(&with_via), "S3", "covered on both faces");
}

#[test]
fn a_via_open_on_one_side_opens_that_mask_only() {
    let set = generated(&open_on(true, false));
    assert!(opens(&set, TOP));
    assert_eq!(opening_sizes(&set, TOP), ["0.6"], "the via's own diameter");
    assert!(!opens(&set, BOTTOM));
    assert_eq!(via_access(&set), "S2", "open on the top only");

    let set = generated(&open_on(false, true));
    assert!(!opens(&set, TOP) && opens(&set, BOTTOM));
    assert_eq!(via_access(&set), "S1", "open on the bottom only");
}

#[test]
fn a_via_open_on_both_sides_opens_both_masks() {
    let set = generated(&open_on(true, true));
    for name in [TOP, BOTTOM] {
        assert!(opens(&set, name), "{name}");
        assert_eq!(opening_sizes(&set, name), ["0.6"], "{name}");
    }
    assert_eq!(via_access(&set), "S0");
}

#[test]
fn a_manual_expansion_grows_its_own_side() {
    let mut board = open_on(true, true);
    board.vias[0].attributes.top.expansion = MaskExpansion::Manual { mm: 0.05 };
    let set = generated(&board);
    assert_eq!(opening_sizes(&set, TOP), ["0.7"], "0.6 + 2 x 0.05");
    assert_eq!(opening_sizes(&set, BOTTOM), ["0.6"], "the rule: none");
}

#[test]
fn an_expansion_from_the_hole_edge_measures_from_the_drill() {
    let mut board = open_on(true, false);
    let via = &mut board.vias[0].attributes;
    via.from_hole_edge = true;
    via.top.expansion = MaskExpansion::Manual { mm: 0.1 };
    let set = generated(&board);
    assert_eq!(opening_sizes(&set, TOP), ["0.5"], "0.3 drill + 2 x 0.1");
}

#[test]
fn a_rule_expansion_takes_the_boards_mask_rule_as_pads_do() {
    let mut board = open_on(true, true);
    board.options.mask_expansion.solder = MaskValue::Length { mm: 0.05 };
    board.vias[0].attributes.bottom.expansion = MaskExpansion::Manual { mm: 0.0 };
    let set = generated(&board);
    assert_eq!(opening_sizes(&set, TOP), ["0.7"], "the rule's 0.05");
    assert_eq!(
        opening_sizes(&set, BOTTOM),
        ["0.6"],
        "its own 0 beats the rule"
    );
    // A percentage rule grows the via's diameter by its share.
    board.options.mask_expansion.solder = MaskValue::Percent { pct: 50.0 };
    let set = generated(&board);
    assert_eq!(opening_sizes(&set, TOP), ["0.9"], "0.6 + 50 %");
    // A rule that shrinks the opening to nothing opens nothing.
    board.options.mask_expansion.solder = MaskValue::Percent { pct: -100.0 };
    let set = generated(&board);
    assert!(!opens(&set, TOP));
    assert_eq!(via_access(&set), "S1", "open on the bottom only");
}

#[test]
fn an_opening_takes_the_vias_size_on_that_face() {
    let mut board = open_on(true, true);
    board.vias[0].layer_sizes = Some(signex_types::pcb::LayerSizes::TopMiddleBottom {
        top: 0.8,
        middle: 0.6,
        bottom: 0.7,
    });
    let set = generated(&board);
    assert_eq!(opening_sizes(&set, TOP), ["0.8"], "the top's own size");
    assert_eq!(
        opening_sizes(&set, BOTTOM),
        ["0.7"],
        "the bottom's own size"
    );
}

#[test]
fn a_removed_ring_opens_round_the_bare_barrel() {
    let mut board = open_on(true, true);
    board.vias[0].removed_rings = vec!["TopCopper".into()];
    board.vias[0].attributes.top.expansion = MaskExpansion::Manual { mm: 0.05 };
    let set = generated(&board);
    assert_eq!(opening_sizes(&set, TOP), ["0.4"], "0.3 drill + 2 x 0.05");
    assert_eq!(
        opening_sizes(&set, BOTTOM),
        ["0.6"],
        "the bottom ring stays"
    );
}

#[test]
fn a_blind_via_opens_only_the_outer_side_it_reaches() {
    let mut board = open_on(true, true);
    board.layers.push(LayerDef {
        id: 1,
        name: "Inner1Copper".into(),
        layer_type: "signal".into(),
        display_name: String::new(),
    });
    let via = &mut board.vias[0];
    via.via_type = ViaType::Blind;
    via.layers = vec!["TopCopper".into(), "Inner1Copper".into()];
    let set = generated(&board);
    assert!(opens(&set, TOP));
    assert!(!opens(&set, BOTTOM), "the via does not reach the bottom");
    assert_eq!(via_access(&set), "S2");
}
