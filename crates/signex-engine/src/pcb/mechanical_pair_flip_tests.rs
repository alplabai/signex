//! #4331: every path that changes a footprint's side moves its graphics on
//! a paired mechanical layer to the partner: the flip command (and its
//! undo), placing a part on the bottom, and swapping a bottom footprint's
//! library form.

use signex_types::pcb::{Footprint, PcbBoard, Point};
use signex_types::pcb_mechanical_pairs::MechanicalPairs;
use uuid::Uuid;

use super::part_place::PartToPlace;
use super::{BoardCommand, BoardEngine};

/// A one-pad footprint with an outline on Mechanical13 (assembly, top), a
/// note on Mechanical2 (unpaired) and its silkscreen.
fn footprint(uuid: u128, layer: &str) -> Footprint {
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(uuid), "reference": "U1", "footprint_id": "SOT-23",
        "position": {"x": 5.0, "y": 5.0}, "rotation": 0.0, "layer": layer,
        "pads": [
            {"uuid": Uuid::from_u128(uuid + 1), "number": "1", "pad_type": "smd",
             "shape": "rect", "position": {"x": 0.0, "y": 0.0},
             "size": {"x": 1.0, "y": 1.0}, "drill": null, "layers": ["TopCopper"]}
        ],
        "graphics": [
            {"graphic_type": "line", "layer": "Mechanical13", "width": 0.1,
             "start": {"x": 0.0, "y": 0.0}, "end": {"x": 1.0, "y": 0.0}},
            {"graphic_type": "line", "layer": "Mechanical2", "width": 0.1,
             "start": {"x": 0.0, "y": 0.0}, "end": {"x": 1.0, "y": 0.0}},
            {"graphic_type": "line", "layer": "TopSilkscreen", "width": 0.1,
             "start": {"x": 0.0, "y": 0.0}, "end": {"x": 1.0, "y": 0.0}}
        ]
    }))
    .unwrap()
}

fn board_with(footprints: Vec<Footprint>) -> PcbBoard {
    let mut board: PcbBoard =
        serde_json::from_value(serde_json::json!({"uuid": Uuid::from_u128(1)})).unwrap();
    board.footprints = footprints;
    board.options.mechanical_pairs = MechanicalPairs::from_numbers([(13, 15)]).unwrap();
    board
}

fn graphic_layers(fp: &Footprint) -> Vec<&str> {
    fp.graphics.iter().map(|g| g.layer.as_str()).collect()
}

const TOP: [&str; 3] = ["Mechanical13", "Mechanical2", "TopSilkscreen"];
const BOTTOM: [&str; 3] = ["Mechanical15", "Mechanical2", "BottomSilkscreen"];

#[test]
fn the_flip_command_moves_paired_graphics_and_its_undo_brings_them_back() {
    let id = Uuid::from_u128(0x10);
    let mut engine = BoardEngine::new(board_with(vec![footprint(0x10, "TopCopper")]), 1);
    engine
        .execute_batch(vec![BoardCommand::Flip { footprint: id }])
        .unwrap();
    let fp = &engine.board().footprints[0];
    assert_eq!(graphic_layers(fp), BOTTOM);
    assert_eq!(fp.pads[0].layers, ["BottomCopper"]);
    engine.undo().unwrap();
    assert_eq!(graphic_layers(&engine.board().footprints[0]), TOP);
    engine
        .execute_batch(vec![BoardCommand::Flip { footprint: id }])
        .unwrap();
    engine
        .execute_batch(vec![BoardCommand::Flip { footprint: id }])
        .unwrap();
    assert_eq!(graphic_layers(&engine.board().footprints[0]), TOP);
}

#[test]
fn a_part_placed_on_the_bottom_lands_on_the_partner_layer() {
    let mut part = PartToPlace::new(footprint(0xf0, "TopCopper"), "U", "").unwrap();
    part.flip();
    let mut engine = BoardEngine::new(board_with(Vec::new()), 1);
    let id = Uuid::from_u128(0x100);
    let command = part.place_command(engine.board(), id, Point::new(1.0, 1.0));
    engine.execute_batch(vec![command]).unwrap();
    assert_eq!(graphic_layers(&engine.board().footprints[0]), BOTTOM);
    let preview = part.preview_board(engine.board(), Point::new(2.0, 2.0));
    assert_eq!(graphic_layers(&preview.footprints[0]), BOTTOM);
}

#[test]
fn a_bottom_footprint_swapped_for_its_library_form_uses_the_pairs() {
    let id = Uuid::from_u128(0x10);
    let mut board = board_with(vec![footprint(0x10, "TopCopper")]);
    BoardCommand::Flip { footprint: id }
        .apply(&mut board)
        .unwrap();
    let template = footprint(0x20, "TopCopper");
    BoardCommand::ReplaceFootprint {
        footprint: id,
        with: Box::new(template),
    }
    .apply(&mut board)
    .unwrap();
    assert_eq!(graphic_layers(&board.footprints[0]), BOTTOM);
}

// A pair changed while a part is on the bottom leaves its drawing where it
// is (maintainer, 2026-12-28); only a later flip uses the new pairs.

/// U1 on the bottom, flipped while the board had `pairs`.
fn engine_with_bottom_part(pairs: &[(u8, u8)]) -> BoardEngine {
    let mut board = board_with(vec![footprint(0x10, "TopCopper")]);
    board.options.mechanical_pairs = MechanicalPairs::from_numbers(pairs.iter().copied()).unwrap();
    BoardCommand::Flip {
        footprint: Uuid::from_u128(0x10),
    }
    .apply(&mut board)
    .unwrap();
    BoardEngine::new(board, 1)
}

fn change_pairs(engine: &mut BoardEngine, pairs: &[(u8, u8)]) {
    let pairs = MechanicalPairs::from_numbers(pairs.iter().copied()).unwrap();
    let commands = super::mechanical_pairs::set_mechanical_pairs(engine.board(), pairs);
    engine.execute_batch(commands).unwrap();
}

const BOTTOM_UNPAIRED: [&str; 3] = ["Mechanical13", "Mechanical2", "BottomSilkscreen"];

#[test]
fn setting_a_pair_leaves_a_bottom_part_s_drawing_until_it_flips_and_undo_restores_it() {
    let mut engine = engine_with_bottom_part(&[]);
    assert_eq!(
        graphic_layers(&engine.board().footprints[0]),
        BOTTOM_UNPAIRED
    );
    change_pairs(&mut engine, &[(13, 15)]);
    assert_eq!(
        graphic_layers(&engine.board().footprints[0]),
        BOTTOM_UNPAIRED
    );
    let id = Uuid::from_u128(0x10);
    engine
        .execute_batch(vec![BoardCommand::Flip { footprint: id }])
        .unwrap();
    assert_eq!(
        graphic_layers(&engine.board().footprints[0]),
        ["Mechanical15", "Mechanical2", "TopSilkscreen"]
    );
    engine.undo().unwrap();
    engine.undo().unwrap();
    let board = engine.board();
    assert!(board.options.mechanical_pairs.is_empty());
    assert_eq!(graphic_layers(&board.footprints[0]), BOTTOM_UNPAIRED);
}

#[test]
fn clearing_a_pair_leaves_a_bottom_part_s_drawing_and_one_undo_restores_the_pair() {
    let mut engine = engine_with_bottom_part(&[(13, 15)]);
    assert_eq!(graphic_layers(&engine.board().footprints[0]), BOTTOM);
    change_pairs(&mut engine, &[]);
    assert_eq!(graphic_layers(&engine.board().footprints[0]), BOTTOM);
    engine.undo().unwrap();
    let board = engine.board();
    assert_eq!(
        board.options.mechanical_pairs,
        MechanicalPairs::from_numbers([(13, 15)]).unwrap()
    );
    assert_eq!(graphic_layers(&board.footprints[0]), BOTTOM);
}

#[test]
fn a_top_part_and_an_unchanged_pair_move_nothing() {
    let mut board = board_with(vec![footprint(0x10, "TopCopper")]);
    board.options.mechanical_pairs = MechanicalPairs::default();
    let pairs = MechanicalPairs::from_numbers([(13, 15)]).unwrap();
    let commands = super::mechanical_pairs::set_mechanical_pairs(&board, pairs.clone());
    assert_eq!(commands.len(), 1, "only the options: the part is on top");
    board.options.mechanical_pairs = pairs.clone();
    assert!(super::mechanical_pairs::set_mechanical_pairs(&board, pairs).is_empty());
}

#[test]
fn rev4369_setting_a_pair_leaves_an_imported_bottom_drawing_alone() {
    let mut fp = footprint(0x10, "BottomCopper");
    fp.graphics[0].layer = "Mechanical15".into();
    let mut board = board_with(vec![fp]);
    board.options.mechanical_pairs = MechanicalPairs::default();
    let mut engine = BoardEngine::new(board, 1);
    change_pairs(&mut engine, &[(13, 15)]);
    assert_eq!(
        graphic_layers(&engine.board().footprints[0])[0],
        "Mechanical15"
    );
}

/// The bottom parts left alone with a drawing on a newly paired layer are
/// named; a top part, a bottom part on an unpaired layer only, and a pair
/// the board has already are not.
#[test]
fn a_pair_change_names_the_bottom_parts_on_its_layers() {
    let mut on_pair = footprint(0x10, "BottomCopper");
    on_pair.graphics[0].layer = "Mechanical15".into();
    let mut unpaired = footprint(0x20, "BottomCopper");
    unpaired.reference = "U2".into();
    unpaired.graphics.retain(|g| g.layer == "Mechanical2");
    let mut top = footprint(0x30, "TopCopper");
    top.reference = "U3".into();
    let mut board = board_with(vec![on_pair, unpaired, top]);
    board.options.mechanical_pairs = MechanicalPairs::default();
    let pairs = MechanicalPairs::from_numbers([(13, 15)]).unwrap();
    let named = super::mechanical_pairs::bottom_parts_on_new_pairs(&board, &pairs);
    let names: Vec<&str> = named.iter().map(|fp| fp.reference.as_str()).collect();
    assert_eq!(names, ["U1"]);
    board.options.mechanical_pairs = pairs.clone();
    assert!(super::mechanical_pairs::bottom_parts_on_new_pairs(&board, &pairs).is_empty());
}

fn named_by(engine: &BoardEngine, pairs: &[(u8, u8)]) -> Vec<String> {
    let pairs = MechanicalPairs::from_numbers(pairs.iter().copied()).unwrap();
    super::mechanical_pairs::bottom_parts_on_new_pairs(engine.board(), &pairs)
        .iter()
        .map(|fp| fp.reference.clone())
        .collect()
}

/// Review of #4369: U1 flipped under the pair 13/14 holds its drawing on
/// 14. Clearing that pair, or changing it to 13/15, leaves 14 without its
/// partner, so U1 is named; pairing 13/15 after the clear names nothing,
/// as no layer U1 draws on changes partner then.
#[test]
fn rev4369_a_layer_that_loses_its_partner_names_the_bottom_part_on_it() {
    let mut engine = engine_with_bottom_part(&[(13, 14)]);
    assert_eq!(
        graphic_layers(&engine.board().footprints[0])[0],
        "Mechanical14"
    );
    assert_eq!(named_by(&engine, &[]), ["U1"]);
    assert_eq!(named_by(&engine, &[(13, 15)]), ["U1"]);
    change_pairs(&mut engine, &[]);
    assert!(named_by(&engine, &[(13, 15)]).is_empty());
}

/// A part named for a pair change is repaired by moving its drawing to the
/// other layer of the pair it had, not by flipping it: two flips bring it
/// back.
#[test]
fn rev4369_two_flips_bring_a_named_part_back_and_a_moved_drawing_repairs_it() {
    let mut engine = engine_with_bottom_part(&[]);
    change_pairs(&mut engine, &[(13, 15)]);
    let id = Uuid::from_u128(0x10);
    let flip = || vec![BoardCommand::Flip { footprint: id }];
    engine.execute_batch(flip()).unwrap();
    engine.execute_batch(flip()).unwrap();
    assert_eq!(
        graphic_layers(&engine.board().footprints[0]),
        BOTTOM_UNPAIRED
    );
    let mut board = engine.board().clone();
    board.footprints[0].graphics[0].layer = "Mechanical15".into();
    let mut engine = BoardEngine::new(board, 1);
    engine.execute_batch(flip()).unwrap();
    assert_eq!(graphic_layers(&engine.board().footprints[0]), TOP);
}
