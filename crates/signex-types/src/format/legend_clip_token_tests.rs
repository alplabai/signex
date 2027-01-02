//! #4426: the board's legend clip rides `[board_options.legend_clip]`,
//! written only while set, and needs `snxpcb/1.29`, which an older build
//! opens read-only. A board with the clip off and no clearance keeps its
//! lower token, byte for byte. Policy: `docs/FORMAT_VERSIONS.md`.

use super::SNXPCB_FORMAT_LEGEND_CLIP;
use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::PcbBoard;
use crate::pcb_legend_clip::LegendClip;

fn save(board: &PcbBoard) -> String {
    SnxPcb::new(board.clone()).write_string().expect("write")
}

fn load(text: &str) -> Result<PcbBoard, FormatError> {
    SnxPcb::parse(text).map(|file| file.board)
}

fn token_of(text: &str) -> &str {
    text.lines()
        .next()
        .and_then(|line| line.split('"').nth(1))
        .unwrap_or_default()
}

fn clipped(clip: bool, clearance_mm: f64) -> PcbBoard {
    let mut board = empty_board();
    board.options.legend_clip = LegendClip { clip, clearance_mm };
    board
}

/// The clip and its clearance write the table and 1.29 and read back the
/// same; a re-save is byte-identical. A clearance alone is kept too.
#[test]
fn the_legend_clip_round_trips_on_1_29() {
    for (clip, clearance_mm) in [(true, 0.0), (true, 0.05), (false, 0.1)] {
        let board = clipped(clip, clearance_mm);
        let text = save(&board);
        assert_eq!(token_of(&text), SNXPCB_FORMAT_LEGEND_CLIP, "{text}");
        assert!(text.contains("[board_options.legend_clip]"), "{text}");
        let back = load(&text).expect("parse");
        assert_eq!(back.options.legend_clip, board.options.legend_clip);
        assert_eq!(save(&back), text, "a re-save is byte-identical");
    }
    let text = save(&clipped(true, 0.05));
    assert!(text.contains("clip = true"), "{text}");
    assert!(text.contains("clearance = 50000"), "whole nm: {text}");
    assert!(
        !save(&clipped(true, 0.0)).contains("clearance"),
        "0 is left out"
    );
}

/// Off with no clearance writes nothing and keeps the lower token; setting
/// the clip and clearing it again gives back the same bytes.
#[test]
fn a_board_without_the_clip_keeps_its_bytes_and_token() {
    let mut board = empty_board();
    let before = save(&board);
    assert_ne!(token_of(&before), SNXPCB_FORMAT_LEGEND_CLIP, "{before}");
    assert!(!before.contains("legend_clip"), "{before}");
    assert!(load(&before).unwrap().options.legend_clip.is_default());
    board.options.legend_clip.clip = true;
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_LEGEND_CLIP);
    board.options.legend_clip.clip = false;
    assert_eq!(save(&board), before);
}

/// A clearance the clip does not take is refused on load and on save.
#[test]
fn a_clearance_out_of_range_is_refused() {
    let good = save(&clipped(true, 0.05));
    for bad in ["clearance = -1", "clearance = 10000001"] {
        let text = good.replace("clearance = 50000", bad);
        let error = load(&text).expect_err(bad).to_string();
        assert!(error.contains("legend_clip"), "{bad}: {error}");
    }
    let refused = SnxPcb::new(clipped(true, -0.1)).write_string();
    assert!(refused.is_err(), "a negative clearance is not saved");
}

/// A build that reads up to the token before (the keepout token, 1.28)
/// opens a 1.29 board read-only and refuses its save, so the table is never
/// dropped.
#[test]
fn an_older_build_opens_a_1_29_board_read_only() {
    let text = save(&clipped(true, 0.0));
    let older = FormatVersion {
        current: SNXPCB_FORMAT_KEEPOUT_KINDS,
        // Up to 1.28: this build's list ends with 1.29 and then 1.30.
        readable: &SNXPCB_VERSION.readable[..SNXPCB_VERSION.readable.len() - 2],
        ..SNXPCB_VERSION
    };
    let token = token_of(&text);
    assert!(older.read(Some(token)).is_ok());
    assert!(older.is_newer_minor(token));
    assert!(older.refuse_save(SNXPCB_FORMAT_LEGEND_CLIP).is_err());
    // Later tokens came after it, the board string mirror (#4503) last:
    // this build reads 1.29 as its own.
    assert_eq!(
        SNXPCB_VERSION.current,
        super::SNXPCB_FORMAT_FOOTPRINT_FREE_TEXT
    );
    assert!(!SNXPCB_VERSION.is_newer_minor(SNXPCB_FORMAT_LEGEND_CLIP));
}
