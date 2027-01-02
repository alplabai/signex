//! #4383: the derived glyphs of a board string are set outside the history.

use std::sync::Arc;

use pcb_geom::GlyphTarget;
use signex_types::pcb::{BoardText, PcbBoard, Point};
use signex_types::pcb_text_face::{DrawnGlyphs, GlyphRegion, GlyphSource};
use uuid::Uuid;

use super::BoardEngine;

const TEXT: u128 = 3;

fn board() -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
    }))
    .unwrap();
    board.texts.push(BoardText {
        uuid: Uuid::from_u128(TEXT),
        text: "J1".into(),
        position: Point::new(5.0, 5.0),
        layer: "TopSilkscreen".into(),
        font_size: 1.0,
        rotation: 0.0,
        locked: false,
        face: Default::default(),
        mirrored: None,
        drawn_glyphs: None,
    });
    board
}

fn glyphs(width_mm: f64) -> Arc<DrawnGlyphs> {
    Arc::new(DrawnGlyphs {
        drawn_for: GlyphSource {
            content: "J1".into(),
            family: "Sans".into(),
            bold: false,
            italic: false,
            size_mm: 1.0,
        },
        regions: vec![GlyphRegion {
            outline: vec![
                Point::new(0.0, 0.0),
                Point::new(1.0, 0.0),
                Point::new(1.0, 1.0),
            ],
            holes: Vec::new(),
        }],
        width_mm,
        drawn_from: None,
        miss: None,
    })
}

#[test]
fn setting_glyphs_moves_the_revision_but_makes_no_step_and_no_dirt() {
    let mut engine = BoardEngine::new(board(), 10);
    let start = engine.revision();

    let changed = engine.set_drawn_glyphs(vec![(
        GlyphTarget::Text(Uuid::from_u128(TEXT)),
        Some(glyphs(2.0)),
    )]);

    assert!(changed);
    assert_eq!(engine.revision(), start + 1);
    assert_eq!(engine.undo_len(), 0, "no undo step");
    assert!(engine.is_at_save_point(), "never dirty");
    let text = &engine.board().texts[0];
    assert_eq!(text.drawn_glyphs.as_deref(), Some(&*glyphs(2.0)));
}

#[test]
fn the_same_glyphs_again_change_nothing() {
    let mut engine = BoardEngine::new(board(), 10);
    engine.set_drawn_glyphs(vec![(
        GlyphTarget::Text(Uuid::from_u128(TEXT)),
        Some(glyphs(2.0)),
    )]);
    let after = engine.revision();

    let changed = engine.set_drawn_glyphs(vec![(
        GlyphTarget::Text(Uuid::from_u128(TEXT)),
        Some(glyphs(2.0)),
    )]);

    assert!(!changed);
    assert_eq!(engine.revision(), after);
}

#[test]
fn glyphs_for_a_string_not_on_the_board_are_dropped() {
    let mut engine = BoardEngine::new(board(), 10);
    let start = engine.revision();

    let changed = engine.set_drawn_glyphs(vec![(
        GlyphTarget::Text(Uuid::from_u128(99)),
        Some(glyphs(2.0)),
    )]);

    assert!(!changed);
    assert_eq!(engine.revision(), start);
    assert!(engine.board().texts[0].drawn_glyphs.is_none());
}

#[test]
fn clearing_glyphs_counts_as_a_change() {
    let mut engine = BoardEngine::new(board(), 10);
    engine.set_drawn_glyphs(vec![(
        GlyphTarget::Text(Uuid::from_u128(TEXT)),
        Some(glyphs(2.0)),
    )]);
    let after = engine.revision();

    let changed = engine.set_drawn_glyphs(vec![(GlyphTarget::Text(Uuid::from_u128(TEXT)), None)]);

    assert!(changed);
    assert_eq!(engine.revision(), after + 1);
    assert!(engine.board().texts[0].drawn_glyphs.is_none());
}

/// Review #4383 item 7: glyphs are derived data, so the content revision
/// stays where the last edit left it and an agent's revision still holds.
#[test]
fn glyphs_move_the_revision_but_not_the_content_revision() {
    let mut engine = BoardEngine::new(board(), 10);
    let taken = engine.revision();

    engine.set_drawn_glyphs(vec![(
        GlyphTarget::Text(Uuid::from_u128(TEXT)),
        Some(glyphs(2.0)),
    )]);

    assert!(engine.revision() > taken);
    assert_eq!(engine.content_revision(), taken);
    assert!(
        engine.is_content_at(taken),
        "a save taken before lands clean"
    );
    assert!(engine.is_content_at(engine.revision()));
    engine
        .execute_labelled(Vec::new(), "Agent: nothing", taken)
        .expect("the agent's revision still holds");
}

#[test]
fn an_edit_after_the_glyphs_moves_the_content_revision() {
    let mut engine = BoardEngine::new(board(), 10);
    let taken = engine.revision();
    engine.set_drawn_glyphs(vec![(
        GlyphTarget::Text(Uuid::from_u128(TEXT)),
        Some(glyphs(2.0)),
    )]);

    let delete = super::BoardCommand::DeleteItems {
        items: vec![super::BoardItemId::Text(Uuid::from_u128(TEXT))],
    };
    engine.execute(delete).expect("deleted");

    assert_eq!(engine.content_revision(), engine.revision());
    assert!(!engine.is_content_at(taken));
}
