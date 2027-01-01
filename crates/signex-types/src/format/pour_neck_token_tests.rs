//! #4371: a pour's `neck_width` rides its `[[zones]]` table, written only
//! while set, and needs the pour-necks token, which an older build opens
//! read-only. A board with no neck width keeps its lower token, byte for
//! byte. Policy: `docs/FORMAT_VERSIONS.md`.

use super::SNXPCB_FORMAT_POUR_NECKS;
use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{PcbBoard, Zone};

fn pour(neck_width: f64) -> Zone {
    let mut zone: Zone = serde_json::from_str(
        r#"{ "uuid": "8d15b2f9-8f86-41d7-9ec4-0f54a4f3a651", "fill_type": "pour",
             "layer": "TopCopper" }"#,
    )
    .expect("zone");
    zone.neck_width = neck_width;
    zone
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

/// A pour with a neck width writes the key and the pour-necks token, and
/// reads back the same.
#[test]
fn a_neck_width_round_trips_on_the_pour_necks_token() {
    let board = with(pour(0.25));
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_POUR_NECKS, "{text}");
    assert!(text.contains("neck_width = 0.25"), "{text}");
    let back = load(&text);
    assert_eq!(back.zones, board.zones);
    assert_eq!(back.zones[0].neck_width, 0.25);
}

/// A board whose pours set no neck width writes no key and keeps the token
/// it had, and the bytes it had.
#[test]
fn a_board_without_a_neck_width_keeps_its_token_and_bytes() {
    let plain = with(pour(0.0));
    let text = save(&plain);
    assert!(!text.contains("neck_width"), "{text}");
    assert_ne!(token_of(&text), SNXPCB_FORMAT_POUR_NECKS, "{text}");
    assert_eq!(save(&load(&text)), text, "a re-save is byte for byte");
    assert_eq!(snxpcb_token(&plain), token_of(&text));
}

/// The token chooser picks the pour-necks token only while some pour sets a
/// width, and goes back to the lower one when it is cleared.
#[test]
fn the_token_chooser_picks_pour_necks_only_while_a_pour_sets_one() {
    let mut board = with(pour(0.0));
    let lower = snxpcb_token(&board);
    assert_ne!(lower, SNXPCB_FORMAT_POUR_NECKS);
    board.zones.push(pour(0.0));
    board.zones[1].uuid = uuid::Uuid::from_u128(2);
    assert_eq!(snxpcb_token(&board), lower);
    board.zones[1].neck_width = 0.1;
    assert_eq!(snxpcb_token(&board), SNXPCB_FORMAT_POUR_NECKS);
    board.zones[1].neck_width = 0.0;
    assert_eq!(snxpcb_token(&board), lower);
}

/// A width that cuts nothing (0, negative, not a number) keeps the lower
/// token.
#[test]
fn a_width_that_cuts_nothing_keeps_the_old_token() {
    let lower = snxpcb_token(&with(pour(0.0)));
    for width in [0.0, -0.1, f64::NAN, f64::INFINITY] {
        let board = with(pour(width));
        assert_eq!(snxpcb_token(&board), lower, "{width}");
        let text = save(&board);
        assert!(!text.contains("neck_width"), "{width}: {text}");
    }
}

/// A build that reads up to the token before opens a pour-necks board
/// read-only and refuses its save, so the key is never dropped.
#[test]
fn an_older_build_opens_a_pour_necks_board_read_only() {
    let text = save(&with(pour(0.25)));
    let older = FormatVersion {
        current: SNXPCB_FORMAT_V1_24,
        readable: &SNXPCB_VERSION.readable[..SNXPCB_VERSION.readable.len() - 3],
        ..SNXPCB_VERSION
    };
    let token = token_of(&text);
    assert!(older.is_newer_minor(token));
    assert!(older.refuse_save(SNXPCB_FORMAT_POUR_NECKS).is_err());
    assert!(SNXPCB_VERSION.readable.contains(&SNXPCB_FORMAT_POUR_NECKS));
    // 1.26 (#4380), 1.27 (#4383), the keepout token (#4355), the legend
    // clip (#4426) and the source fill (#4540) came after it: this build
    // reads 1.25 as its own.
    assert_eq!(SNXPCB_VERSION.current, SNXPCB_FORMAT_SOURCE_FILLS);
    assert!(!SNXPCB_VERSION.is_newer_minor(SNXPCB_FORMAT_POUR_NECKS));
}
