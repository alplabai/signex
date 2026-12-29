//! #2797: length-matching groups round-trip in
//! `[[board_options.length_groups]]` under `snxpcb/1.12`; a board without
//! one keeps its lower token, byte for byte, and a build that stops at 1.11
//! opens a board with one read-only. A group's skew (#4365) needs
//! `snxpcb/1.24` and is written only when set.

use uuid::Uuid;

use super::tests::empty_board;
use super::*;
use crate::format_version::FormatVersion;
use crate::pcb::PcbBoard;
use crate::pcb_length::{LengthGroup, LengthTopology};

fn group(n: u128, name: &str, members: &[&str]) -> LengthGroup {
    LengthGroup {
        uuid: Uuid::from_u128(n),
        name: name.into(),
        target_mm: 28.5,
        tolerance_mm: 0.25,
        topology: LengthTopology::FlyBy,
        members: members.iter().map(|m| (*m).to_string()).collect(),
        skew_mm: None,
    }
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

/// The policy of a build that stops at `snxpcb/1.11`.
fn one_eleven() -> FormatVersion {
    FormatVersion {
        current: SNXPCB_FORMAT_V1_11,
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
        ],
        ..SNXPCB_VERSION
    }
}

#[test]
fn groups_round_trip_under_snxpcb_1_12() {
    let mut board = empty_board();
    board.options.length_groups = vec![
        group(1, "DDR_DQ", &["DDR_DQ0", "DDR_DQ1"]),
        group(2, "USB \"D\"", &["USB_DP", "USB_DM"]),
    ];
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_12, "{text}");
    assert!(text.contains("[[board_options.length_groups]]"), "{text}");
    assert!(text.contains("topology = \"fly_by\""), "{text}");
    assert!(text.contains("target = 28500000"), "lengths are nm: {text}");
    let file = SnxPcb::parse(&text).unwrap();
    assert!(!file.is_from_newer_minor(), "this build reads 1.12");
    assert_eq!(
        file.board.options.length_groups,
        board.options.length_groups
    );
    assert_eq!(file.write_string().unwrap(), text, "re-save is identical");
}

#[test]
fn removing_the_last_group_writes_the_lower_token_again() {
    let mut board = empty_board();
    let before = save(&board);
    board.options.length_groups.push(group(1, "CLK", &[]));
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_V1_12);
    board.options.length_groups.clear();
    assert_eq!(save(&board), before, "the file is what it was");
    assert!(!before.contains("length_groups"), "{before}");
}

#[test]
fn a_group_this_build_cannot_hold_refuses_the_file() {
    let mut board = empty_board();
    board.options.length_groups.push(group(1, "CLK", &["CLK"]));
    let text = save(&board);
    for (from, to) in [
        ("topology = \"fly_by\"", "topology = \"ring\""),
        ("tolerance = 250000", "tolerance = -1"),
        ("target = 28500000", "target = 0"),
        ("name = \"CLK\"", "name = \" \""),
    ] {
        let broken = text.replacen(from, to, 1);
        assert_ne!(broken, text, "{from} is in {text}");
        assert!(
            matches!(
                SnxPcb::parse(&broken),
                Err(FormatError::TsvFieldParse { .. })
            ),
            "{to}"
        );
    }
}

#[test]
fn a_non_finite_target_is_refused_on_write() {
    let mut board = empty_board();
    let mut bad = group(1, "CLK", &[]);
    bad.target_mm = f64::NAN;
    board.options.length_groups.push(bad);
    assert!(matches!(
        SnxPcb::new(board).write_string(),
        Err(FormatError::NonFiniteField { .. })
    ));
}

#[test]
fn groups_open_read_only_in_a_build_that_knows_only_1_11() {
    let mut board = empty_board();
    board.options.length_groups.push(group(1, "CLK", &["CLK"]));
    let text = save(&board);
    let token = token_of(&text);
    assert_eq!(token, SNXPCB_FORMAT_V1_12);
    let older = one_eleven();
    assert!(older.is_newer_minor(token), "{token}");
    assert!(older.refuse_save(token).is_err(), "{token}");
    assert!(!SNXPCB_VERSION.is_newer_minor(token), "this build reads it");
}

/// #4365: a group's skew rides `skew` (nm) and needs `snxpcb/1.24`; it
/// reads back the same and a re-save is identical.
#[test]
fn a_skew_round_trips_under_snxpcb_1_24() {
    let mut board = empty_board();
    let mut skewed = group(1, "DDR_DQ", &["DDR_DQ0", "DDR_DQ1"]);
    skewed.skew_mm = Some(0.25);
    board.options.length_groups = vec![skewed, group(2, "CLK", &["CLK"])];
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_24, "{text}");
    assert!(text.contains("\nskew = 250000\n"), "lengths are nm: {text}");
    let keys = text.matches("\nskew =").count();
    assert_eq!(keys, 1, "only where set: {text}");
    let file = SnxPcb::parse(&text).unwrap();
    assert!(!file.is_from_newer_minor(), "this build reads 1.24");
    assert_eq!(
        file.board.options.length_groups,
        board.options.length_groups
    );
    assert_eq!(file.write_string().unwrap(), text, "re-save is identical");
}

/// A board whose groups set no skew writes the bytes it wrote before the
/// key: no `skew`, token 1.12; clearing the last skew goes back to them.
#[test]
fn a_board_without_a_skew_keeps_its_bytes() {
    let mut board = empty_board();
    board.options.length_groups = vec![group(1, "DDR_DQ", &["DDR_DQ0"])];
    let before = save(&board);
    assert_eq!(token_of(&before), SNXPCB_FORMAT_V1_12, "{before}");
    assert!(!before.contains("\nskew ="), "{before}");
    board.options.length_groups[0].skew_mm = Some(0.1);
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_V1_24);
    board.options.length_groups[0].skew_mm = None;
    assert_eq!(save(&board), before, "the file is what it was");
}

/// A negative skew refuses the file on load and the save on write; a
/// build that stops at 1.23 opens a board with a skew read-only.
#[test]
fn a_negative_skew_is_refused_and_an_older_build_opens_read_only() {
    let mut board = empty_board();
    let mut skewed = group(1, "CLK", &["CLK"]);
    skewed.skew_mm = Some(0.25);
    board.options.length_groups.push(skewed);
    let text = save(&board);
    let broken = text.replacen("skew = 250000", "skew = -1", 1);
    assert_ne!(broken, text, "{text}");
    assert!(matches!(
        SnxPcb::parse(&broken),
        Err(FormatError::TsvFieldParse { .. })
    ));
    let older = FormatVersion {
        current: SNXPCB_FORMAT_V1_23,
        ..SNXPCB_VERSION
    };
    assert!(older.is_newer_minor(token_of(&text)));
    assert!(older.refuse_save(token_of(&text)).is_err());

    board.options.length_groups[0].skew_mm = Some(-0.1);
    assert!(matches!(
        SnxPcb::new(board).write_string(),
        Err(FormatError::NonFiniteField { .. })
    ));
}

/// A target under half a nm would be written as 0 nm, which the reader
/// refuses: the save refuses it instead, so the board can always reopen.
#[test]
fn a_target_that_rounds_to_zero_nm_is_refused_on_write() {
    let mut board = empty_board();
    let mut tiny = group(1, "CLK", &[]);
    tiny.target_mm = 4e-7;
    board.options.length_groups.push(tiny);
    assert!(matches!(
        SnxPcb::new(board).write_string(),
        Err(FormatError::NonFiniteField { .. })
    ));
}

/// A group with a skew and no target (#4365 item 1).
fn skew_only(n: u128, name: &str) -> LengthGroup {
    LengthGroup {
        target_mm: 0.0,
        tolerance_mm: 0.0,
        skew_mm: Some(0.25),
        ..group(n, name, &["DDR_DQ0", "DDR_DQ1"])
    }
}

/// #4365 item 1: a skew-only group leaves out `target` and `tolerance`,
/// writes `snxpcb/1.24` and reads back the same; a re-save is identical,
/// and a group with a target beside it keeps its keys.
#[test]
fn a_skew_only_group_round_trips_under_snxpcb_1_24() {
    let mut board = empty_board();
    board.options.length_groups = vec![skew_only(1, "DDR_DQ"), group(2, "CLK", &["CLK"])];
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_24, "{text}");
    assert_eq!(text.matches("\ntarget =").count(), 1, "CLK only: {text}");
    assert_eq!(text.matches("\ntolerance =").count(), 1, "CLK only: {text}");
    let file = SnxPcb::parse(&text).unwrap();
    assert!(!file.is_from_newer_minor());
    assert_eq!(
        file.board.options.length_groups,
        board.options.length_groups
    );
    assert!(!file.board.options.length_groups[0].has_target());
    assert!(file.board.options.length_groups[1].has_target());
    assert_eq!(file.write_string().unwrap(), text, "re-save is identical");
}

/// A group that has neither a target nor a skew, or only one of target and
/// tolerance, refuses the file on load; a skew-only group whose skew goes
/// refuses the save, as does one that keeps a tolerance without a target.
#[test]
fn a_group_without_a_target_needs_a_skew() {
    let mut board = empty_board();
    board.options.length_groups = vec![skew_only(1, "DDR_DQ")];
    let text = save(&board);
    for (from, to) in [
        ("skew = 250000", "tolerance = 1"),
        ("skew = 250000", "target = 1"),
        ("skew = 250000\n", ""),
    ] {
        let broken = text.replacen(from, to, 1);
        assert_ne!(broken, text, "{from} is in {text}");
        assert!(
            matches!(
                SnxPcb::parse(&broken),
                Err(FormatError::TsvFieldParse { .. })
            ),
            "{to}: {broken}"
        );
    }
    let mut no_skew = board.clone();
    no_skew.options.length_groups[0].skew_mm = None;
    assert!(matches!(
        SnxPcb::new(no_skew).write_string(),
        Err(FormatError::NonFiniteField { .. })
    ));
    board.options.length_groups[0].tolerance_mm = 0.1;
    assert!(matches!(
        SnxPcb::new(board).write_string(),
        Err(FormatError::NonFiniteField { .. })
    ));
}
