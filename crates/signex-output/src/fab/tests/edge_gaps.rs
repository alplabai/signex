//! #4299: the fabrication files hold each pour kept the board-edge
//! clearance of its rule from the outline and from the through cutouts,
//! the copper the design rule check measures. A board whose rules set no
//! edge clearance is written as before.

use pcb_geom::EdgeGaps;
use signex_drc::{DrcRules, Limit, NetScope, UserRule};
use signex_types::output_job::GerberSettings;
use signex_types::pcb::{NetDef, PcbBoard, Point, Zone};
use signex_types::pcb_panel::BoardPanel;
use signex_types::pcb_sketch::{BoardSketch, PcbCutout};
use signex_types::project::FabOutputKinds;
use signex_types::violation::Severity;
use signex_types::zone_pour::POUR_FILL;
use uuid::Uuid;

use super::fixture::{empty_board, p};
use super::zone;
use crate::fab::{BuildRequest, FabExtras, build_files};

/// The rule's 0.3 mm, in mm and nm.
const GAP_MM: f64 = 0.3;
const GAP_NM: i64 = 300_000;
const CUTOUT: (f64, f64, f64, f64) = (8.0, 4.0, 12.0, 6.0);

/// A 20 x 10 mm board with one GND pour drawn past its outline on every
/// side, and a through cutout when `cutout`.
fn poured(cutout: bool) -> PcbBoard {
    let mut board = empty_board();
    board.outline = vec![p(0.0, 0.0), p(20.0, 0.0), p(20.0, 10.0), p(0.0, 10.0)];
    board.nets = vec![NetDef {
        number: 1,
        name: "GND".into(),
    }];
    board.zones = vec![Zone {
        uuid: Uuid::from_u128(4299),
        fill_type: POUR_FILL.into(),
        clearance: 0.2,
        outline: vec![p(-5.0, -5.0), p(25.0, -5.0), p(25.0, 15.0), p(-5.0, 15.0)],
        ..zone("TopCopper")
    }];
    if cutout {
        let (x0, y0, x1, y1) = CUTOUT;
        board.sketch = Some(BoardSketch {
            cutouts: vec![PcbCutout {
                uuid: Uuid::from_u128(50),
                boundary: vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)],
                edge_radius: 0.0,
                through: true,
                depth: None,
                side: Default::default(),
            }],
            ..Default::default()
        });
    }
    board
}

/// The rules of `board` with the written rules `limits`, board-wide.
fn rules(board: &PcbBoard, limits: Vec<Limit>) -> DrcRules {
    let rule = UserRule {
        name: "written".into(),
        severity: Severity::Error,
        message: None,
        nets: NetScope::Board,
        layers: None,
        pair: None,
        limits,
    };
    DrcRules::new(200_000).with_user_rules(board, &[], vec![rule])
}

/// The gaps of `on edge require clearance >= 0.3mm`.
fn edge_gaps(board: &PcbBoard) -> EdgeGaps {
    rules(board, vec![Limit::MinEdgeClearance(GAP_NM)]).pour_edge_gaps(board)
}

/// Every point of every ring of the pour's copper in the files.
fn fill_points(extras: &FabExtras) -> Vec<Point> {
    let regions = extras.zone_fills.iter();
    let rings = regions.flat_map(|r| std::iter::once(&r.outline).chain(&r.holes));
    let points: Vec<Point> = rings.flatten().copied().collect();
    assert!(!points.is_empty(), "the pour holds copper");
    points
}

/// How far `at` lies from the rectangle `(x0, y0, x1, y1)`, mm.
fn from_rect(at: Point, (x0, y0, x1, y1): (f64, f64, f64, f64)) -> f64 {
    let dx = (x0 - at.x).max(at.x - x1).max(0.0);
    let dy = (y0 - at.y).max(at.y - y1).max(0.0);
    dx.hypot(dy)
}

/// The top copper image `build_files` writes for `board`, the pours kept
/// `gaps`, made from the board's panel when `whole_panel`.
fn top_copper(board: PcbBoard, gaps: &EdgeGaps, whole_panel: bool) -> Vec<u8> {
    let kinds = FabOutputKinds {
        gerber: true,
        ..FabOutputKinds::default()
    };
    let request = BuildRequest {
        kinds: &kinds,
        name: "fab",
        whole_panel,
        designator_standard: None,
        gerber: &GerberSettings::default(),
        edge_gaps: gaps,
        drc: &signex_types::output_job::DrcStatus::NotChecked,
    };
    let built = build_files(board, &request).expect("built");
    let file = built
        .files
        .into_iter()
        .find(|f| f.name == "fab-copper-l1-top.gbr");
    file.expect("the top copper image").bytes
}

#[test]
fn a_pour_keeps_the_edge_rules_gap_from_the_outline_in_the_fab_fill() {
    let board = poured(false);
    let extras = FabExtras::of_board_keeping_edges(&board, &edge_gaps(&board));
    for at in fill_points(&extras) {
        let inside = at.x.min(at.y).min(20.0 - at.x).min(10.0 - at.y);
        assert!(
            inside >= GAP_MM - 1e-9,
            "{at:?} is {inside} mm from the edge"
        );
    }
    // Without the gap the fill reaches the outline.
    let plain = FabExtras::of_board(&board);
    assert!(fill_points(&plain).iter().any(|at| at.x.abs() < 1e-9));
}

#[test]
fn a_pour_keeps_the_edge_rules_gap_from_a_cutout_in_the_fab_fill() {
    let board = poured(true);
    let extras = FabExtras::of_board_keeping_edges(&board, &edge_gaps(&board));
    for at in fill_points(&extras) {
        let off = from_rect(at, CUTOUT);
        assert!(off >= GAP_MM - 1e-9, "{at:?} is {off} mm from the cutout");
    }
    let plain = FabExtras::of_board(&board);
    let nearest = (fill_points(&plain).into_iter())
        .map(|at| from_rect(at, CUTOUT))
        .fold(f64::INFINITY, f64::min);
    assert!(
        nearest < GAP_MM,
        "without the gap the fill reaches the cutout"
    );
}

/// The Gerber `build_files` writes is the kept fill, not the one before.
#[test]
fn the_copper_gerber_holds_the_kept_fill() {
    let gaps = edge_gaps(&poured(false));
    let kept = top_copper(poured(false), &gaps, false);
    assert_ne!(kept, top_copper(poured(false), &EdgeGaps::none(), false));
    // The kept outline corner (0.3 mm in, plus the rounding allowance) is
    // drawn; the outline's own corner is not a fill vertex any more.
    let text = String::from_utf8(kept).expect("a Gerber is text");
    let region = &text[text.find("G36*").expect("the pour's region")..];
    assert!(!region.contains("X0Y0D0"), "{region}");
}

/// A panel's copy of the pour keeps its source pour's gap from its own
/// copy's outline, under the net the copy is renumbered to; the panel's
/// outline is its frame, which alone would let a copy's pour fill across
/// its own edge into the gap between the copies.
#[test]
fn a_panel_copy_of_a_pour_keeps_the_edge_gap() {
    let board = poured(false);
    let gaps = edge_gaps(&board);
    panel_copies_keep(board, &gaps, GAP_MM);
}

/// #4380: a pour's own edge clearance goes with each panel copy, kept from
/// that copy's outline, with no edge rule and in place of a smaller one.
#[test]
fn a_panel_copy_of_a_pour_keeps_its_own_edge_clearance() {
    let mut board = poured(false);
    board.zones[0].edge_clearance = Some(0.5);
    panel_copies_keep(board.clone(), &EdgeGaps::none(), 0.5);
    let gaps = edge_gaps(&board);
    panel_copies_keep(board, &gaps, 0.5);
}

/// #4380: an own value below the rule is the copies' gap too: their copper
/// comes closer to their own outlines than the 0.3 mm rule, down to it.
#[test]
fn a_panel_copy_of_a_pour_keeps_its_own_edge_clearance_below_the_rule() {
    let mut board = poured(false);
    board.zones[0].edge_clearance = Some(0.1);
    let gaps = edge_gaps(&board);
    let nearest = panel_copies_keep(board, &gaps, 0.1);
    assert!(
        nearest < GAP_MM - 1e-6,
        "closer than the rule: {nearest} mm"
    );
}

/// The line `pour_edge_gaps` says for `board` with `texts` rule texts and
/// `written` rules not applied.
fn left_out_line(board: &PcbBoard, texts: usize, written: usize) -> Option<String> {
    let mut rules = rules(board, vec![Limit::MinEdgeClearance(GAP_NM)]);
    rules.texts_not_applied = texts;
    rules.rules_not_applied = written;
    crate::fab::pour_edge_gaps(board, Ok(&rules), crate::fab::GaplessPours::Written).1
}

/// #4389: rules not applied are said only for a board with pours, naming
/// each count that is not 0, singular or plural.
#[test]
fn rules_not_applied_are_said_only_for_a_board_with_pours() {
    let board = poured(false);
    assert_eq!(left_out_line(&board, 0, 0), None, "all apply");
    let said = |texts, written| left_out_line(&board, texts, written).expect("a line");
    let text = said(1, 0);
    assert!(text.ends_with(": 1 rule text is not applied"), "{text}");
    let plural = said(0, 2);
    assert!(plural.ends_with(": 2 rules are not applied"), "{plural}");
    let both = said(1, 1);
    let tail = ": 1 rule text and 1 rule are not applied";
    assert!(both.ends_with(tail), "{both}");
    let lead = "the pours are written with only the board-edge clearance";
    assert!(both.starts_with(lead), "{both}");
    let mut bare = poured(false);
    bare.zones.clear();
    assert_eq!(left_out_line(&bare, 1, 1), None, "no pour, no line");
}

/// #4389: a shelved pour writes no copper, so rules not applied to it are
/// not said, as the edge rule's own scope leaves it out.
#[test]
fn rules_not_applied_are_not_said_for_a_shelved_pour() {
    let mut board = poured(false);
    board.zones[0].shelved = true;
    assert_eq!(left_out_line(&board, 1, 1), None, "no filling pour");
}

/// Review of #4389, control: on the single board an own value of 0 fills
/// up to the outline and not past it, with the edge rule on.
#[test]
fn edge_clearance_0_stops_at_the_outline_of_a_single_board() {
    let mut board = poured(false);
    board.zones[0].edge_clearance = Some(0.0);
    let extras = FabExtras::of_board_keeping_edges(&board, &edge_gaps(&board));
    let points = fill_points(&extras);
    assert!(!points.is_empty());
    let nearest = (points.iter())
        .map(|at| at.x.min(at.y).min(20.0 - at.x).min(10.0 - at.y))
        .fold(f64::INFINITY, f64::min);
    assert!(nearest.abs() < 1e-6, "at the outline: {nearest} mm");
}

/// Review of #4389: on a panel the same pour stops at its own copy's
/// outline too.
#[test]
fn a_panel_copy_of_a_pour_with_edge_clearance_0_stops_at_its_own_outline() {
    let mut board = poured(false);
    board.zones[0].edge_clearance = Some(0.0);
    let gaps = edge_gaps(&board);
    panel_copies_keep(board, &gaps, 0.0);
}

/// Every copy of `board`'s pour on its default panel, filled with `gaps`
/// as the files are, keeps at least `mm` from its own copy's outline; the
/// nearest any copy's copper comes, mm.
fn panel_copies_keep(mut board: PcbBoard, gaps: &EdgeGaps, mm: f64) -> f64 {
    let panel = BoardPanel::default();
    board.options.panel = Some(panel);
    let copies = pcb_geom::panel::layout(&board.outline, &panel)
        .expect("the panel lays out")
        .copies;
    let kinds = FabOutputKinds {
        gerber: true,
        ..FabOutputKinds::default()
    };
    let request = BuildRequest {
        kinds: &kinds,
        name: "fab",
        whole_panel: true,
        designator_standard: None,
        gerber: &GerberSettings::default(),
        edge_gaps: gaps,
        drc: &signex_types::output_job::DrcStatus::NotChecked,
    };
    let built = build_files(board, &request).expect("built");
    // The copper the files hold: the fill of the panel with its gaps.
    let extras = FabExtras::of_board_keeping_edges(&built.board, &built.edge_gaps);
    let mut filled = vec![false; copies.len()];
    let mut nearest = f64::INFINITY;
    for region in &extras.zone_fills {
        let copy: usize = (region.net_name.strip_prefix("GND/"))
            .and_then(|n| n.parse().ok())
            .unwrap_or_else(|| panic!("a copy's GND, not {:?}", region.net_name));
        let offset = copies[copy - 1].to_mm();
        filled[copy - 1] = true;
        let rings = std::iter::once(&region.outline).chain(&region.holes);
        for at in rings.flatten() {
            let (x, y) = (at.x - offset.x, at.y - offset.y);
            let inside = x.min(y).min(20.0 - x).min(10.0 - y);
            assert!(
                inside >= mm - 1e-9,
                "copy {copy}: {at:?} is {inside} mm inside its own outline"
            );
            nearest = nearest.min(inside);
        }
    }
    assert_eq!(filled, vec![true; copies.len()], "every copy's pour fills");
    nearest
}

/// Rules with no edge clearance keep no gap: the files are the bytes they
/// were.
#[test]
fn a_board_without_an_edge_rule_writes_the_bytes_it_did() {
    let board = poured(true);
    let gaps = rules(&board, vec![Limit::MinTrackWidth(GAP_NM)]).pour_edge_gaps(&board);
    assert!(gaps.is_empty());
    let before = top_copper(board.clone(), &EdgeGaps::none(), false);
    assert_eq!(top_copper(board.clone(), &gaps, false), before);
    assert_eq!(
        FabExtras::of_board_keeping_edges(&board, &gaps),
        FabExtras::of_board(&board)
    );
}
