//! #4012: a pour whose fill could not be computed refuses the copper
//! outputs; a board whose fills all compute writes the bytes it always did
//! (the golden was written by the code before the refusal existed).

use pcb_geom::{FailedFill, Unfilled};
use signex_i18n_ids::{Arg, Translatable, ids};
use signex_types::output_job::GerberSettings;
use signex_types::pcb::{LayerDef, PcbBoard, Zone};
use signex_types::pcb_layer::CopperLayer;
use signex_types::pcb_panel::BoardPanel;
use signex_types::project::FabOutputKinds;
use signex_types::zone_keepout::KEEPOUT_FILL;
use signex_types::zone_pour::POUR_FILL;
use signex_types::zone_pour_shape::PourFillMode;
use uuid::Uuid;

use super::fixture::{fixture_board, p};
use super::{FabError, FabExtras, FabNote, FabOptions, FabSet, golden_path, zone};
use crate::fab::{
    BuildProblem, BuildRequest, FailedZone, OdbForm, build_files, generate, refused_message,
};

/// A pour of `net` on `layer` over `(x0, y0)..(x1, y1)` mm.
fn pour(n: u128, net: (u32, &str), layer: &str, rect: (f64, f64, f64, f64)) -> Zone {
    let (x0, y0, x1, y1) = rect;
    Zone {
        uuid: Uuid::from_u128(n),
        net: net.0,
        net_name: net.1.into(),
        fill_type: POUR_FILL.into(),
        clearance: 0.3,
        outline: vec![p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)],
        ..zone(layer)
    }
}

/// Every pour fills: a solid GND pour on the bottom, a hatched VCC pour on
/// top, a solid GND copper zone on top, and a pour outside the outline
/// whose fill computes and is empty.
fn poured_board() -> PcbBoard {
    let mut board = fixture_board();
    let hatched = Zone {
        fill_mode: PourFillMode::Hatched,
        hatch_width: 0.3,
        hatch_gap: 0.7,
        ..pour(91, (2, "VCC"), "TopCopper", (12.0, 1.0, 19.0, 4.0))
    };
    let solid = Zone {
        fill_type: "solid".into(),
        ..pour(92, (1, "GND"), "TopCopper", (1.0, 8.5, 3.0, 9.5))
    };
    board.zones = vec![
        pour(90, (1, "GND"), "BottomCopper", (0.0, 0.0, 20.0, 10.0)),
        hatched,
        solid,
        pour(93, (1, "GND"), "BottomCopper", (30.0, 0.0, 35.0, 5.0)),
    ];
    board
}

/// Gerber, IPC-2581 and the ODB++ folder, each file under a `=== <name>`
/// line.
fn copper_listing(board: &PcbBoard) -> String {
    let options = FabOptions {
        drill: false,
        centroid: false,
        test_netlist: false,
        odb: Some(OdbForm::Directory),
        ..FabOptions::all("fab")
    };
    let set = generate(board, &FabExtras::of_board(board), &options).expect("generates");
    set.files
        .iter()
        .map(|f| format!("=== {}\n{}", f.name, f.contents))
        .collect()
}

#[test]
fn a_board_whose_fills_all_compute_writes_the_bytes_it_always_did() {
    let actual = copper_listing(&poured_board());
    let path = golden_path("poured-board.txt");
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&path, &actual).expect("golden written");
        return;
    }
    let expected = std::fs::read_to_string(&path).expect("golden file");
    assert_eq!(
        actual, expected,
        "the copper outputs differ from the golden"
    );
}

/// `zone` hatched finer than the fill draws: its fill fails with
/// `Unfilled::Hatch` (as `zone_fill::shape_tests` does it).
fn too_fine(zone: Zone) -> Zone {
    Zone {
        fill_mode: PourFillMode::Hatched,
        hatch_width: 0.000_001,
        hatch_gap: 0.000_001,
        ..zone
    }
}

fn failed(n: u128, why: Unfilled) -> FailedFill {
    FailedFill {
        zone: Uuid::from_u128(n),
        why,
    }
}

/// What the whole set, or the outputs `options` picks, make of `board`
/// with its fills computed as Generate computes them.
fn generated(board: &PcbBoard, options: &FabOptions) -> Result<FabSet, FabError> {
    generate(board, &FabExtras::of_board(board), options)
}

fn all() -> FabOptions {
    FabOptions::all("fab")
}

/// Only `pick` of the copper outputs, and none of the others.
fn only(pick: fn(&mut FabOptions)) -> FabOptions {
    let mut options = FabOptions {
        gerber: false,
        drill: false,
        centroid: false,
        test_netlist: false,
        ipc2581: false,
        odb: None,
        ..all()
    };
    pick(&mut options);
    options
}

#[test]
fn a_failed_hatch_pour_alone_refuses_and_is_named_with_its_reason() {
    let mut board = fixture_board();
    board.zones = vec![too_fine(pour(
        94,
        (1, "GND"),
        "BottomCopper",
        (0.0, 0.0, 20.0, 10.0),
    ))];
    let refused = generated(&board, &all());
    assert_eq!(
        refused,
        Err(FabError::PourFillsFailed(vec![failed(94, Unfilled::Hatch)]))
    );
    let message = refused_message(&refused.expect_err("refused"));
    assert_eq!(message.id(), ids::FAB_OUTPUTS_POUR_FILLS_FAILED);
    let pours = message
        .args()
        .into_iter()
        .find(|(name, _)| *name == "pours");
    // The reason is the catalog's words (a nested message), not a token.
    let named = Translatable::new(ids::FAB_OUTPUTS_POUR_NOT_FILLED)
        .arg("pour", Uuid::from_u128(94).to_string())
        .arg("reason", "hatch");
    assert_eq!(pours.map(|(_, arg)| arg), Some(Arg::from(named)));
}

/// When both refusals apply, failed copper is named first: a board with a
/// failed pour and a track on a layer name this build does not know (#4216)
/// is refused for the pour; without the pour the same board is refused for
/// the unknown layer name.
#[test]
fn a_failed_pour_is_named_before_copper_on_an_unknown_layer_name() {
    let mut board = fixture_board();
    board.segments[0].layer = "Inner01Copper".into();
    board.zones = vec![too_fine(pour(
        94,
        (1, "GND"),
        "BottomCopper",
        (0.0, 0.0, 20.0, 10.0),
    ))];
    assert_eq!(
        generated(&board, &all()),
        Err(FabError::PourFillsFailed(vec![failed(94, Unfilled::Hatch)])),
        "the failed pour is named first"
    );

    board.zones.clear();
    assert!(
        matches!(generated(&board, &all()), Err(FabError::UnknownLayers(_))),
        "the unknown layer name refuses on its own"
    );
}

/// The case that passed silently: another zone holds copper, so the set
/// was written without the failed pour and no note said so.
#[test]
fn a_failed_hatch_pour_beside_a_solid_zone_refuses() {
    let mut board = poured_board();
    board.zones.push(too_fine(pour(
        94,
        (2, "VCC"),
        "TopCopper",
        (1.0, 1.0, 4.0, 4.0),
    )));
    assert_eq!(
        generated(&board, &all()),
        Err(FabError::PourFillsFailed(vec![failed(94, Unfilled::Hatch)]))
    );
}

#[test]
fn every_failed_pour_is_named_in_board_order() {
    let mut board = poured_board();
    let no_outline = Zone {
        outline: vec![p(1.0, 1.0), p(2.0, 1.0)],
        ..pour(95, (1, "GND"), "TopCopper", (0.0, 0.0, 1.0, 1.0))
    };
    board.zones.insert(1, no_outline);
    board.zones.push(too_fine(pour(
        94,
        (2, "VCC"),
        "TopCopper",
        (1.0, 1.0, 4.0, 4.0),
    )));
    assert_eq!(
        generated(&board, &all()),
        Err(FabError::PourFillsFailed(vec![
            failed(95, Unfilled::Outline),
            failed(94, Unfilled::Hatch),
        ]))
    );
}

/// Gerber, IPC-2581 and ODB++ each carry pour copper, so each alone is
/// refused; drill files hold none and are still written.
#[test]
fn each_copper_output_is_refused_on_its_own() {
    let mut board = poured_board();
    board.zones.push(too_fine(pour(
        94,
        (2, "VCC"),
        "TopCopper",
        (1.0, 1.0, 4.0, 4.0),
    )));
    let refusal = Err(FabError::PourFillsFailed(vec![failed(94, Unfilled::Hatch)]));
    for options in [
        only(|o| o.gerber = true),
        only(|o| o.ipc2581 = true),
        only(|o| o.odb = Some(OdbForm::Archive)),
        only(|o| o.odb = Some(OdbForm::Directory)),
    ] {
        assert_eq!(generated(&board, &options), refusal, "{options:?}");
    }
    let drill = generated(&board, &only(|o| o.drill = true)).expect("drill is written");
    assert!(!drill.files.is_empty());
}

/// #2523, #2506: a shelved or unfilled pour is the user's choice, not a
/// failure: the set is written as before, the unfilled pour noted.
#[test]
fn a_shelved_or_unfilled_pour_is_written_as_before() {
    let mut board = poured_board();
    board.zones.push(Zone {
        shelved: true,
        ..too_fine(pour(94, (2, "VCC"), "TopCopper", (1.0, 1.0, 4.0, 4.0)))
    });
    assert!(generated(&board, &all()).expect("written").notes.is_empty());
    board.zones.push(Zone {
        unfilled: true,
        ..too_fine(pour(95, (2, "VCC"), "TopCopper", (5.0, 1.0, 8.0, 4.0)))
    });
    let set = generated(&board, &all()).expect("written");
    assert_eq!(set.notes, vec![FabNote::ZonesNotFilled { count: 1 }]);
}

/// The poured board's last pour lies outside the outline: its fill computed
/// and holds no copper, which is no failure.
#[test]
fn a_fill_that_computed_and_holds_no_copper_is_no_failure() {
    let board = poured_board();
    let fills = pcb_geom::zone_fills(&board);
    assert!(fills.of(3).is_some_and(|f| f.pieces.is_empty()), "empty");
    assert!(FabExtras::of_board(&board).failed_fills.is_empty());
    assert!(generated(&board, &all()).is_ok());
}

/// [`poured_board`] with a failed hatch pour on the top copper.
fn with_failed_top_pour() -> PcbBoard {
    let mut board = poured_board();
    board.zones.push(too_fine(pour(
        94,
        (2, "VCC"),
        "TopCopper",
        (1.0, 1.0, 4.0, 4.0),
    )));
    board
}

/// Gerber alone, writing the images `layers` names.
fn gerber_of(layers: &[&str]) -> FabOptions {
    let mut options = only(|o| o.gerber = true);
    options.gerber_settings = GerberSettings {
        layers: Some(layers.iter().map(|id| id.to_string()).collect()),
        ..GerberSettings::default()
    };
    options
}

/// Review of #4012: a Gerber set is refused only when it writes the copper
/// layer of a failed pour; a set of silk and mask, or of other copper,
/// holds nothing the pour would have changed.
#[test]
fn a_gerber_set_is_refused_only_when_it_writes_the_failed_pours_layer() {
    let board = with_failed_top_pour();
    let refusal = Err(FabError::PourFillsFailed(vec![failed(94, Unfilled::Hatch)]));
    let silk_and_mask = generated(&board, &gerber_of(&["legend-top", "soldermask-top"]));
    assert!(silk_and_mask.is_ok(), "{silk_and_mask:?}");
    let bottom = generated(&board, &gerber_of(&["copper-bottom", "profile"]));
    assert!(bottom.is_ok(), "{bottom:?}");
    assert_eq!(generated(&board, &gerber_of(&["copper-top"])), refusal);
    assert_eq!(generated(&board, &gerber_of(&["copper"])), refusal);
}

/// [`poured_board`] with a solid zone on the top copper whose last corner is
/// beyond the 1 km the geometry holds; the board format stores it.
fn with_unconvertible_solid_zone() -> PcbBoard {
    let mut board = poured_board();
    board.zones.push(Zone {
        fill_type: "solid".into(),
        outline: vec![p(1.0, 1.0), p(4.0, 1.0), p(2_000_000.0, 4.0)],
        ..pour(96, (2, "VCC"), "TopCopper", (0.0, 0.0, 1.0, 1.0))
    });
    board
}

/// #4211: a solid zone the geometry cannot hold, beside zones that hold
/// copper, was left out of the set and no note said so.
#[test]
fn an_unconvertible_solid_zone_refuses_each_copper_output() {
    let board = with_unconvertible_solid_zone();
    for options in [
        only(|o| o.gerber = true),
        only(|o| o.ipc2581 = true),
        only(|o| o.odb = Some(OdbForm::Archive)),
        only(|o| o.odb = Some(OdbForm::Directory)),
    ] {
        assert_eq!(generated(&board, &options), zone_refusal(), "{options:?}");
    }
    for options in [only(|o| o.drill = true), only(|o| o.centroid = true)] {
        let set = generated(&board, &options).expect("a set without copper is written");
        assert!(!set.files.is_empty(), "{options:?}");
    }
}

/// What a set that would write [`with_unconvertible_solid_zone`]'s top
/// copper answers.
fn zone_refusal() -> Result<FabSet, FabError> {
    Err(FabError::ZoneOutlinesFailed(vec![FailedZone {
        zone: Uuid::from_u128(96),
        copper: CopperLayer::Top,
        number: 1,
    }]))
}

/// #4211: alone, the zone was noted as not filled and the set was written.
#[test]
fn an_unconvertible_solid_zone_alone_refuses_naming_its_layer() {
    let mut board = with_unconvertible_solid_zone();
    board.zones.retain(|z| z.uuid == Uuid::from_u128(96));
    let refused = generated(&board, &all());
    assert_eq!(refused, zone_refusal());
    let message = refused_message(&refused.expect_err("refused"));
    assert_eq!(message.id(), ids::FAB_OUTPUTS_ZONES_FAILED);
    let named = Translatable::new(ids::FAB_OUTPUTS_ZONE_NOT_HELD)
        .arg("zone", Uuid::from_u128(96).to_string())
        .arg(
            "layer",
            Translatable::new(ids::PCB_LAYER_COPPER_TOP).arg("number", 1_u32),
        );
    assert_eq!(
        message.args(),
        [("count", Arg::from(1_usize)), ("zones", Arg::from(named))]
    );
}

/// #2569: the refusal numbers an inner layer by its place in the stack, not
/// by its token.
#[test]
fn an_unconvertible_solid_zone_is_named_by_its_layers_stack_place() {
    let mut board = with_unconvertible_solid_zone();
    let layer = |name: &str| LayerDef {
        id: 0,
        name: name.into(),
        layer_type: "signal".into(),
        display_name: String::new(),
    };
    board.layers = ["TopCopper", "Inner1Copper", "Inner5Copper", "BottomCopper"]
        .map(layer)
        .to_vec();
    board.zones.last_mut().expect("a zone").layer = "Inner5Copper".into();
    let failed = FabExtras::of_board(&board).failed_zones;
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].number, 3);
}

#[test]
fn a_gerber_set_is_refused_only_when_it_writes_the_unconvertible_zones_layer() {
    let board = with_unconvertible_solid_zone();
    for layers in [
        &["legend-top", "soldermask-top"],
        &["copper-bottom", "profile"],
    ] {
        let set = generated(&board, &gerber_of(layers));
        assert!(set.is_ok(), "{layers:?}: {set:?}");
    }
    assert_eq!(
        generated(&board, &gerber_of(&["copper-top"])),
        zone_refusal()
    );
}

/// A keepout holds no copper, so one the geometry cannot hold leaves none
/// out.
#[test]
fn an_unconvertible_keepout_is_no_missing_copper() {
    let mut board = with_unconvertible_solid_zone();
    let zone = board.zones.last_mut().expect("a zone");
    zone.fill_type = KEEPOUT_FILL.into();
    assert!(FabExtras::of_board(&board).failed_zones.is_empty());
}

/// #4211: a usable hole lies inside the outline, so an outline at the edge
/// of what the geometry holds still converts with its hole.
#[test]
fn a_usable_hole_converts_whenever_its_outline_does() {
    let far = 1_000_000.0;
    let solid = Zone {
        fill_type: "solid".into(),
        outline: vec![p(0.0, 0.0), p(far, 0.0), p(far, far), p(0.0, far)],
        holes: vec![vec![
            p(1.0, 1.0),
            p(far - 0.000_001, 1.0),
            p(far - 0.000_001, far - 0.000_001),
        ]],
        ..pour(97, (1, "GND"), "TopCopper", (0.0, 0.0, 1.0, 1.0))
    };
    assert_eq!(solid.usable_holes(), [0]);
    let area = pcb_geom::zone_area(&solid).expect("converts");
    assert_eq!(area.holes.len(), 1);
}

/// #4211: a whole-panel set names the zone of the board once, as for pours.
#[test]
fn a_panel_refusal_names_each_solid_zone_of_the_board_once() {
    let mut board = with_unconvertible_solid_zone();
    board.options.panel = Some(BoardPanel::default());
    let request = BuildRequest {
        kinds: &FabOutputKinds::default(),
        name: "fab",
        whole_panel: true,
        designator_standard: None,
        gerber: &GerberSettings::default(),
        edge_gaps: &pcb_geom::EdgeGaps::none(),
        drc: &signex_types::output_job::DrcStatus::NotChecked,
    };
    let refused = build_files(board, &request).err();
    let want = zone_refusal().expect_err("a refusal");
    assert_eq!(refused, Some(BuildProblem::Refused(want)));
}

/// Review of #4012: a whole-panel set names each failed pour once, by the
/// board's own id, not once per copy by the copy's id.
#[test]
fn a_panel_refusal_names_each_pour_of_the_board_once() {
    let mut board = with_failed_top_pour();
    board.options.panel = Some(BoardPanel::default());
    let kinds = FabOutputKinds::default();
    let gerber = GerberSettings::default();
    let request = BuildRequest {
        kinds: &kinds,
        name: "fab",
        whole_panel: true,
        designator_standard: None,
        gerber: &gerber,
        edge_gaps: &pcb_geom::EdgeGaps::none(),
        drc: &signex_types::output_job::DrcStatus::NotChecked,
    };
    let refused = build_files(board, &request).err();
    let want = FabError::PourFillsFailed(vec![failed(94, Unfilled::Hatch)]);
    assert_eq!(refused, Some(BuildProblem::Refused(want)));
}
