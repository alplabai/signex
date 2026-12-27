use signex_types::pcb::{BoardGraphic, PcbBoard, Point};
use signex_types::pcb_layer::{CopperLayer, PcbLayer, TechnicalLayer};
use uuid::Uuid;

use super::*;
use crate::pcb::graphic::{GraphicStyle, new_circle, new_line, new_text_frame, place_graphic};
use crate::pcb::{BoardCommand, BoardEngine, BoardItem};

const LINE: u128 = 30;
const CIRCLE: u128 = 31;
const FRAME: u128 = 32;

fn board() -> PcbBoard {
    let silk = GraphicStyle::on(PcbLayer::Technical(TechnicalLayer::SilkscreenTop));
    let o = Point::new(0.0, 0.0);
    let p = Point::new(4.0, 3.0);
    let mut engine = BoardEngine::new(
        serde_json::from_value(serde_json::json!({"uuid": Uuid::from_u128(1)})).unwrap(),
        1,
    );
    for drawing in [
        new_line(Uuid::from_u128(LINE), o, p, silk),
        new_circle(Uuid::from_u128(CIRCLE), o, p, silk),
        new_text_frame(Uuid::from_u128(FRAME), o, p, silk, "A".into(), 1.0),
    ] {
        engine.execute(place_graphic(drawing.unwrap())).unwrap();
    }
    engine.board().clone()
}

fn edited(board: &PcbBoard, id: u128, edit: GraphicEdit) -> BoardGraphic {
    let Some(BoardCommand::ReplaceItems { items }) =
        graphic_edit_command(board, &[Uuid::from_u128(id)], &edit).unwrap()
    else {
        panic!("a replace");
    };
    let BoardItem::Graphic(g) = items[0].clone() else {
        panic!("a drawing");
    };
    g
}

/// #2424: the Properties fields of a drawing, one replace each.
#[test]
fn each_field_edits_the_drawings_that_have_it() {
    let b = board();
    let fab = PcbLayer::Technical(TechnicalLayer::FabTop);
    assert_eq!(edited(&b, LINE, GraphicEdit::Layer(fab)).layer, "TopFab");
    assert_eq!(edited(&b, LINE, GraphicEdit::Width(0.3)).width, 0.3);
    assert_eq!(
        edited(&b, LINE, GraphicEdit::EndX(9.0)).end,
        Some(Point::new(9.0, 3.0))
    );
    let bigger = edited(&b, CIRCLE, GraphicEdit::Radius(10.0));
    assert_eq!(bigger.radius, 10.0);
    assert_eq!(bigger.end, Some(Point::new(8.0, 6.0)));
    let moved = edited(&b, CIRCLE, GraphicEdit::CenterX(2.0));
    assert_eq!(moved.center, Some(Point::new(2.0, 0.0)));
    assert_eq!(moved.end, Some(Point::new(6.0, 3.0)));
    assert_eq!(
        edited(&b, FRAME, GraphicEdit::Text("A\nB".into())).text,
        "A\nB"
    );
    assert_eq!(
        edited(&b, FRAME, GraphicEdit::TextHeight(2.0)).font_size,
        2.0
    );
}

#[test]
fn a_field_a_drawing_lacks_or_an_odd_value_changes_nothing() {
    let b = board();
    let line = [Uuid::from_u128(LINE)];
    assert_eq!(
        graphic_edit_command(&b, &line, &GraphicEdit::Radius(3.0)),
        Ok(None)
    );
    assert_eq!(
        graphic_edit_command(&b, &line, &GraphicEdit::Width(-1.0)),
        Err(PrimitiveEditRefusal::Negative)
    );
    // Copper was refused here; since Caner's 2026-11-24 decision (#2883) a
    // drawing moves onto copper and only a keep-out refuses it.
    let onto_copper = GraphicEdit::Layer(PcbLayer::Copper(CopperLayer::Top));
    assert!(matches!(
        graphic_edit_command(&b, &line, &onto_copper),
        Ok(Some(_))
    ));
    assert_eq!(
        graphic_edit_command(
            &b,
            &line,
            &GraphicEdit::Layer(PcbLayer::Technical(TechnicalLayer::KeepoutTop))
        ),
        Err(PrimitiveEditRefusal::GraphicLayerNotAllowed)
    );
    let circle = [Uuid::from_u128(CIRCLE)];
    assert_eq!(
        graphic_edit_command(&b, &circle, &GraphicEdit::Radius(0.0)),
        Err(PrimitiveEditRefusal::NotPositive)
    );
    assert_eq!(
        graphic_edit_command(&b, &[Uuid::from_u128(99)], &GraphicEdit::Width(1.0)),
        Err(PrimitiveEditRefusal::Gone)
    );
}

/// #2575: a line takes its end cap; a circle, with no Ends row, keeps none.
#[test]
fn only_a_line_takes_an_end_cap() {
    use signex_types::pcb_end_cap::EndCap;
    let b = board();
    let square = GraphicEdit::EndCap(EndCap::Square);
    assert_eq!(edited(&b, LINE, square.clone()).end_cap, EndCap::Square);
    let circle = [Uuid::from_u128(CIRCLE)];
    assert_eq!(graphic_edit_command(&b, &circle, &square), Ok(None));
}

/// #4324: a circle off copper takes Filled, and clearing it again leaves
/// it as it was; a line and a text frame, with no Filled row, keep none.
#[test]
fn only_a_closed_drawing_takes_filled() {
    let b = board();
    let on = GraphicEdit::Filled(true);
    let filled = edited(&b, CIRCLE, on.clone());
    assert!(filled.filled && filled.drawn_filled());
    for id in [LINE, FRAME] {
        let ids = [Uuid::from_u128(id)];
        assert_eq!(graphic_edit_command(&b, &ids, &on), Ok(None), "{id}");
    }
    let mut back = b.clone();
    back.graphics.iter_mut().for_each(|g| {
        if g.uuid == Uuid::from_u128(CIRCLE) {
            g.filled = true;
        }
    });
    assert!(!edited(&back, CIRCLE, GraphicEdit::Filled(false)).filled);
}

/// #4324 review: a filled circle moved to copper is no longer filled, so it
/// holds the board on no format it does not need; moved to another layer
/// off copper it stays filled.
#[test]
fn a_filled_drawing_moved_to_copper_is_no_longer_filled() {
    let mut b = board();
    b.graphics.iter_mut().for_each(|g| {
        if g.uuid == Uuid::from_u128(CIRCLE) {
            g.filled = true;
        }
    });
    let copper = GraphicEdit::Layer(PcbLayer::Copper(CopperLayer::Top));
    assert!(!edited(&b, CIRCLE, copper).filled);
    let fab = GraphicEdit::Layer(PcbLayer::Technical(TechnicalLayer::FabTop));
    assert!(edited(&b, CIRCLE, fab).filled);
}
