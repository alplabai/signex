//! `snxpcb/1.19` while the board sets a pour clearance (`[stackup.setup]
//! pour_clearance`, the Rules tab's Pour – Any, #3479; DECISIONS
//! 2026-12-03). Without it the board keeps its lower token, byte for byte.
//! Policy: `docs/FORMAT_VERSIONS.md`.

use super::tests::empty_board;
use super::*;
use crate::format_version::FormatVersion;
use crate::pcb::{PcbBoard, PcbSetup, Zone};

fn setup(pour_clearance: Option<f64>) -> PcbSetup {
    PcbSetup {
        grid_size: 0.5,
        clearance: 0.25,
        trace_width: 0.2,
        via_diameter: 0.6,
        via_drill: 0.3,
        track_min_width: 0.1,
        via_min_diameter: 0.4,
        via_min_drill: 0.2,
        pour_clearance,
    }
}

fn board_with(pour_clearance: Option<f64>) -> PcbBoard {
    let mut board = empty_board();
    board.setup = Some(setup(pour_clearance));
    board
}

fn write(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().expect("write")
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.strip_prefix("format = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_default()
}

fn pour() -> Zone {
    serde_json::from_str(
        r#"{ "uuid": "8d15b2f9-8f86-41d7-9ec4-0f54a4f3a651", "fill_type": "pour" }"#,
    )
    .expect("zone")
}

#[test]
fn a_pour_clearance_round_trips_as_snxpcb_1_19() {
    let text = write(&board_with(Some(0.4)));
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_19, "{text}");
    assert!(text.contains("pour_clearance = 0.4"), "{text}");
    let back = SnxPcb::parse(&text).expect("parse");
    assert!(!back.is_from_newer_minor(), "this build edits it");
    let setup = back.board.setup.as_ref().expect("setup survives");
    assert_eq!(setup.pour_clearance, Some(0.4));
    assert_eq!(setup.clearance, 0.25, "the global clearance is untouched");
    assert_eq!(write(&back.board), text, "a second save is the same bytes");
}

#[test]
fn an_unset_pour_clearance_keeps_its_token_and_bytes_and_follows_the_global_one() {
    let text = write(&board_with(None));
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1, "{text}");
    assert!(!text.contains("pour_clearance"), "{text}");
    let back = SnxPcb::parse(&text).expect("parse");
    assert_eq!(back.board.setup.as_ref().unwrap().pour_clearance, None);
    assert_eq!(write(&back.board), text, "byte for byte");
    assert_eq!(pour().pour_clearance_mm(&back.board), 0.25);
}

#[test]
fn clearing_the_pour_clearance_writes_the_lower_token_again() {
    let mut board = board_with(Some(0.4));
    board.setup.as_mut().unwrap().pour_clearance = None;
    assert_eq!(token_of(&write(&board)), SNXPCB_FORMAT_V1);
}

#[test]
fn a_1_18_build_opens_a_1_19_board_read_only_and_refuses_its_save() {
    let text = write(&board_with(Some(0.4)));
    let up_to_1_18 = FormatVersion {
        current: SNXPCB_FORMAT_V1_18,
        readable: &SNXPCB_VERSION.readable[..SNXPCB_VERSION.readable.len() - 1],
        ..SNXPCB_VERSION
    };
    assert!(up_to_1_18.is_newer_minor(token_of(&text)));
    assert!(up_to_1_18.refuse_save(SNXPCB_FORMAT_V1_19).is_err());
    assert!(!SNXPCB_VERSION.is_newer_minor(SNXPCB_FORMAT_V1_19));
    assert!(SNXPCB_VERSION.is_newer_minor("snxpcb/1.99"));
}

#[test]
fn the_pour_clearance_outranks_every_lower_need() {
    let mut board = board_with(Some(0.4));
    board.zones = vec![{
        let mut zone = pour();
        zone.shelved = true;
        zone
    }];
    assert_eq!(snxpcb_token(&board), SNXPCB_FORMAT_V1_19, "over 1.9");
    board.setup.as_mut().unwrap().pour_clearance = None;
    assert_eq!(snxpcb_token(&board), SNXPCB_FORMAT_V1_9, "back to 1.9");
}

#[test]
fn a_pour_falls_back_zone_then_pour_clearance_then_clearance_then_default() {
    let mut board = board_with(Some(0.4));
    let mut zone = pour();
    assert_eq!(
        zone.pour_clearance_mm(&board),
        0.4,
        "the board's pour value"
    );
    zone.clearance = 0.3;
    assert_eq!(zone.pour_clearance_mm(&board), 0.3, "its own value wins");
    zone.clearance = 0.0;
    board.setup.as_mut().unwrap().pour_clearance = None;
    assert_eq!(zone.pour_clearance_mm(&board), 0.25, "the global clearance");
    board.setup = None;
    assert_eq!(
        zone.pour_clearance_mm(&board),
        crate::pcb::PCB_DEFAULT_CLEARANCE_MM
    );
}
