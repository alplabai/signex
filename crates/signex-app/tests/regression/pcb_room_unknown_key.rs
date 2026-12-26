//! #4209, Caner (2026-12-22): a board whose room holds a key this build does
//! not know is refused on open. The notice names the file, the room and the
//! key, and the file stays as it was.

use std::fs;

use signex_app::app::{CaseProbeOutcome, FileMsg, Message, Signex};
use signex_types::format::SnxPcb;
use signex_types::pcb::{PcbBoard, Room, RoomOutline};
use tempfile::TempDir;
use uuid::Uuid;

/// A board with the one room `dcdc`, as this build writes it.
fn board_text() -> String {
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(4209),
        "outline": [], "nets": [], "footprints": [], "segments": [], "vias": []
    }))
    .expect("the fixture board");
    let outline = RoomOutline::Rect {
        x_mm: 2.0,
        y_mm: 2.0,
        w_mm: 10.0,
        h_mm: 8.0,
    };
    board.rooms = vec![Room::drawn(
        Uuid::from_u128(1),
        "dcdc".into(),
        "#A058C8",
        outline,
    )];
    SnxPcb::new(board).write_string().expect("writes")
}

#[test]
fn a_board_with_an_unknown_room_key_is_refused_and_left_unchanged() {
    let _ = signex_app::diagnostics::init_logging();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("Rooms4209.snxpcb");
    let text = board_text().replacen("name = \"dcdc\"", "name = \"dcdc\"\nfuture_room_key = 7", 1);
    assert!(text.contains("future_room_key"), "{text}");
    fs::write(&path, &text).unwrap();

    let (mut app, _boot) = Signex::new();
    let _ = app.update(Message::File(FileMsg::DirCaseProbed {
        dir: dir.path().to_path_buf(),
        answer: CaseProbeOutcome::Decided(false),
    }));
    crate::settle_support::settle(&mut app, Message::File(FileMsg::Opened(Some(path.clone()))));

    let notice = app
        .document_view
        .error_notice
        .as_ref()
        .expect("the open is refused with a notice");
    let detail = notice.detail_line_en_us();
    for named in ["Rooms4209.snxpcb", "rooms", "future_room_key", "\"dcdc\""] {
        assert!(detail.contains(named), "names {named}: {detail}");
    }
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        text,
        "the file is unchanged"
    );
}

/// The same board without the key opens, and its save is byte for byte.
#[test]
fn a_board_with_known_room_keys_reads_and_writes_byte_for_byte() {
    let text = board_text();
    let file = SnxPcb::parse(&text).expect("reads");
    assert_eq!(file.write_string().expect("writes"), text);
}
