//! #4324: a filled board drawing rides `filled = true` in its
//! `[[extras.board.graphics]]` table, written only while set, and needs
//! `snxpcb/1.23`, which an older build opens read-only. A board with no
//! filled drawing keeps its lower token, byte for byte. Policy:
//! `docs/FORMAT_VERSIONS.md`.

use uuid::Uuid;

use super::SNXPCB_FORMAT_V1_23;
use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{BoardGraphic, PcbBoard, Point};

fn paste_rect(filled: bool) -> BoardGraphic {
    BoardGraphic {
        uuid: Uuid::from_u128(0x4324),
        graphic_type: "rect".into(),
        layer: "TopPaste".into(),
        width: 0.0,
        start: Some(Point::new(1.0, 1.0)),
        end: Some(Point::new(3.0, 2.0)),
        center: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        locked: false,
        end_cap: Default::default(),
        filled,
    }
}

fn with(graphic: BoardGraphic) -> PcbBoard {
    let mut board = empty_board();
    board.graphics.push(graphic);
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

/// A filled drawing writes `filled = true` and 1.23, and reads back the
/// same; an unfilled one writes no key and keeps its lower token.
#[test]
fn a_filled_drawing_round_trips_on_1_23() {
    let filled = with(paste_rect(true));
    let text = save(&filled);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_23, "{text}");
    assert!(text.contains("filled = true"), "{text}");
    let back = load(&text);
    assert_eq!(back.graphics, filled.graphics);

    let plain = with(paste_rect(false));
    let text = save(&plain);
    assert!(!text.contains("filled ="), "{text}");
    assert_ne!(token_of(&text), SNXPCB_FORMAT_V1_23, "{text}");
    assert_eq!(load(&text).graphics, plain.graphics);
}

/// A drawing in a file written before the key reads as not filled.
#[test]
fn an_older_file_reads_its_drawings_unfilled() {
    let text = save(&with(paste_rect(false)));
    assert!(!load(&text).graphics[0].filled);
}

/// A build that reads up to 1.22 opens a 1.23 board read-only and refuses
/// its save, so the key is never dropped.
#[test]
fn an_older_build_opens_a_1_23_board_read_only() {
    let text = save(&with(paste_rect(true)));
    let older = FormatVersion {
        current: SNXPCB_FORMAT_V1_22,
        readable: &SNXPCB_VERSION.readable[..SNXPCB_VERSION.readable.len() - 1],
        ..SNXPCB_VERSION
    };
    let token = token_of(&text);
    assert!(older.read(Some(token)).is_ok());
    assert!(older.is_newer_minor(token));
    assert!(older.refuse_save(SNXPCB_FORMAT_V1_23).is_err());
    // 1.24 (#4365), 1.25 (#4371), 1.26 (#4380), 1.27 (#4383), the keepout
    // token (#4355) and the legend clip (#4426) came after it: this build
    // reads 1.23 as its own.
    assert!(!SNXPCB_VERSION.is_newer_minor(SNXPCB_FORMAT_V1_23));
    assert_eq!(SNXPCB_VERSION.current, super::SNXPCB_FORMAT_SOURCE_FILLS);
}
