//! #4582: a footprint's free text takes a board string's face fields and
//! its own mirror, by the board string's rules, as one undo step.

use signex_types::pcb::{FpGraphic, PcbBoard, Point};
use uuid::Uuid;

use super::*;
use crate::pcb::BoardEngine;
use crate::pcb::footprint_text_edit::FootprintTextRefusal;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn drawing(kind: &str) -> FpGraphic {
    FpGraphic {
        graphic_type: kind.into(),
        layer: "TopSilkscreen".into(),
        width: 0.12,
        start: None,
        end: None,
        center: None,
        mid: None,
        radius: 0.0,
        points: Vec::new(),
        text: String::new(),
        font_size: 0.0,
        position: None,
        rotation: 0.0,
        fill: String::new(),
        text_style: Default::default(),
    }
}

/// U1 on top and U2 locked, each with a line (drawing 1) and the free text
/// "J5" (drawing 2).
fn board() -> PcbBoard {
    let footprint = |n: u128, locked: bool| {
        serde_json::json!({
            "uuid": id(n), "reference": format!("U{n}"),
            "position": {"x": 10.0 * n as f64, "y": 10.0},
            "layer": "TopCopper", "locked": locked
        })
    };
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": id(100),
        "footprints": [footprint(1, false), footprint(2, true)]
    }))
    .unwrap();
    for fp in &mut board.footprints {
        let text = FpGraphic {
            text: "J5".into(),
            font_size: 1.0,
            position: Some(Point::new(1.0, 0.0)),
            ..drawing("text")
        };
        fp.graphics = vec![drawing("line"), text];
    }
    board
}

fn style(board: &PcbBoard) -> &signex_types::pcb_text_face::FreeTextStyle {
    &board.footprints[0].graphics[1].text_style
}

/// A family and then an own mirror are set, each as one step undo takes
/// back; the mirror set back to `side` follows the side again.
#[test]
fn a_free_texts_face_and_mirror_are_set_and_undone() {
    let mut engine = BoardEngine::new(board(), 1);
    for edit in [
        TextEdit::Font("Roboto".into()),
        TextEdit::Mirrored(Some(false)),
    ] {
        let command = free_text_command(engine.board(), id(1), 1, &edit)
            .expect("allowed")
            .expect("a change");
        engine.execute_batch(vec![command]).expect("runs");
    }
    assert_eq!(style(engine.board()).face.font.as_deref(), Some("Roboto"));
    assert_eq!(style(engine.board()).mirrored, Some(false));
    let back = free_text_command(engine.board(), id(1), 1, &TextEdit::Mirrored(None))
        .expect("allowed")
        .expect("a change");
    engine.execute_batch(vec![back]).expect("runs");
    assert_eq!(style(engine.board()).mirrored, None);
    for _ in 0..3 {
        assert!(engine.undo().is_ok());
    }
    assert!(style(engine.board()).is_default());
}

/// A field that already reads so changes nothing.
#[test]
fn a_free_text_already_so_changes_nothing() {
    let board = board();
    let same = free_text_command(&board, id(1), 1, &TextEdit::Inverted(false));
    assert_eq!(same, Ok(None));
}

/// A locked footprint, a drawing that is not a text, bold in the stroke
/// font and a field that is not a face field or the mirror are refused.
#[test]
fn a_free_text_edit_is_refused_as_a_board_strings_is() {
    let board = board();
    assert!(matches!(
        free_text_command(&board, id(2), 1, &TextEdit::Inverted(true)),
        Err(FreeTextRefusal::Footprint(FootprintTextRefusal::Placement(
            _
        )))
    ));
    assert_eq!(
        free_text_command(&board, id(1), 0, &TextEdit::Inverted(true)),
        Err(FreeTextRefusal::Missing {
            designator: "U1".into(),
            number: 1,
        })
    );
    assert_eq!(
        free_text_command(&board, id(1), 1, &TextEdit::Bold(true)),
        Err(FreeTextRefusal::Edit(PrimitiveEditRefusal::NoFamily))
    );
    assert_eq!(
        free_text_command(&board, id(1), 1, &TextEdit::X(1.0)),
        Err(FreeTextRefusal::NotAStyleField)
    );
}

/// The command refuses a drawing that is no text, and its inverse puts the
/// style back.
#[test]
fn the_command_sets_only_a_text_drawing() {
    let mut board = board();
    let style = signex_types::pcb_text_face::FreeTextStyle {
        mirrored: Some(true),
        ..Default::default()
    };
    let on_line = BoardCommand::SetFootprintFreeText {
        footprint: id(1),
        index: 0,
        style: style.clone(),
    };
    assert_eq!(
        on_line.apply(&mut board),
        Err(BoardCommandError::FreeTextNotFound {
            footprint: id(1),
            index: 0,
        })
    );
    let set = BoardCommand::SetFootprintFreeText {
        footprint: id(1),
        index: 1,
        style,
    };
    let applied = set.apply(&mut board).expect("applies");
    assert_eq!(
        board.footprints[0].graphics[1].text_style.mirrored,
        Some(true)
    );
    applied.inverse.apply(&mut board).expect("undoes");
    assert!(board.footprints[0].graphics[1].text_style.is_default());
}
