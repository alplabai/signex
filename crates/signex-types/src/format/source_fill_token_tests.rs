//! #4540: a pour's `source_fill` (the copper its source file stored) is
//! written in its `[[zones]]` table only while set, and needs
//! `snxpcb/1.30`, which an older build opens read-only. A board without
//! one keeps its lower token, byte for byte. Policy:
//! `docs/FORMAT_VERSIONS.md`.

use uuid::Uuid;

use super::{SNXPCB_FORMAT_KEEPOUT_KINDS, SNXPCB_FORMAT_LEGEND_CLIP, SNXPCB_FORMAT_SOURCE_FILLS};
use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{PcbBoard, Point, Zone};
use crate::zone_pour::POUR_FILL;
use crate::zone_source_fill::SourceFillPiece;

fn square(x: f64, y: f64, side: f64) -> Vec<Point> {
    vec![
        Point::new(x, y),
        Point::new(x + side, y),
        Point::new(x + side, y + side),
        Point::new(x, y + side),
    ]
}

fn pour(n: u128) -> Zone {
    Zone {
        uuid: Uuid::from_u128(n),
        net: 1,
        net_name: "GND".into(),
        layer: "TopCopper".into(),
        outline: square(0.0, 0.0, 10.0),
        holes: Vec::new(),
        priority: 0,
        fill_type: POUR_FILL.into(),
        thermal_relief: false,
        thermal_gap: 0.0,
        thermal_width: 0.0,
        clearance: 0.3,
        min_thickness: 0.0,
        min_island_area: 0.0,
        neck_width: 0.0,
        remove_dead_islands: false,
        edge_clearance: None,
        shelved: false,
        unfilled: false,
        source_fill: None,
        corners: Default::default(),
        corner_size: 0.0,
        fill_mode: Default::default(),
        hatch_width: 0.0,
        hatch_gap: 0.0,
        blanket: None,
        keepout_forbids: None,
        unknown: Default::default(),
        locked: false,
    }
}

/// Two pieces, the first with a hole; coordinates a nm grid holds exactly
/// and some that it does not, as an importer hands them over.
fn stored_fill() -> Vec<SourceFillPiece> {
    vec![
        SourceFillPiece {
            outline: square(0.5, 0.5, 4.0),
            holes: vec![square(1.5, 1.5, 1.0)],
        },
        SourceFillPiece {
            outline: vec![
                Point::new(6.123_456, 0.5),
                Point::new(9.5, 0.5),
                Point::new(9.5, 9.876_543_21),
            ],
            holes: Vec::new(),
        },
    ]
}

fn save(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().expect("write")
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.split('"').nth(1))
        .unwrap_or_default()
}

#[test]
fn a_source_fill_writes_snxpcb_1_30_and_round_trips() {
    let mut board = empty_board();
    let mut marked = pour(1);
    marked.source_fill = Some(stored_fill());
    board.zones = vec![marked, pour(2)];
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_SOURCE_FILLS, "{text}");
    assert!(text.contains("source_fill"), "{text}");
    assert_eq!(text.matches("6.123456").count(), 1, "in the file: {text}");
    let back = SnxPcb::parse(&text).expect("parse");
    assert!(!back.is_from_newer_minor(), "this build edits 1.30");
    assert_eq!(back.board.zones, board.zones);
    assert!(back.board.zones[0].has_source_fill());
    assert!(!back.board.zones[1].has_source_fill());
    assert_eq!(save(&back.board), text, "a second save is the same bytes");
}

/// A pour whose source file stored no copper keeps that: an empty source
/// fill is a fill, not a missing one.
#[test]
fn an_empty_source_fill_round_trips_as_a_fill_with_no_copper() {
    let mut board = empty_board();
    let mut marked = pour(1);
    marked.source_fill = Some(Vec::new());
    board.zones = vec![marked];
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_SOURCE_FILLS, "{text}");
    let back = SnxPcb::parse(&text).expect("parse");
    assert_eq!(back.board.zones[0].source_fill, Some(Vec::new()));
    assert_eq!(save(&back.board), text);
}

/// The key sits beside the other zone keys: a locked pour with a key from a
/// later build keeps all of them.
#[test]
fn a_locked_pour_keeps_its_source_fill_and_foreign_keys() {
    let mut board = empty_board();
    let mut marked = pour(1);
    marked.source_fill = Some(stored_fill());
    marked.locked = true;
    board.zones = vec![marked];
    let text = save(&board);
    let foreign = text.replacen("locked = true\n", "locked = true\nlater_key = 7\n", 1);
    assert_ne!(foreign, text, "the fixture writes the lock");
    let back = SnxPcb::parse(&foreign).expect("parse");
    assert_eq!(back.board.zones[0].source_fill, Some(stored_fill()));
    assert!(back.board.zones[0].locked);
    assert!(save(&back.board).contains("later_key = 7"));
}

#[test]
fn a_board_without_a_source_fill_keeps_its_token_byte_for_byte() {
    let mut board = empty_board();
    board.zones = vec![pour(1)];
    let before = save(&board);
    assert!(!before.contains("source_fill"), "{before}");
    assert_eq!(token_of(&before), SNXPCB_FORMAT_V1);
    board.zones[0].source_fill = Some(stored_fill());
    assert_eq!(snxpcb_token(&board), SNXPCB_FORMAT_SOURCE_FILLS);
    board.zones[0].source_fill = None;
    assert_eq!(save(&board), before, "the file is what it was");
}

/// The source fill outranks every lower need; dropping it gives back the
/// token the rest of the board needs.
#[test]
fn the_source_fill_outranks_the_keepout_token_and_leaves_it_behind() {
    let mut board = empty_board();
    let mut keepout = pour(3);
    keepout.fill_type = crate::zone_keepout::KEEPOUT_FILL.into();
    keepout.keepout_forbids = Some(crate::sketch::attr::KeepoutKinds {
        no_vias: true,
        ..Default::default()
    });
    let mut marked = pour(1);
    marked.source_fill = Some(stored_fill());
    board.zones = vec![marked, keepout];
    assert_eq!(snxpcb_token(&board), SNXPCB_FORMAT_SOURCE_FILLS);
    board.zones[0].source_fill = None;
    assert_eq!(snxpcb_token(&board), SNXPCB_FORMAT_KEEPOUT_KINDS);
}

/// The source fill (1.30) outranks the legend clip (1.29), the token just
/// below it; dropping the fill gives back 1.29.
#[test]
fn the_source_fill_outranks_the_legend_clip_and_leaves_it_behind() {
    let mut board = empty_board();
    board.options.legend_clip = crate::pcb_legend_clip::LegendClip {
        clip: true,
        clearance_mm: 0.0,
    };
    let mut marked = pour(1);
    marked.source_fill = Some(stored_fill());
    board.zones = vec![marked];
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_SOURCE_FILLS);
    board.zones[0].source_fill = None;
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_LEGEND_CLIP);
}

#[test]
fn this_build_writes_and_reads_the_source_fill_token_as_its_newest() {
    assert_eq!(SNXPCB_VERSION.current, SNXPCB_FORMAT_SOURCE_FILLS);
    assert_eq!(
        SNXPCB_VERSION.readable.last(),
        Some(&SNXPCB_FORMAT_SOURCE_FILLS)
    );
    assert!(!SNXPCB_VERSION.is_newer_minor(SNXPCB_FORMAT_SOURCE_FILLS));
    assert!(
        SNXPCB_VERSION
            .refuse_save(SNXPCB_FORMAT_SOURCE_FILLS)
            .is_ok()
    );
}

/// The build before it, which knows up to the legend clip (1.29), sees a
/// board with a source fill as newer: it opens it read-only and refuses its
/// save, rather than pour the copper itself and write the stale stored
/// copper back.
#[test]
fn a_source_fill_opens_read_only_in_a_build_that_knows_only_1_29() {
    let mut board = empty_board();
    let mut marked = pour(1);
    marked.source_fill = Some(stored_fill());
    board.zones = vec![marked];
    let text = save(&board);
    let older = FormatVersion {
        current: SNXPCB_FORMAT_LEGEND_CLIP,
        readable: &SNXPCB_VERSION.readable[..SNXPCB_VERSION.readable.len() - 1],
        ..SNXPCB_VERSION
    };
    let token = token_of(&text);
    assert!(older.read(Some(token)).is_ok(), "an older build opens it");
    assert!(older.is_newer_minor(token), "{token}");
    assert!(older.refuse_save(token).is_err(), "{token}");
}

#[test]
fn only_a_pour_has_a_source_fill_and_only_a_filling_one_fills_from_it() {
    let mut zone = pour(1);
    zone.source_fill = Some(stored_fill());
    assert!(zone.has_source_fill() && zone.fills_from_source());
    zone.unfilled = true;
    assert!(zone.has_source_fill() && !zone.fills_from_source());
    zone.unfilled = false;
    zone.shelved = true;
    assert!(zone.has_source_fill() && !zone.fills_from_source());
    zone.shelved = false;
    zone.fill_type = crate::zone_keepout::KEEPOUT_FILL.into();
    assert!(!zone.has_source_fill() && !zone.fills_from_source());
    let mut board = empty_board();
    let mut marked = pour(2);
    marked.source_fill = Some(Vec::new());
    board.zones = vec![zone, marked, pour(3)];
    assert_eq!(board.source_fill_pour_count(), 1);
}
