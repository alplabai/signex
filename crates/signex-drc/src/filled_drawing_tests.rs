//! #4326: a filled drawing (#4324) is measured by its area: a silkscreen
//! block over a pad is silkscreen on the pad though its outline is clear,
//! and a filled solder mask area is a mask opening the sliver check sees.
//! The same drawings unfilled are measured by their stroke, as before.

use signex_types::pcb::{BoardGraphic, PadType, PcbBoard, Point};
use signex_types::pcb_pad_mask::MaskValue;
use signex_types::violation::Severity;

use super::tests::{board, footprint, id, pad};
use super::*;

/// U1 with one 1 x 1 mm surface pad at the origin, and a board rectangle on
/// `layer` from `a` to `b`, `filled` or not.
fn with_rect(layer: &str, a: (f64, f64), b: (f64, f64), width: f64, filled: bool) -> PcbBoard {
    let mut copper = pad(1, (0.0, 0.0), 1, PadType::Smd, "TopCopper");
    // Its mask opening is the pad itself, whatever the board's default.
    copper.mask.solder = Some(MaskValue::Length { mm: 0.0 });
    let mut board = board(vec![footprint(1, vec![copper])], vec![], vec![]);
    board.graphics.push(BoardGraphic {
        uuid: id(70),
        graphic_type: "rect".into(),
        layer: layer.into(),
        width,
        start: Some(Point::new(a.0, a.1)),
        end: Some(Point::new(b.0, b.1)),
        center: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        locked: false,
        end_cap: Default::default(),
        filled,
    });
    board
}

fn kinds_with(b: &PcbBoard, limit: Limit) -> Vec<ViolationKind> {
    let rule = UserRule {
        name: "limit".into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits: vec![limit],
    };
    let rules = DrcRules::new(200_000).with_user_rules(b, &[], vec![rule]);
    (run(b, &rules).violations.into_iter())
        .map(|v| v.kind)
        .collect()
}

/// A 6 x 6 mm silkscreen block centred on the pad: its outline is 2.5 mm
/// from the pad, its area covers it.
#[test]
fn a_filled_silk_block_over_a_pad_is_found_though_its_outline_is_clear() {
    let block = |filled| with_rect("TopSilkscreen", (-3.0, -3.0), (3.0, 3.0), 0.1, filled);
    let limit = Limit::MinSilkToPad(200_000);
    let filled = kinds_with(&block(true), limit);
    assert!(filled.contains(&ViolationKind::SilkToPad), "{filled:?}");
    let outline = kinds_with(&block(false), limit);
    assert!(!outline.contains(&ViolationKind::SilkToPad), "{outline:?}");
}

/// A filled solder mask area 0.05 mm from the pad's opening leaves a strip
/// of mask under a 0.1 mm sliver rule; the same rectangle unfilled opens
/// nothing.
#[test]
fn a_filled_mask_area_makes_a_sliver_with_a_pad_opening() {
    let area = |filled| with_rect("TopSolderMask", (0.55, -0.5), (2.0, 0.5), 0.0, filled);
    let limit = Limit::MinMaskSliver(100_000);
    let filled = kinds_with(&area(true), limit);
    assert!(filled.contains(&ViolationKind::MaskSliver), "{filled:?}");
    let outline = kinds_with(&area(false), limit);
    assert!(!outline.contains(&ViolationKind::MaskSliver), "{outline:?}");
}
