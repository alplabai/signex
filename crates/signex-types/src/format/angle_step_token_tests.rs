//! #3672: the board angle step rides `[board_options] angle_step` (whole
//! degrees), written only while a step is on, and needs `snxpcb/1.22`,
//! which an older build opens read-only. With the step Off the board keeps
//! its lower token, byte for byte. Policy: `docs/FORMAT_VERSIONS.md`.

use super::SNXPCB_FORMAT_V1_22;
use crate::format::tests::empty_board;
use crate::format::*;
use crate::format_version::FormatVersion;
use crate::pcb::{PcbBoard, Point, Via, ViaType};
use crate::pcb_layer::{CopperLayer, PcbLayer};
use crate::pcb_options::{AngleStep, MARK_COLORS};

fn with_step(step: AngleStep) -> PcbBoard {
    let mut board = empty_board();
    board.options.angle_step = step;
    board
}

/// A through via with its Inner1Copper ring removed: 1.21 content.
fn via_without_a_ring() -> Via {
    Via {
        uuid: uuid::Uuid::from_u128(0x31),
        position: Point::new(1.0, 2.0),
        diameter: 0.6,
        drill: 0.3,
        layers: vec!["TopCopper".into(), "BottomCopper".into()],
        net: 0,
        via_type: ViaType::Through,
        locked: false,
        layer_sizes: None,
        removed_rings: vec!["Inner1Copper".into()],
        attributes: Default::default(),
        unknown_columns: Default::default(),
    }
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
fn the_presets_are_off_then_1_5_15_30_45_and_90_degrees_and_off_is_the_default() {
    let degrees: Vec<Option<f64>> = AngleStep::ALL.iter().map(|s| s.degrees()).collect();
    assert_eq!(
        degrees,
        [
            None,
            Some(1.0),
            Some(5.0),
            Some(15.0),
            Some(30.0),
            Some(45.0),
            Some(90.0)
        ]
    );
    assert_eq!(AngleStep::default(), AngleStep::Off);
    assert_eq!(empty_board().options.angle_step, AngleStep::Off);
}

#[test]
fn every_step_round_trips_as_snxpcb_1_22() {
    for step in AngleStep::ALL.into_iter().filter(|s| s.is_on()) {
        let text = save(&with_step(step));
        assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_22, "{text}");
        let degrees = step.degrees().expect("a step that is on has degrees");
        let line = format!("angle_step = {degrees}\n");
        assert!(text.contains(&line), "{line:?} in {text}");
        let back = SnxPcb::parse(&text).expect("parse");
        assert!(!back.is_from_newer_minor(), "this build edits 1.22");
        assert_eq!(back.board.options.angle_step, step);
        assert_eq!(save(&back.board), text, "a second save is the same bytes");
    }
}

#[test]
fn off_writes_nothing_and_keeps_the_lower_token() {
    let text = save(&with_step(AngleStep::Off));
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1, "{text}");
    assert!(!text.contains("angle_step"), "{text}");
    assert!(!text.contains("[board_options]"), "{text}");
    let back = SnxPcb::parse(&text).expect("parse");
    assert_eq!(back.board.options.angle_step, AngleStep::Off);
    assert_eq!(save(&back.board), text, "byte for byte");
}

#[test]
fn turning_the_step_off_writes_the_lower_token_again() {
    let mut board = with_step(AngleStep::Deg15);
    assert_eq!(snxpcb_token(&board), SNXPCB_FORMAT_V1_22);
    board.options.angle_step = AngleStep::Off;
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_V1);
}

#[test]
fn the_step_outranks_every_lower_need_and_keeps_the_other_options() {
    let mut board = with_step(AngleStep::Deg45);
    let top = PcbLayer::Copper(CopperLayer::Top);
    assert!(board.options.set_layer_color(top, Some(MARK_COLORS[0])));
    let text = save(&board);
    assert_eq!(token_of(&text), SNXPCB_FORMAT_V1_22, "over 1.5: {text}");
    let back = SnxPcb::parse(&text).expect("parse").board;
    assert_eq!(back.options, board.options);
    board.options.angle_step = AngleStep::Off;
    assert_eq!(
        snxpcb_token(&board),
        SNXPCB_FORMAT_LAYER_COLORS,
        "back to 1.5"
    );
}

#[test]
fn the_step_outranks_1_21_content_and_off_leaves_1_21() {
    let mut board = with_step(AngleStep::Deg30);
    board.vias.push(via_without_a_ring());
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_V1_22);
    board.options.angle_step = AngleStep::Off;
    assert_eq!(token_of(&save(&board)), SNXPCB_FORMAT_V1_21);
}

/// A later build that adds a preset also raises the token, so a step this
/// build does not offer under a newer minor loads as Off: the board opens
/// read-only with the rest of it intact, and its save is refused.
#[test]
fn an_unknown_step_from_a_newer_minor_opens_read_only_as_off() {
    let mut board = with_step(AngleStep::Deg15);
    let top = PcbLayer::Copper(CopperLayer::Top);
    assert!(board.options.set_layer_color(top, Some(MARK_COLORS[0])));
    let text = save(&board);
    let newer = text
        .replacen(SNXPCB_FORMAT_V1_22, "snxpcb/1.99", 1)
        .replace("angle_step = 15\n", "angle_step = 10\n");
    assert!(newer.contains("angle_step = 10\n"), "{newer}");
    let file = SnxPcb::parse(&newer).expect("a newer minor's step loads");
    assert!(file.is_from_newer_minor(), "it opens read-only");
    assert_eq!(file.board.options.angle_step, AngleStep::Off);
    assert_eq!(file.board.options.layer_color(top), Some(MARK_COLORS[0]));
    let Err(err) = file.write_string() else {
        panic!("a newer minor's board saved");
    };
    assert!(err.to_string().contains("snxpcb/1.99"), "{err}");
}

#[test]
fn a_step_this_build_does_not_offer_is_a_load_error_naming_the_key() {
    let text = save(&with_step(AngleStep::Deg15));
    for bad in ["angle_step = 7\n", "angle_step = 0\n"] {
        let edited = text.replace("angle_step = 15\n", bad);
        assert_ne!(edited, text, "the fixture holds the key");
        let Err(err) = SnxPcb::parse(&edited) else {
            panic!("{bad:?} loaded");
        };
        let err = err.to_string();
        assert!(err.contains("angle_step"), "{bad}: {err}");
    }
}

#[test]
fn an_older_build_opens_a_1_22_board_read_only_and_refuses_its_save() {
    let text = save(&with_step(AngleStep::Deg5));
    let older = FormatVersion {
        current: SNXPCB_FORMAT_V1_21,
        readable: &SNXPCB_VERSION.readable[..SNXPCB_VERSION.readable.len() - 1],
        ..SNXPCB_VERSION
    };
    let token = token_of(&text);
    assert!(older.read(Some(token)).is_ok(), "an older build opens it");
    assert!(older.is_newer_minor(token));
    assert!(older.refuse_save(SNXPCB_FORMAT_V1_22).is_err());
    // Later tokens came after it: this build reads 1.22 as its own.
    assert_eq!(
        SNXPCB_VERSION.current,
        super::SNXPCB_FORMAT_FOOTPRINT_TEXT_FACES
    );
    assert!(!SNXPCB_VERSION.is_newer_minor(SNXPCB_FORMAT_V1_22));
    assert!(SNXPCB_VERSION.is_newer_minor("snxpcb/1.99"));
}
