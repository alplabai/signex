//! #2664: a pour Update PCB made from a Net Blanket names it in the zone's
//! `blanket` key: written only when set, read back as saved, and the board
//! writes `snxpcb/1.15` while it holds one, so a build that reads up to 1.14
//! opens it read-only. A board without one keeps its token and its bytes.

use uuid::Uuid;

use super::tests::empty_board;
use super::*;
use crate::format_version::FormatVersion;
use crate::pcb::{PcbBoard, Point, Zone};
use crate::schematic::InstancePath;
use crate::zone_blanket::BlanketPourLink;
use crate::zone_pour::POUR_FILL;

fn pour(n: u128, blanket: Option<BlanketPourLink>) -> Zone {
    Zone {
        uuid: Uuid::from_u128(n),
        net: 1,
        net_name: "GND".into(),
        layer: "BottomCopper".into(),
        outline: vec![
            Point::new(0.0, 0.0),
            Point::new(4.0, 0.0),
            Point::new(4.0, 3.0),
        ],
        holes: Vec::new(),
        priority: 2,
        fill_type: POUR_FILL.into(),
        thermal_relief: false,
        thermal_gap: 0.0,
        thermal_width: 0.0,
        clearance: 0.0,
        min_thickness: 0.0,
        min_island_area: 0.0,
        neck_width: 0.0,
        remove_dead_islands: false,
        edge_clearance: None,
        shelved: false,
        unfilled: false,
        corners: Default::default(),
        corner_size: 0.0,
        fill_mode: Default::default(),
        hatch_width: 0.0,
        hatch_gap: 0.0,
        blanket,
        keepout_forbids: None,
        source_fill: None,
        locked: false,
        unknown: Default::default(),
    }
}

fn link() -> BlanketPourLink {
    BlanketPourLink::new(
        InstancePath::from_chain(vec![Uuid::from_u128(0xa1)]),
        Uuid::from_u128(0xb2),
    )
}

fn save(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().unwrap()
}

fn token_of(text: &str) -> &str {
    let first = text.lines().next().unwrap_or_default();
    first
        .strip_prefix("format = \"")
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_default()
}

#[test]
fn a_blanket_pour_round_trips_with_its_link() {
    let mut board = empty_board();
    board.zones = vec![pour(1, Some(link())), pour(2, None)];
    let text = save(&board);
    assert_eq!(text.matches("blanket = ").count(), 1, "{text}");
    assert!(
        text.contains(&format!("blanket = \"{}\"", link())),
        "{text}"
    );
    let loaded = SnxPcb::parse(&text).unwrap().board;
    assert_eq!(loaded.zones, board.zones);
    assert!(loaded.zones[0].is_blanket_pour());
    assert!(!loaded.zones[1].is_blanket_pour());
    assert_eq!(save(&loaded), text, "a re-save is byte-identical");
}

#[test]
fn a_blanket_pour_writes_1_15_and_a_board_without_one_keeps_its_token_and_bytes() {
    let mut board = empty_board();
    board.zones = vec![pour(1, None)];
    let before = save(&board);
    assert_eq!(token_of(&before), SNXPCB_FORMAT_V1);
    assert!(!before.contains("blanket"), "{before}");
    board.zones[0].blanket = Some(link());
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_V1_15);
    board.zones[0].blanket = None;
    assert_eq!(save(&board), before, "dropping the link restores the bytes");
}

/// An older build (reads up to 1.14) opens a board with a blanket pour
/// read-only and refuses its saves instead of dropping the link.
#[test]
fn an_older_build_opens_a_blanket_pour_board_read_only() {
    let up_to_1_14 = FormatVersion {
        current: SNXPCB_FORMAT_POCKETS,
        readable: &[
            "snxpcb/1",
            "snxpcb/1.1",
            "snxpcb/1.2",
            "snxpcb/1.3",
            SNXPCB_FORMAT_V1,
            SNXPCB_FORMAT_LAYER_COLORS,
            SNXPCB_FORMAT_ROOMS,
            SNXPCB_FORMAT_BOARD_SKETCH_TARGETS,
            SNXPCB_FORMAT_V1_8,
            SNXPCB_FORMAT_V1_9,
            SNXPCB_FORMAT_V1_10,
            SNXPCB_FORMAT_V1_11,
            SNXPCB_FORMAT_V1_12,
            SNXPCB_FORMAT_V1_13,
            SNXPCB_FORMAT_POCKETS,
        ],
        ..SNXPCB_VERSION
    };
    let mut board = empty_board();
    board.zones = vec![pour(1, Some(link()))];
    let text = save(&board);
    let token = token_of(&text);
    assert_eq!(token, SNXPCB_FORMAT_V1_15);
    assert!(up_to_1_14.is_newer_minor(token), "{token}");
    assert!(up_to_1_14.refuse_save(token).is_err(), "{token}");
    assert!(!SnxPcb::parse(&text).unwrap().is_from_newer_minor());
}

/// A `blanket` value this build cannot read leaves the pour a plain one and
/// the board open; the value is kept and written back unchanged.
#[test]
fn a_malformed_blanket_link_is_kept_as_a_foreign_value_and_the_board_opens() {
    let mut board = empty_board();
    board.zones = vec![pour(1, Some(link())), pour(2, None)];
    let text = save(&board).replace(&link().to_string(), "not-a-link");
    let loaded = SnxPcb::parse(&text).expect("the board opens").board;
    assert_eq!(loaded.zones.len(), 2);
    assert!(!loaded.zones[0].is_blanket_pour(), "read as no link");
    assert!(loaded.zones[0].unknown.contains_key("blanket"));
    assert!(!loaded.zones[1].unknown.contains_key("blanket"));
    let resaved = SnxPcb::new(loaded).write_string().unwrap();
    assert_eq!(
        resaved.matches("blanket = \"not-a-link\"").count(),
        1,
        "{resaved}"
    );
}

/// A newer minor that writes a wider link form opens read-only here, its
/// pour a plain one, instead of failing to load.
#[test]
fn a_newer_minors_link_form_opens_read_only_and_keeps_its_value() {
    let mut board = empty_board();
    board.zones = vec![pour(1, Some(link()))];
    let wider = format!("{}@channel-2", link());
    let text = save(&board).replace(&link().to_string(), &wider).replacen(
        SNXPCB_FORMAT_V1_15,
        "snxpcb/1.99",
        1,
    );
    let file = SnxPcb::parse(&text).expect("a newer minor opens");
    assert!(file.is_from_newer_minor(), "read-only");
    assert!(!file.board.zones[0].is_blanket_pour());
    assert!(file.board.zones[0].unknown.contains_key("blanket"));
}

/// #3549 item 5: a pour whose link this build cannot read may still follow
/// a blanket, as a build that reads the link sees it; a plain pour does not.
#[test]
fn a_pour_with_an_unread_link_may_follow_a_blanket() {
    let mut board = empty_board();
    board.zones = vec![pour(1, Some(link())), pour(2, None)];
    let text = save(&board).replace(&link().to_string(), "not-a-link");
    let loaded = SnxPcb::parse(&text).expect("the board opens").board;
    assert!(loaded.zones[0].may_follow_a_blanket());
    assert!(!loaded.zones[1].may_follow_a_blanket());
    assert!(board.zones[0].may_follow_a_blanket(), "a read link");
}
