//! #4380: a zone's own board-edge clearance rides `edge_clearance` in its
//! zone table, written only while set, and needs `snxpcb/1.26`, which an
//! older build opens read-only. A board with no such zone keeps its lower
//! token, byte for byte. Policy: `docs/FORMAT_VERSIONS.md`.

use uuid::Uuid;

use super::SNXPCB_FORMAT_V1_26;
use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{PcbBoard, Point, Zone};
use crate::zone_pour::POUR_FILL;

fn pour(edge_clearance: Option<f64>) -> Zone {
    Zone {
        uuid: Uuid::from_u128(0x4380),
        net: 0,
        net_name: String::new(),
        layer: "TopCopper".into(),
        outline: vec![
            Point::new(0.0, 0.0),
            Point::new(4.0, 0.0),
            Point::new(4.0, 3.0),
        ],
        holes: Vec::new(),
        priority: 1,
        fill_type: POUR_FILL.into(),
        thermal_relief: false,
        thermal_gap: 0.0,
        thermal_width: 0.0,
        clearance: 0.3,
        min_thickness: 0.0,
        min_island_area: 0.0,
        neck_width: 0.0,
        remove_dead_islands: false,
        edge_clearance,
        shelved: false,
        unfilled: false,
        corners: Default::default(),
        corner_size: 0.0,
        fill_mode: Default::default(),
        hatch_width: 0.0,
        hatch_gap: 0.0,
        blanket: None,
        keepout_forbids: None,
        source_fill: None,
        unknown: Default::default(),
        locked: false,
    }
}

fn with(zone: Zone) -> PcbBoard {
    let mut board = empty_board();
    board.zones.push(zone);
    board
}

fn save(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().expect("write")
}

fn load(text: &str) -> PcbBoard {
    SnxPcb::parse(text).expect("parse").board
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.split('"').nth(1))
        .unwrap_or_default()
}

/// A pour with its own edge clearance writes the key and 1.26, and reads
/// back the same; a re-save is byte-identical.
#[test]
fn an_edge_clearance_round_trips_on_1_26() {
    let board = with(pour(Some(0.5)));
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_26, "{text}");
    assert_eq!(text.matches("edge_clearance = 0.5").count(), 1, "{text}");
    let back = load(&text);
    assert_eq!(back.zones, board.zones);
    assert_eq!(save(&back), text, "a re-save is byte-identical");
}

/// Unset, no key is written, the token stays lower, and a file written
/// before the key reads every zone as following the board rule.
#[test]
fn an_unset_edge_clearance_writes_no_key_and_keeps_the_token() {
    let text = save(&with(pour(None)));
    assert!(!text.contains("edge_clearance"), "{text}");
    assert_ne!(token_of(&text), SNXPCB_FORMAT_V1_26, "{text}");
    assert_eq!(load(&text).zones[0].edge_clearance, None);
}

/// Clearing the last edge clearance writes the lower token and the bytes
/// the board had before it was set.
#[test]
fn clearing_the_edge_clearance_restores_the_file_bytes() {
    let mut board = with(pour(None));
    let before = save(&board);
    board.zones[0].edge_clearance = Some(0.0);
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_V1_26, "0 is set");
    board.zones[0].edge_clearance = None;
    assert_eq!(save(&board), before);
}

/// A build that reads up to the token before opens a 1.26 board
/// read-only and refuses its save, so the key is never dropped.
#[test]
fn an_older_build_opens_a_1_26_board_read_only() {
    let text = save(&with(pour(Some(1.0))));
    let older = FormatVersion {
        current: SNXPCB_FORMAT_POUR_NECKS,
        readable: &SNXPCB_VERSION.readable[..SNXPCB_VERSION.readable.len() - 2],
        ..SNXPCB_VERSION
    };
    let token = token_of(&text);
    assert!(older.read(Some(token)).is_ok());
    assert!(older.is_newer_minor(token));
    assert!(older.refuse_save(SNXPCB_FORMAT_V1_26).is_err());
    // 1.27 (#4383), the keepout token (#4355), the legend clip (#4426) and
    // the source fill (#4540) came after it: this build reads 1.26 as its
    // own.
    assert_eq!(SNXPCB_VERSION.current, SNXPCB_FORMAT_SOURCE_FILLS);
    assert!(!SNXPCB_VERSION.is_newer_minor(SNXPCB_FORMAT_V1_26));
}

/// The value a pour keeps in place of the rule: set and 0 or more on a
/// pour; a negative value or a zone that is no pour keeps the rule.
#[test]
fn only_a_pours_value_of_0_or_more_takes_the_rules_place() {
    assert_eq!(pour(Some(0.5)).pour_edge_clearance_mm(), Some(0.5));
    assert_eq!(pour(Some(0.0)).pour_edge_clearance_mm(), Some(0.0));
    assert_eq!(pour(Some(-0.1)).pour_edge_clearance_mm(), None);
    assert_eq!(pour(None).pour_edge_clearance_mm(), None);
    let mut solid = pour(Some(0.5));
    solid.fill_type = "solid".into();
    assert_eq!(solid.pour_edge_clearance_mm(), None);
}
