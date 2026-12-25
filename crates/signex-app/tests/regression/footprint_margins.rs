//! #4263: a library pad's own solder mask and paste margins reach the
//! fabrication files. A stock part is placed from the Components panel on a
//! board whose rule says otherwise, the board is saved and reopened, and the
//! mask and paste Gerbers of both are read back.
//!
//! The real `Stock.snxlib`: every pad of STOCK-IC_Generic's SOIC-8 is
//! 1.55 x 0.6 mm with a 0.05 mm mask margin and a 0 mm paste margin.

use signex_app::app::{FabOutputsMsg, FileMsg, InputMsg, Message, Signex};
use signex_types::format::SnxPcb;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_pad_mask::{MaskValue, PadMask};
use uuid::Uuid;

use crate::board_part_place::{Fixture, click, open_with, place, placed};
use crate::fab_outputs::{menu_row, send};
use crate::library_footprint_pick::{key_of, select};
use crate::settle_support::settle;

/// A 40 x 20 mm board whose rule grows every mask opening by 0.2 mm and
/// shrinks every paste opening by 0.1 mm.
fn board() -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "version": 1,
        "outline": [
            {"x": 0.0, "y": 0.0}, {"x": 40.0, "y": 0.0},
            {"x": 40.0, "y": 20.0}, {"x": 0.0, "y": 20.0}
        ]
    }))
    .unwrap();
    board.options.mask_expansion.solder = MaskValue::Length { mm: 0.2 };
    board.options.mask_expansion.paste = MaskValue::Length { mm: -0.1 };
    board
}

/// Generate from File ▸ Fabrication Outputs: the rectangle sizes the top
/// solder mask and paste Gerbers define, in mm.
fn openings(app: &mut Signex) -> [Vec<[f64; 2]>; 2] {
    menu_row(app);
    send(app, Message::from(FabOutputsMsg::GenerateRequested));
    let state = app.ui_state.fab_outputs.as_ref().expect("the dialog");
    let written = match &state.outcome {
        Some(Ok(written)) => written,
        other => panic!("written, not {other:?}"),
    };
    ["soldermask-top", "paste-top"].map(|layer| {
        let name = written
            .files
            .iter()
            .find(|name| name.contains(layer) && name.ends_with(".gbr"))
            .unwrap_or_else(|| panic!("a {layer} image in {:?}", written.files));
        let gerber = std::fs::read_to_string(written.folder.join(name)).expect("read the image");
        assert!(gerber.contains("%MOMM*%"), "sizes in mm");
        rectangles(&gerber)
    })
}

/// The size of every `%ADD<n>R,<w>X<h>*%` aperture.
fn rectangles(gerber: &str) -> Vec<[f64; 2]> {
    gerber
        .lines()
        .filter_map(|line| line.strip_prefix("%ADD")?.split_once("R,"))
        .map(|(_, size)| {
            let (w, h) = size.trim_end_matches("*%").split_once('X').expect("w X h");
            [w, h].map(|v| v.parse().expect("a size in mm"))
        })
        .collect()
}

#[test]
fn a_placed_parts_own_margins_survive_saving_and_reach_the_gerbers() {
    let Fixture { mut app, _tmp } = open_with(board());
    let key = key_of(&app, "STOCK-IC_Generic");
    select(&mut app, &key);
    place(&mut app, &key);
    click(&mut app, 20.0, 10.0);
    settle(
        &mut app,
        Message::Input(InputMsg::EscapePressed { window: None }),
    );

    let own = PadMask {
        solder: Some(MaskValue::Length { mm: 0.05 }),
        paste: Some(MaskValue::Length { mm: 0.0 }),
    };
    let part = placed(&app).pop().expect("placed");
    assert_eq!(part.footprint_id, "SOIC-8");
    assert_eq!(part.pads.len(), 8);
    assert!(part.pads.iter().all(|pad| pad.mask == own));

    // The pad's 1.55 x 0.6 mm grown by its own margins, not by the rule's.
    let expected = [vec![[1.65, 0.7]], vec![[1.55, 0.6]]];
    assert_eq!(openings(&mut app), expected);

    send(&mut app, Message::File(FileMsg::Save));
    let path = _tmp.path().join("board.snxpcb");
    let saved = SnxPcb::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let pads = &saved.board.footprints[0].pads;
    assert_eq!(pads.len(), 8, "the part is in the saved file");
    assert!(pads.iter().all(|pad| pad.mask == own));

    let mut reopened = open_with(saved.board);
    assert_eq!(openings(&mut reopened.app), expected);
}
