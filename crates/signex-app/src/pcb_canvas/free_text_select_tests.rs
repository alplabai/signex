//! #4582: a click on a footprint's free text selects the text itself, as a
//! click on a designator does; a box, Select All and a tool that acts on
//! parts pass over it, and a placement edit leaves it.

use pcb_geom::{ClickMode, ItemRef};
use signex_types::pcb::{Footprint, FpGraphic, PcbBoard, Point};
use signex_types::pcb_free::free_pad_frame;
use signex_types::project::SetupProfile;
use uuid::Uuid;

use super::select::PcbSelectionState;

const J5: Uuid = Uuid::from_u128(7);
const TEXT: ItemRef = ItemRef::FreeText {
    footprint: J5,
    index: 1,
};

fn drawing(kind: &str, text: &str, at: Point) -> FpGraphic {
    FpGraphic {
        graphic_type: kind.into(),
        layer: "TopSilkscreen".into(),
        width: 0.12,
        start: Some(at),
        end: Some(Point::new(at.x + 1.0, at.y)),
        center: None,
        mid: None,
        radius: 0.0,
        points: Vec::new(),
        text: text.into(),
        font_size: 1.0,
        position: Some(at),
        rotation: 0.0,
        fill: String::new(),
        text_style: Default::default(),
    }
}

/// J5 at (10, 10) with a line (drawing 1) and the free text "ABC"
/// (drawing 2) 3 mm off its origin.
fn board() -> PcbBoard {
    let mut board = SetupProfile::Standard.pcb(2).new_board();
    board.footprints.push(Footprint {
        uuid: J5,
        reference: "J5".into(),
        position: Point::new(10.0, 10.0),
        layer: "TopCopper".into(),
        graphics: vec![
            drawing("line", "", Point::new(-3.0, -3.0)),
            drawing("text", "ABC", Point::new(0.0, 3.0)),
        ],
        ..free_pad_frame()
    });
    board
}

fn text_at(board: &PcbBoard) -> Point {
    pcb_geom::placed_free_text(board, J5, 1)
        .expect("the text is placed")
        .position
}

#[test]
fn a_click_on_a_free_text_selects_the_text() {
    let board = board();
    let mut state = PcbSelectionState::default();
    state.sync(None, 1);
    let at = text_at(&board);
    assert!(state.click(&board, at, 0.2, ClickMode::Replace));
    assert_eq!(state.selection().items().collect::<Vec<_>>(), vec![TEXT]);
    // A placement edit acts on no footprint for it.
    assert!(state.selection().footprints().is_empty());
    // A tool that acts on parts passes over it.
    assert_ne!(state.part_at(&board, at, 0.2), Some(TEXT));
}

#[test]
fn a_box_and_select_all_pass_over_a_free_text() {
    let board = board();
    let mut state = PcbSelectionState::default();
    state.sync(None, 1);
    let at = text_at(&board);
    let (from, to) = (
        Point::new(at.x - 5.0, at.y - 5.0),
        Point::new(at.x + 5.0, at.y + 5.0),
    );
    state.box_select(&board, from, to, ClickMode::Replace, 0.0);
    assert!(!state.selection().contains(TEXT), "the box");
    state.select_all(&board);
    assert!(!state.selection().contains(TEXT), "Select All");
}
