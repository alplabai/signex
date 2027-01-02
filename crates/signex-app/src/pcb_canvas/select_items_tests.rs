//! #2912: a design rule finding that names a footprint's copper drawing
//! selects the drawing's footprint, which the selection index holds.

use pcb_geom::ItemRef;
use signex_types::pcb::{Footprint, FpGraphic, Point};
use signex_types::pcb_free::free_pad_frame;
use signex_types::project::SetupProfile;
use uuid::Uuid;

use super::select::{ItemsSelected, PcbSelectionState};

fn copper_line() -> FpGraphic {
    FpGraphic {
        graphic_type: "line".into(),
        layer: "TopCopper".into(),
        width: 0.2,
        start: Some(Point::new(0.0, 0.0)),
        end: Some(Point::new(5.0, 0.0)),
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

#[test]
fn a_footprint_copper_drawing_selects_its_footprint() {
    let id = Uuid::from_u128(7);
    let mut board = SetupProfile::Standard.pcb(2).new_board();
    board.footprints.push(Footprint {
        uuid: id,
        graphics: vec![copper_line()],
        ..free_pad_frame()
    });
    let mut state = PcbSelectionState::default();
    state.sync(None, 1);
    let drawing = ItemRef::FootprintGraphic {
        footprint: id,
        index: 0,
    };
    let done = state.select_items(&board, &[drawing]);
    assert_eq!(
        done,
        ItemsSelected {
            changed: true,
            hidden: 0
        }
    );
    assert_eq!(
        state.selection().items().collect::<Vec<_>>(),
        vec![ItemRef::Footprint(id)]
    );
}
