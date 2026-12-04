//! A held rotate key is judged in the window it is pressed in
//! (`docs/DECISIONS.md`, "Held keys"): it runs once while the rotate
//! handler bends a run for that window, and repeats while it turns a
//! selection. Every scene is built and every key pressed through the GUI
//! driver (`crate::test_gui`, #2966).

use signex_types::schematic::{Point, SchematicSheet, Symbol};

use super::pcb_placement_window_tests::{U1, board};
use crate::test_gui::Scene;

const REPEATS: usize = 5;

/// Hold Shift+Space in `window`: the first press steps the corner mode and
/// no repeat steps it again.
fn assert_held_shift_space_bends_once(scene: &mut Scene, window: iced::window::Id) {
    // A board run steps the board's rule, a wire run the wires' (#3495).
    let modes = |scene: &Scene| (scene.corner_rule(), scene.board_corner_rule());
    let before = modes(scene);
    scene.press_shift_space(window);
    let stepped = modes(scene);
    assert_ne!(stepped, before, "the first press bends the run");
    for _ in 0..REPEATS {
        scene.repeat_shift_space(window);
        assert_eq!(modes(scene), stepped, "held: once");
    }
}

/// (a) A Track run in the main window: a held Shift+Space there bends it
/// once.
#[test]
fn a_held_shift_space_bends_a_main_window_track_run_once() {
    let mut scene = Scene::new();
    let a = scene.open_board("a.snxpcb", &board());
    let b = scene.open_board("b.snxpcb", &board());
    scene.undock(&a);
    scene.show_in_main(&b);
    let main = scene.main_window();
    scene.start_track_run(main, 12.0, 10.0);
    assert!(scene.is_routing_board_track_in(main), "the run is open");
    assert_held_shift_space_bends_once(&mut scene, main);
}

/// (b) A Track run open in an undocked board window while the main window
/// shows another board: a held Shift+Space there bends it once. The run is
/// opened by the Track tool from that window's menu and a first click there.
#[test]
fn a_held_shift_space_bends_an_undocked_track_run_once() {
    let mut scene = Scene::new();
    let a = scene.open_board("a.snxpcb", &board());
    let b = scene.open_board("b.snxpcb", &board());
    let window = scene.undock(&a);
    scene.show_in_main(&b);
    scene.start_track_run(window, 12.0, 10.0);
    assert!(scene.is_routing_board_track_in(window), "open there");
    let main = scene.main_window();
    assert!(!scene.is_routing_board_track_in(main), "not in the main");
    assert_held_shift_space_bends_once(&mut scene, window);
}

/// A sheet holding one symbol, R1 at (50.8, 50.8); returns it and R1.
fn sheet_with_one_symbol() -> (SchematicSheet, uuid::Uuid) {
    let symbol = uuid::Uuid::now_v7();
    let sheet = SchematicSheet {
        symbols: vec![Symbol {
            uuid: symbol,
            lib_id: "Device:R".to_string(),
            reference: "R1".to_string(),
            position: Point::new(50.8, 50.8),
            ..Default::default()
        }],
        ..Default::default()
    };
    (sheet, symbol)
}

/// (c) A wire run open in the main window and a selection in an undocked
/// window: the rotate handler bends the open wire run, which is app-wide,
/// for a key from any window (#2372), so a held Shift+Space there bends it
/// once and the selection is not turned. The held-key rule agrees with the
/// handler rather than turning the selection on every repeat.
#[test]
fn a_held_shift_space_beside_a_main_wire_run_bends_it_once() {
    let mut scene = Scene::new();
    let (sheet_b, symbol) = sheet_with_one_symbol();
    let a = scene.open_empty_sheet("a.snxsch");
    let b = scene.open_sheet("b.snxsch", &sheet_b);
    let window = scene.undock(&b);
    scene.select_all(window);
    assert_eq!(scene.sheet_selection_len(window), 1, "R1 is selected there");
    scene.show_in_main(&a);
    let main = scene.main_window();
    scene.start_wire_run(main);
    assert!(scene.is_drawing_wire_run(), "the main window's run is open");
    assert_eq!(scene.sheet_selection_len(window), 1, "R1 stays selected");
    assert_held_shift_space_bends_once(&mut scene, window);
    assert_eq!(scene.symbol_rotation(&b, symbol), 0.0, "not turned");
}

/// Hold Shift+Space in `window`: U1 on the board at `board` turns on the
/// first press and again on every repeat.
fn assert_held_shift_space_keeps_turning_u1(
    scene: &mut Scene,
    window: iced::window::Id,
    board: &std::path::Path,
) {
    scene.press_shift_space(window);
    let mut last = scene.footprint_rotation(board, U1);
    assert_ne!(last, 0.0, "the first press turns U1");
    for _ in 0..REPEATS {
        scene.repeat_shift_space(window);
        let now = scene.footprint_rotation(board, U1);
        assert_ne!(now, last, "held: U1 turns on every repeat");
        last = now;
    }
}

/// (d) The #2553 case: the main window shows a schematic with a wire run
/// started by a click, and U1 is selected in an undocked board window. The
/// rotate handler takes the board path there and never reaches the wire
/// run, so a held Shift+Space turns U1 on every repeat.
#[test]
fn a_held_shift_space_in_a_board_window_beside_a_main_wire_run_keeps_turning() {
    let mut scene = Scene::new();
    let a = scene.open_board("a.snxpcb", &board());
    let b = scene.open_board("b.snxpcb", &board());
    let window = scene.undock(&a);
    scene.show_in_main(&b);
    scene.click(window, 10.0, 10.0);
    scene.open_empty_sheet("w.snxsch");
    let main = scene.main_window();
    scene.start_wire_run(main);
    assert!(scene.is_drawing_wire_run(), "the main window's run is open");
    assert!(!scene.window_shows_pcb(main), "the main shows the sheet");
    assert_held_shift_space_keeps_turning_u1(&mut scene, window, &a);
}

/// (e) The reverse: the main window shows a board with U1 selected while a
/// wire run is open in an undocked schematic window (the run state is
/// app-wide). A held Shift+Space in the main window turns U1 on every
/// repeat.
#[test]
fn a_held_shift_space_on_a_main_window_board_beside_a_wire_run_keeps_turning() {
    let mut scene = Scene::new();
    let a = scene.open_board("a.snxpcb", &board());
    let b = scene.open_board("b.snxpcb", &board());
    scene.undock(&a);
    let sheet = scene.open_empty_sheet("w.snxsch");
    let sheet_window = scene.undock(&sheet);
    scene.show_in_main(&b);
    let main = scene.main_window();
    scene.click(main, 10.0, 10.0);
    scene.start_wire_run(sheet_window);
    assert!(scene.is_drawing_wire_run(), "a wire run is open");
    assert!(scene.window_shows_pcb(main), "the main shows a board");
    assert_held_shift_space_keeps_turning_u1(&mut scene, main, &b);
}
