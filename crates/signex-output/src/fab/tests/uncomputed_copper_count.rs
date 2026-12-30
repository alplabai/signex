//! #4232: copper that could not be computed (a failed pour, #4012, or a
//! solid zone the geometry cannot hold, #4211) on an inner layer the
//! board's layer list does not hold still counts toward the copper stack.
//! A set that is still written (drill files, a Gerber set without that
//! layer) numbers the layers as the board has them; an ordinary board's
//! count is unchanged.

use signex_types::output_job::GerberSettings;
use signex_types::pcb::{PcbBoard, Zone};
use signex_types::pcb_layer::{CopperLayer, InnerCopper};
use signex_types::zone_pour::POUR_FILL;
use signex_types::zone_pour_shape::PourFillMode;
use uuid::Uuid;

use super::fixture::{fixture_board, p};
use super::{FabError, FabExtras, FabOptions, FabSet, file, zone};
use crate::fab::generate;

/// A GND pour on Inner1 hatched finer than the fill draws: its fill fails.
fn failed_pour() -> Zone {
    Zone {
        uuid: Uuid::from_u128(94),
        fill_type: POUR_FILL.into(),
        clearance: 0.3,
        outline: vec![p(1.0, 1.0), p(4.0, 1.0), p(4.0, 4.0), p(1.0, 4.0)],
        fill_mode: PourFillMode::Hatched,
        hatch_width: 0.000_001,
        hatch_gap: 0.000_001,
        ..zone("Inner1Copper")
    }
}

/// A solid GND zone on Inner1 whose last corner is beyond the 1 km the
/// geometry holds.
fn unconvertible_zone() -> Zone {
    Zone {
        uuid: Uuid::from_u128(96),
        fill_type: "solid".into(),
        outline: vec![p(1.0, 1.0), p(4.0, 1.0), p(2_000_000.0, 4.0)],
        ..zone("Inner1Copper")
    }
}

/// The fixture board, whose layer list holds no Inner1, with `zone` as the
/// only item on Inner1.
fn board_with(zone: Zone) -> PcbBoard {
    let mut board = fixture_board();
    assert!(
        !board.layers.iter().any(|def| def.name == "Inner1Copper"),
        "the layer list omits Inner1"
    );
    board.zones = vec![zone];
    board
}

fn set_of(board: &PcbBoard, options: &FabOptions) -> FabSet {
    generate(board, &FabExtras::of_board(board), options).expect("the set is written")
}

/// The drill files and the job file alone.
fn drill_only() -> FabOptions {
    FabOptions {
        gerber: false,
        drill: true,
        centroid: false,
        test_netlist: false,
        ipc2581: false,
        odb: None,
        ..FabOptions::all("fab")
    }
}

/// Gerber alone, writing only the bottom copper.
fn bottom_copper_only() -> FabOptions {
    FabOptions {
        gerber: true,
        drill: false,
        gerber_settings: GerberSettings {
            layers: Some(vec!["copper-bottom".to_string()]),
            ..GerberSettings::default()
        },
        ..drill_only()
    }
}

#[test]
fn a_drill_set_counts_the_layer_of_uncomputed_copper() {
    for zone in [failed_pour(), unconvertible_zone()] {
        let uuid = zone.uuid;
        let set = set_of(&board_with(zone), &drill_only());
        let pth = file(&set, "fab-pth.drl").expect("plated file");
        assert!(
            pth.contains("; #@! TF.FileFunction,Plated,1,3,PTH\n"),
            "{uuid}: {pth}"
        );
        let job = file(&set, "fab-job.gbrjob").expect("job file");
        assert!(job.contains("\"LayerNumber\": 3,"), "{uuid}: {job}");
    }
}

#[test]
fn a_gerber_set_without_the_layer_numbers_the_bottom_as_the_third() {
    for zone in [failed_pour(), unconvertible_zone()] {
        let uuid = zone.uuid;
        let set = set_of(&board_with(zone), &bottom_copper_only());
        assert!(
            file(&set, "fab-copper-l3-bottom.gbr").is_some(),
            "{uuid}: {:?}",
            set.files.iter().map(|f| &f.name).collect::<Vec<_>>()
        );
    }
}

#[test]
fn an_ordinary_board_keeps_its_count() {
    let set = set_of(&fixture_board(), &drill_only());
    let pth = file(&set, "fab-pth.drl").expect("plated file");
    assert!(
        pth.contains("; #@! TF.FileFunction,Plated,1,2,PTH\n"),
        "{pth}"
    );
    let job = file(&set, "fab-job.gbrjob").expect("job file");
    assert!(job.contains("\"LayerNumber\": 2,"), "{job}");
}

/// A track on unlisted Inner1 and an unconvertible solid zone on unlisted
/// Inner2: the stack is top, Inner1, Inner2, bottom, so Inner2 is L3. The
/// board's own layer list alone would have numbered it 2.
fn zone_under_an_unlisted_track() -> PcbBoard {
    let mut board = board_with(Zone {
        layer: "Inner2Copper".into(),
        ..unconvertible_zone()
    });
    let mut track = board.segments[0].clone();
    track.uuid = Uuid::from_u128(31);
    track.layer = "Inner1Copper".into();
    board.segments.push(track);
    board
}

#[test]
fn a_refused_zone_is_numbered_as_the_set_names_its_layer() {
    let board = zone_under_an_unlisted_track();
    let failed = FabExtras::of_board(&board).failed_zones;
    assert_eq!(failed.len(), 1);
    assert_eq!(failed[0].number, 3);
    let refused = generate(
        &board,
        &FabExtras::of_board(&board),
        &FabOptions::all("fab"),
    );
    let Err(FabError::ZoneOutlinesFailed(zones)) = refused else {
        panic!("refused for the zone: {refused:?}");
    };
    assert_eq!(zones.len(), 1);
    assert_eq!(
        (zones[0].copper, zones[0].number),
        (CopperLayer::Inner(inner(2)), 3)
    );
    // The set that is still written names the layers by the same stack.
    let set = set_of(&board, &bottom_copper_only());
    assert!(
        file(&set, "fab-copper-l4-bottom.gbr").is_some(),
        "{:?}",
        set.files.iter().map(|f| &f.name).collect::<Vec<_>>()
    );
}

fn inner(n: u8) -> InnerCopper {
    InnerCopper::new(n).expect("an inner layer")
}
