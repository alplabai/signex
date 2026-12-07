//! #2396 — board selection through real canvas pointer events: the same
//! rules for one selected item or many, an empty click or box that clears,
//! and a board tool that gets every click while something is selected.

use std::collections::BTreeSet;
use std::path::PathBuf;

use iced::keyboard::{Event as KeyEvent, Modifiers};
use iced::widget::canvas::Program;
use iced::{Event, Rectangle, mouse};
use pcb_geom::ItemRef;
use signex_types::pcb::PcbBoard;
use uuid::Uuid;

use super::pcb_placement_window_tests::{click as board_click, in_main, menu_in_window};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::view::overlay_id::scope_pcb_canvas_message;
use crate::app::{EditMsg, Message, Signex};
use crate::canvas::Camera;
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::pcb_canvas::{PcbCanvas, PcbCanvasState};
use crate::test_gui::Scene;

const U1: Uuid = Uuid::from_u128(0x10);
const D1: Uuid = Uuid::from_u128(0x20);
const D2: Uuid = Uuid::from_u128(0x30);

const BOUNDS: Rectangle = Rectangle {
    x: 0.0,
    y: 0.0,
    width: 1200.0,
    height: 800.0,
};

/// Empty board space: no footprint, pad, track or via within reach, but on
/// the ratsnest line from U1's pad 1 to D1's pad 2.
const EMPTY_ON_RATSNEST: (f64, f64) = (20.0, 10.0);
/// Empty board space well away from everything.
const EMPTY: (f64, f64) = (30.0, 22.0);

/// U1, D1 and D2 along y = 10, at x = 10, 30 and 50, each with two 1 mm
/// pads 2 mm either side of its origin. U1's pad 1 and D1's pad 2 share
/// net 1, so a ratsnest line runs between them.
fn board() -> PcbBoard {
    let footprint = |id: Uuid, reference: &str, x: f64, pad: u128| {
        let net = |on: bool| {
            if on {
                serde_json::json!({"number": 1, "name": "N1"})
            } else {
                serde_json::Value::Null
            }
        };
        serde_json::json!({
            "uuid": id, "reference": reference,
            "position": {"x": x, "y": 10.0}, "rotation": 0.0, "layer": "TopCopper",
            "pads": [
                {"uuid": Uuid::from_u128(pad), "number": "1", "pad_type": "smd",
                 "shape": "rect", "position": {"x": 2.0, "y": 0.0},
                 "size": {"x": 1.0, "y": 1.0}, "drill": null, "layers": ["TopCopper"],
                 "net": net(id == U1)},
                {"uuid": Uuid::from_u128(pad + 1), "number": "2", "pad_type": "smd",
                 "shape": "rect", "position": {"x": -2.0, "y": 0.0},
                 "size": {"x": 1.0, "y": 1.0}, "drill": null, "layers": ["TopCopper"],
                 "net": net(id == D1)}
            ]
        })
    };
    serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 1.0, "trace_width": 0.3, "via_diameter": 0.8,
                  "via_drill": 0.4, "clearance": 0.2},
        "nets": [{"number": 1, "name": "N1"}],
        "footprints": [
            footprint(U1, "U1", 10.0, 0x11),
            footprint(D1, "D1", 30.0, 0x21),
            footprint(D2, "D2", 50.0, 0x31)
        ]
    }))
    .unwrap()
}

/// The app with the board open and the pointer's canvas state.
struct Rig {
    app: Signex,
    path: PathBuf,
    /// The undocked window whose canvas the pointer events go to (`None`:
    /// the main window's).
    window: Option<iced::window::Id>,
    state: PcbCanvasState,
    _dir: tempfile::TempDir,
}

fn rig() -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    framed(Rig {
        app,
        path,
        window: None,
        state: PcbCanvasState::default(),
        _dir: dir,
    })
}

/// Board A, the rig's board, undocked in its own window, which the rig's
/// pointer events go to; board B, returned, shown in the main window.
fn window_rig() -> (Rig, PathBuf) {
    let mut scene = Scene::new();
    let a = scene.open_board("a.snxpcb", &board());
    let b = scene.open_board("b.snxpcb", &board());
    let window = scene.undock(&a);
    scene.show_in_main(&b);
    let (app, dir) = scene.into_parts();
    let rig = Rig {
        app,
        path: a,
        window: Some(window),
        state: PcbCanvasState::default(),
        _dir: dir,
    };
    (framed(rig), b)
}

/// `rig` with its canvas sized and centred on the parts.
fn framed(mut rig: Rig) -> Rig {
    // The first event sizes the canvas (and fits a pending board fit).
    rig.send(
        Event::Mouse(mouse::Event::CursorMoved {
            position: iced::Point::new(600.0, 400.0),
        }),
        iced::Point::new(600.0, 400.0),
    );
    // Centre on the parts with room around them, so every point a test
    // uses is on the canvas.
    let canvas = rig.canvas();
    let step = Camera::zoom_step_factor(Camera::ZOOM_STEP_PERCENT_DEFAULT);
    for _ in 0..3 {
        let _ = canvas.zoom_about_centre(false, step);
    }
    canvas.center_on_world(30.0, 10.0);
    rig
}

impl Rig {
    /// The canvas the rig's pointer events go to.
    fn canvas(&self) -> &PcbCanvas {
        let interaction = &self.app.interaction_state;
        match self.window {
            Some(window) => &interaction.pcb_canvases[&window],
            None => &interaction.pcb_canvas,
        }
    }

    /// Run `event` through the canvas at `cursor` and the message it
    /// publishes through `Signex::update`, remapped for an undocked window
    /// as its view remaps it.
    fn send(&mut self, event: Event, cursor: iced::Point) {
        let interaction = &self.app.interaction_state;
        let canvas = match self.window {
            Some(window) => &interaction.pcb_canvases[&window],
            None => &interaction.pcb_canvas,
        };
        let action = canvas.update(
            &mut self.state,
            &event,
            BOUNDS,
            mouse::Cursor::Available(cursor),
        );
        if let Some(message) = action.and_then(|a| a.into_inner().0) {
            let message = match self.window {
                Some(window) => scope_pcb_canvas_message(window, message),
                None => message,
            };
            let _ = self.app.update(message);
        }
    }

    /// The canvas pixel showing board point `(x, y)`.
    fn screen(&self, (x, y): (f64, f64)) -> iced::Point {
        let canvas = self.canvas();
        let world = |sx: f32, sy: f32| canvas.screen_to_world(iced::Point::new(sx, sy), BOUNDS);
        let (o, ex, ey) = (world(0.0, 0.0), world(1.0, 0.0), world(0.0, 1.0));
        let (ax, ay) = (ex.x - o.x, ex.y - o.y);
        let (bx, by) = (ey.x - o.x, ey.y - o.y);
        let (wx, wy) = (x - o.x, y - o.y);
        let det = ax * by - bx * ay;
        let point = iced::Point::new(
            ((wx * by - bx * wy) / det) as f32,
            ((ax * wy - wx * ay) / det) as f32,
        );
        assert!(
            BOUNDS.contains(point),
            "board point ({x}, {y}) is off the canvas at {point:?}"
        );
        point
    }

    fn mods(&mut self, mods: Modifiers) {
        let event = Event::Keyboard(KeyEvent::ModifiersChanged(mods));
        self.send(event, iced::Point::ORIGIN);
    }

    fn press(&mut self, at: iced::Point) {
        let event = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
        self.send(event, at);
    }

    fn move_to(&mut self, at: iced::Point) {
        self.send(Event::Mouse(mouse::Event::CursorMoved { position: at }), at);
    }

    fn release(&mut self, at: iced::Point) {
        let event = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        self.send(event, at);
    }

    /// Press and release in place at board point `at`, with `mods` held.
    fn click_with(&mut self, mods: Modifiers, at: (f64, f64)) {
        let p = self.screen(at);
        self.mods(mods);
        self.move_to(p);
        self.press(p);
        self.release(p);
        self.mods(Modifiers::default());
    }

    fn click(&mut self, at: (f64, f64)) {
        self.click_with(Modifiers::default(), at);
    }

    /// Drag a box from board point `from` to `to`, with `mods` held.
    fn drag_box(&mut self, mods: Modifiers, from: (f64, f64), to: (f64, f64)) {
        let (from, to) = (self.screen(from), self.screen(to));
        self.mods(mods);
        self.press(from);
        self.move_to(iced::Point::new(
            (from.x + to.x) / 2.0,
            (from.y + to.y) / 2.0,
        ));
        self.move_to(to);
        self.release(to);
        self.mods(Modifiers::default());
    }

    /// The footprints selected, whole.
    fn selected(&self) -> BTreeSet<Uuid> {
        self.app
            .interaction_state
            .pcb_selection
            .selection()
            .items()
            .filter_map(|item| match item {
                ItemRef::Footprint(id) => Some(id),
                _ => None,
            })
            .collect()
    }

    fn selection_len(&self) -> usize {
        self.app
            .interaction_state
            .pcb_selection
            .selection()
            .items()
            .count()
    }

    /// U1, D1 and D2 selected by a click and two Ctrl clicks.
    fn select_all_three(&mut self) {
        self.click((10.0, 10.0));
        self.click_with(Modifiers::CTRL, (30.0, 10.0));
        self.click_with(Modifiers::CTRL, (50.0, 10.0));
        assert_eq!(self.selected(), BTreeSet::from([U1, D1, D2]));
    }

    fn board(&self) -> &PcbBoard {
        self.app
            .document_state
            .pcb_board(&self.path)
            .expect("board")
    }
}

fn set(ids: &[Uuid]) -> BTreeSet<Uuid> {
    ids.iter().copied().collect()
}

#[test]
fn a_plain_click_on_empty_space_clears_one_or_many() {
    let mut rig = rig();
    rig.click((10.0, 10.0));
    assert_eq!(rig.selected(), set(&[U1]));
    rig.click(EMPTY);
    assert_eq!(rig.selection_len(), 0, "one selected item is cleared");

    rig.select_all_three();
    rig.click(EMPTY);
    assert_eq!(rig.selection_len(), 0, "three selected items are cleared");
}

#[test]
fn the_ratsnest_line_is_empty_space() {
    let mut rig = rig();
    rig.select_all_three();
    rig.click(EMPTY_ON_RATSNEST);
    assert_eq!(rig.selection_len(), 0);
}

#[test]
fn a_plain_click_on_an_unselected_item_selects_only_it() {
    let mut rig = rig();
    rig.click((10.0, 10.0));
    rig.click_with(Modifiers::CTRL, (30.0, 10.0));
    assert_eq!(rig.selected(), set(&[U1, D1]));
    rig.click((50.0, 10.0));
    assert_eq!(rig.selected(), set(&[D2]));
    assert_eq!(rig.selection_len(), 1);
}

#[test]
fn a_plain_click_on_a_selected_item_keeps_only_it() {
    let mut rig = rig();
    rig.select_all_three();
    rig.click((30.0, 10.0));
    assert_eq!(rig.selected(), set(&[D1]));
    assert_eq!(rig.selection_len(), 1);
}

#[test]
fn shift_or_ctrl_click_toggles_one_item_and_keeps_the_rest() {
    for mods in [Modifiers::SHIFT, Modifiers::CTRL] {
        let mut rig = rig();
        rig.select_all_three();
        rig.click_with(mods, (30.0, 10.0));
        assert_eq!(rig.selected(), set(&[U1, D2]), "{mods:?} takes D1 out");
        rig.click_with(mods, (30.0, 10.0));
        assert_eq!(rig.selected(), set(&[U1, D1, D2]), "{mods:?} puts D1 back");
        rig.click_with(mods, EMPTY);
        assert_eq!(
            rig.selected(),
            set(&[U1, D1, D2]),
            "{mods:?} on empty space keeps the selection"
        );
    }
}

#[test]
fn esc_clears_many() {
    let mut rig = rig();
    rig.select_all_three();
    rig.app.clear_pcb_selection();
    assert_eq!(rig.selection_len(), 0);
}

#[test]
fn a_box_from_empty_space_replaces_and_shift_adds() {
    let mut rig = rig();
    rig.click((10.0, 10.0));
    // Left to right around D1 and D2: a window box.
    rig.drag_box(Modifiers::default(), (26.0, 6.0), (54.0, 14.0));
    assert_eq!(rig.selected(), set(&[D1, D2]), "the box replaces U1");

    rig.drag_box(Modifiers::SHIFT, (6.0, 6.0), (14.0, 14.0));
    assert_eq!(rig.selected(), set(&[U1, D1, D2]), "Shift adds U1");
}

#[test]
fn an_empty_box_clears_unless_shift_or_ctrl() {
    let mut rig = rig();
    rig.select_all_three();
    for mods in [Modifiers::SHIFT, Modifiers::CTRL] {
        rig.drag_box(mods, (26.0, 18.0), (34.0, 26.0));
        assert_eq!(rig.selected(), set(&[U1, D1, D2]), "{mods:?} keeps it");
    }
    rig.drag_box(Modifiers::default(), (26.0, 18.0), (34.0, 26.0));
    assert_eq!(rig.selection_len(), 0, "a plain empty box clears");
}

/// The maintainer's report: a footprint stays selected and the Track tool
/// then places nothing. With U1 selected and Track armed, a click on empty
/// board and a slightly dragged click on U1's pad place one track run, as
/// one undo step, and U1 does not move.
#[test]
fn track_places_with_a_footprint_selected() {
    let mut rig = rig();
    rig.click((10.0, 10.0));
    assert_eq!(rig.selected(), set(&[U1]));
    let before = serde_json::to_string(rig.board()).unwrap();
    let u1_at = rig.board().footprints[0].position;

    let id = AppCommandId::new("place_board_track").expect("a catalog id");
    let _ = rig.app.update(Message::Menu(MenuMessage::Command(id)));
    assert!(
        rig.app.interaction_state.pcb_tool.is_some(),
        "Track is armed"
    );
    assert!(rig.app.interaction_state.pcb_canvas.is_clicks_only());

    // Start on empty board.
    rig.click((20.0, 16.0));
    assert!(
        rig.board().segments.is_empty(),
        "the start adds nothing yet"
    );
    // End on U1's pad 1, the press jiggled past the drag threshold.
    let pad = rig.screen((12.0, 10.0));
    rig.move_to(pad);
    rig.press(pad);
    rig.move_to(iced::Point::new(pad.x + 8.0, pad.y + 6.0));
    rig.release(iced::Point::new(pad.x + 8.0, pad.y + 6.0));

    assert!(!rig.board().segments.is_empty(), "a track run is placed");
    assert_eq!(rig.board().footprints[0].position, u1_at, "U1 did not move");
    let _ = rig.app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(
        serde_json::to_string(rig.board()).unwrap(),
        before,
        "one undo step takes the run back"
    );
}

/// Arming a tool ends a Move waiting on the cursor, so its clicks are the
/// tool's.
#[test]
fn arming_a_tool_ends_a_pending_move() {
    let mut rig = rig();
    rig.click((10.0, 10.0));
    let id = AppCommandId::new("move_object").expect("a catalog id");
    let _ = rig.app.update(Message::Menu(MenuMessage::Command(id)));
    assert!(rig.app.interaction_state.pcb_carry.is_some(), "Move waits");
    let id = AppCommandId::new("place_board_via").expect("a catalog id");
    let _ = rig.app.update(Message::Menu(MenuMessage::Command(id)));
    assert!(
        rig.app.interaction_state.pcb_carry.is_none(),
        "the Move ended"
    );
    rig.click(EMPTY);
    assert_eq!(rig.board().vias.len(), 1, "the click placed a via");
}

/// The layers of everything a String or Graphics tool can place: strings,
/// drawings, tracks and track arcs.
fn placed_layers(board: &PcbBoard) -> Vec<String> {
    let texts = board.texts.iter().map(|t| t.layer.clone());
    let drawings = board.graphics.iter().map(|g| g.layer.clone());
    let tracks = board.segments.iter().map(|s| s.layer.clone());
    let arcs = board.free.arcs.iter().map(|a| a.layer.clone());
    texts.chain(drawings).chain(tracks).chain(arcs).collect()
}

/// #2869 — String and every Graphics tool, armed as the PCB Active Bar arms
/// them, place from real pointer clicks on the canvas: on the board as it
/// opens (top copper) and on the top overlay, on that layer, one undo step
/// each, and the tool stays armed.
#[test]
fn string_and_graphics_tools_place_from_canvas_clicks() {
    use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
    let overlay = PcbLayer::Technical(TechnicalLayer::SilkscreenTop);
    let layers = [(None, "TopCopper"), (Some(overlay), "TopSilkscreen")];
    let cases: [(&str, &[(f64, f64)]); 6] = [
        ("place_board_string", &[(30.0, 22.0)]),
        ("place_board_line", &[(26.0, 20.0), (34.0, 20.0)]),
        (
            "place_board_graphic_arc",
            &[(30.0, 22.0), (34.0, 22.0), (30.0, 26.0)],
        ),
        ("place_board_circle", &[(30.0, 22.0), (33.0, 22.0)]),
        ("place_board_rectangle", &[(26.0, 18.0), (34.0, 26.0)]),
        ("place_board_text_frame", &[(26.0, 18.0), (34.0, 26.0)]),
    ];
    for ((command, points), (pick, layer)) in cases
        .into_iter()
        .flat_map(|case| layers.map(|layer| (case, layer)))
    {
        let mut rig = rig();
        if let Some(pick) = pick {
            let pick = crate::app::PcbViewMsg::ActiveLayerPicked(pick);
            let _ = rig.app.update(Message::Pcb(crate::app::PcbMsg::View(pick)));
        }
        let before = serde_json::to_string(rig.board()).unwrap();
        let id = AppCommandId::new(command).expect("a catalog id");
        let _ = rig.app.update(Message::Menu(MenuMessage::Command(id)));
        assert!(
            rig.app.interaction_state.pcb_tool.is_some(),
            "{command} armed"
        );
        for &at in points {
            rig.click(at);
        }
        assert_eq!(
            placed_layers(rig.board()),
            [layer],
            "{command} placed one object on {layer}"
        );
        assert!(
            rig.app.interaction_state.pcb_tool.is_some(),
            "{command} stays armed"
        );
        let _ = rig.app.update(Message::Edit(EditMsg::Undo));
        assert_eq!(
            serde_json::to_string(rig.board()).unwrap(),
            before,
            "{command} on {layer}: one undo step"
        );
    }
}

/// What the board canvas draws: the strokes, rings and fills of the scene
/// both the CPU and the GPU mount render, and the texts its text layer
/// paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Drawn {
    lines: usize,
    arcs: usize,
    circles: usize,
    polygons: usize,
    texts: usize,
}

fn drawn(canvas: &PcbCanvas) -> Drawn {
    let scene = canvas.gpu_scene().expect("the board is drawn");
    let snapshot = canvas.active_renderer_snapshot().expect("a board snapshot");
    Drawn {
        lines: scene.lines.len() + scene.overlay_lines.len(),
        arcs: scene.arcs.len(),
        circles: scene.circles.len() + scene.overlay_circles.len(),
        polygons: scene.polygons.len() + scene.top_polygons.len() + scene.overlay_polygons.len(),
        texts: snapshot.texts.len(),
    }
}

/// #2869 — what String and each Graphics tool place on the top overlay is
/// in the board canvas's render: a string adds one text, a line one stroke,
/// a circle one ring, and an arc, a rectangle and a text frame add strokes
/// or text lines. Undo leaves the render as it was.
#[test]
fn string_and_graphics_tools_place_what_the_board_canvas_draws() {
    use signex_types::pcb_layer::{PcbLayer, TechnicalLayer};
    type Count = fn(&Drawn) -> usize;
    fn lines(drawn: &Drawn) -> usize {
        drawn.lines
    }
    fn circles(drawn: &Drawn) -> usize {
        drawn.circles
    }
    fn texts(drawn: &Drawn) -> usize {
        drawn.texts
    }
    // The tool, its clicks, what it adds to and whether by exactly one.
    type Case = (&'static str, &'static [(f64, f64)], Count, bool);
    let cases: [Case; 6] = [
        ("place_board_string", &[(30.0, 22.0)], texts, true),
        (
            "place_board_line",
            &[(26.0, 20.0), (34.0, 20.0)],
            lines,
            true,
        ),
        (
            "place_board_graphic_arc",
            &[(30.0, 22.0), (34.0, 22.0), (30.0, 26.0)],
            lines,
            false,
        ),
        (
            "place_board_circle",
            &[(30.0, 22.0), (33.0, 22.0)],
            circles,
            true,
        ),
        (
            "place_board_rectangle",
            &[(26.0, 18.0), (34.0, 26.0)],
            lines,
            false,
        ),
        (
            "place_board_text_frame",
            &[(26.0, 18.0), (34.0, 26.0)],
            texts,
            false,
        ),
    ];
    let overlay = PcbLayer::Technical(TechnicalLayer::SilkscreenTop);
    for (command, points, count, by_one) in cases {
        let mut rig = rig();
        let pick = crate::app::PcbViewMsg::ActiveLayerPicked(overlay);
        let _ = rig.app.update(Message::Pcb(crate::app::PcbMsg::View(pick)));
        let id = AppCommandId::new(command).expect("a catalog id");
        let _ = rig.app.update(Message::Menu(MenuMessage::Command(id)));
        let before = drawn(rig.canvas());
        for &at in points {
            rig.click(at);
        }
        assert_eq!(
            placed_layers(rig.board()),
            ["TopSilkscreen"],
            "{command} placed one object"
        );
        let after = drawn(rig.canvas());
        if by_one {
            assert_eq!(count(&after), count(&before) + 1, "{command}: {after:?}");
        } else {
            assert!(count(&after) > count(&before), "{command}: {after:?}");
        }
        let _ = rig.app.update(Message::Edit(EditMsg::Undo));
        assert_eq!(drawn(rig.canvas()), before, "{command}: undone");
    }
}

fn board_json(app: &Signex, path: &std::path::Path) -> String {
    serde_json::to_string(app.document_state.pcb_board(path).expect("board")).unwrap()
}

fn undo_len(app: &Signex, path: &std::path::Path) -> usize {
    let engine = app.document_state.board_engine(path).expect("engine");
    engine.undo_len()
}

/// #2869 — String and Line armed in an undocked board window place from
/// pointer clicks on that window's canvas: on the window's board, one undo
/// step each, which the window's Undo takes back. The main window's board
/// takes nothing, not even a click on it. An undocked window mounts no PCB
/// Active Bar, so the tool is armed from the window's menu bar.
#[test]
fn string_and_line_place_from_clicks_in_an_undocked_board_window() {
    let cases: [(&str, &[(f64, f64)]); 2] = [
        ("place_board_string", &[(30.0, 22.0)]),
        ("place_board_line", &[(26.0, 20.0), (34.0, 20.0)]),
    ];
    for (command, points) in cases {
        let (mut rig, main_board) = window_rig();
        let window = rig.window.expect("an undocked window");
        let before = serde_json::to_string(rig.board()).unwrap();
        let main_before = board_json(&rig.app, &main_board);
        let steps = undo_len(&rig.app, &rig.path);
        menu_in_window(&mut rig.app, window, command);
        let armed = rig.app.interaction_state.pcb_tool.as_ref();
        assert_eq!(
            armed.map(|session| (session.path.clone(), session.window)),
            Some((rig.path.clone(), Some(window))),
            "{command} armed on the window's board"
        );
        for &at in points {
            rig.click(at);
        }
        assert_eq!(
            placed_layers(rig.board()),
            ["TopCopper"],
            "{command} placed one object on the window's board"
        );
        assert_eq!(
            undo_len(&rig.app, &rig.path),
            steps + 1,
            "{command}: one undo step"
        );
        assert!(
            rig.app.interaction_state.pcb_tool.is_some(),
            "{command} stays armed"
        );
        in_main(&mut rig.app, board_click(30.0, 22.0));
        assert_eq!(
            board_json(&rig.app, &main_board),
            main_before,
            "{command}: the main window's board took nothing"
        );
        menu_in_window(&mut rig.app, window, "undo");
        assert_eq!(
            serde_json::to_string(rig.board()).unwrap(),
            before,
            "{command}: the window's Undo took it back"
        );
    }
}
