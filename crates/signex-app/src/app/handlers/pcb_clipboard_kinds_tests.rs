//! #3508: Copy, Cut and Paste carry areas, board strings, drawings, free
//! pads, arcs and dimensions, driven through `Signex::update` as the menu,
//! keys and context menu drive them.

use std::path::{Path, PathBuf};

use pcb_geom::{ClickMode, ItemRef, PickKind};
use signex_types::format::{SnxPcb, mm_as_stored_nm};
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension::BoardDimension;
use signex_types::pcb_graphic::BoardGraphicKind;
use signex_types::pcb_options::GridUse;
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::path_ops::settle_task;
use crate::app::{EditMsg, FileMsg, Message, Signex};
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::pcb_canvas::PcbCanvasMsg;

const TRACK: Uuid = Uuid::from_u128(0x30);
const VIA: Uuid = Uuid::from_u128(0x40);
const POUR: Uuid = Uuid::from_u128(0x50);
const TEXT: Uuid = Uuid::from_u128(0x60);
const LINE: Uuid = Uuid::from_u128(0x70);
const PAD: Uuid = Uuid::from_u128(0x80);
const ARC: Uuid = Uuid::from_u128(0x90);
const DIMENSION: Uuid = Uuid::from_u128(0xa0);

/// A GND track and via, a GND pour, a string and a line on the top
/// silkscreen, a GND free pad, a VCC arc and a radial dimension on it.
fn board() -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(1),
        "nets": [{"number": 1, "name": "GND"}, {"number": 2, "name": "VCC"}],
        "segments": [{"uuid": TRACK, "start": {"x": 40.0, "y": 0.0},
                      "end": {"x": 50.0, "y": 0.0}, "width": 0.25,
                      "layer": "TopCopper", "net": 1}],
        "vias": [{"uuid": VIA, "position": {"x": 60.0, "y": 0.0}, "diameter": 0.6, "net": 1}],
        "zones": [{"uuid": POUR, "net": 1, "net_name": "GND", "layer": "TopCopper",
                   "outline": [{"x": 10.0, "y": 20.0}, {"x": 20.0, "y": 20.0},
                               {"x": 20.0, "y": 30.0}, {"x": 10.0, "y": 30.0}],
                   "fill_type": "pour", "clearance": 0.5}],
        "texts": [{"uuid": TEXT, "text": "REV A", "position": {"x": 30.0, "y": 20.0},
                   "layer": "TopSilkscreen", "font_size": 1.0}],
        "graphics": [{"uuid": LINE, "graphic_type": "line", "layer": "TopSilkscreen",
                      "width": 0.15, "start": {"x": 40.0, "y": 20.0},
                      "end": {"x": 50.0, "y": 20.0}}],
        "free": {
            "pads": [{"uuid": PAD, "number": "3", "pad_type": "smd", "shape": "rect",
                      "position": {"x": 60.0, "y": 20.0}, "size": {"x": 1.0, "y": 1.0},
                      "drill": null, "layers": ["TopCopper"],
                      "net": {"number": 1, "name": "GND"}}],
            "arcs": [{"uuid": ARC, "start": {"x": 70.0, "y": 20.0},
                      "mid": {"x": 72.0, "y": 22.0}, "end": {"x": 74.0, "y": 20.0},
                      "width": 0.25, "layer": "TopCopper", "net": 2}]
        }
    }))
    .unwrap();
    let circle = signex_engine::pcb::dimension_refit::circle_by_id(&board, ARC).expect("a circle");
    let dimension = BoardDimension::radial(DIMENSION, &circle, Point::new(80.0, 20.0));
    board.free.dimensions.push(dimension);
    board
}

fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    app_with(dir, board())
}

fn app_with(dir: &Path, board: PcbBoard) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    crate::test_adapter::saves_to_disk(&mut app);
    (app, path)
}

fn live_board<'a>(app: &'a Signex, path: &Path) -> &'a PcbBoard {
    app.document_state.pcb_board(path).expect("board")
}

fn live(app: &Signex, path: &Path) -> String {
    serde_json::to_string(live_board(app, path)).unwrap()
}

fn run(app: &mut Signex, id: &str) {
    let command = AppCommandId::new(id).expect("a catalog id");
    let _ = app.update(Message::Menu(MenuMessage::Command(command)));
}

fn click(app: &mut Signex, x: f64, y: f64) {
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::Clicked {
        at: Point::new(x, y),
        tolerance_mm: 0.05,
        mode: ClickMode::Replace,
    }));
}

fn point_at(app: &mut Signex, x: f64, y: f64) {
    let _ = app.update(Message::PcbCanvas(PcbCanvasMsg::PointerMoved {
        at: Point::new(x, y),
        zoom_pct: 100.0,
        tolerance_mm: 0.05,
    }));
}

/// `at` on the grid a paste with no footprint snaps to.
fn on_grid(board: &PcbBoard, at: Point) -> Point {
    let grid = signex_engine::pcb::placement::grid_for(board, GridUse::NonComponents);
    grid.snap_delta(Point::new(0.0, 0.0), at)
}

/// What selects each item of [`board`] this issue carries.
fn new_kinds() -> [ItemRef; 6] {
    [
        ItemRef::Zone {
            zone: POUR,
            kind: PickKind::Polygons,
        },
        ItemRef::Text(TEXT),
        ItemRef::Graphic {
            graphic: LINE,
            kind: PickKind::of_graphic(BoardGraphicKind::Line),
        },
        ItemRef::FreePad(PAD),
        ItemRef::Arc(ARC),
        ItemRef::Dimension(DIMENSION),
    ]
}

/// Select exactly `items` on the board in view, as a box over them does.
fn select(app: &mut Signex, items: &[ItemRef]) {
    app.select_pcb_items(items);
    let selection = app.interaction_state.pcb_selection.selection();
    for item in items {
        assert!(selection.contains(*item), "{item:?} is selectable");
    }
}

/// The item of `board` that `item` names under `uuid`, with its first point:
/// what the test follows across a paste.
fn first_point(board: &PcbBoard, item: ItemRef, uuid: Uuid) -> Option<Point> {
    match item {
        ItemRef::Zone { .. } => (board.zones.iter())
            .find(|z| z.uuid == uuid)
            .map(|z| z.outline[0]),
        ItemRef::Text(_) => (board.texts.iter())
            .find(|t| t.uuid == uuid)
            .map(|t| t.position),
        ItemRef::Graphic { .. } => (board.graphics.iter())
            .find(|g| g.uuid == uuid)
            .and_then(|g| g.start),
        ItemRef::FreePad(_) => (board.free.pads.iter())
            .find(|p| p.uuid == uuid)
            .map(|p| p.position),
        ItemRef::Arc(_) => (board.free.arcs.iter())
            .find(|a| a.uuid == uuid)
            .map(|a| a.start),
        ItemRef::Dimension(_) => (board.free.dimensions.iter())
            .find(|d| d.uuid == uuid)
            .map(|d| d.start),
        ItemRef::Track(_) => (board.segments.iter())
            .find(|s| s.uuid == uuid)
            .map(|s| s.start),
        ItemRef::Via(_) => (board.vias.iter())
            .find(|v| v.uuid == uuid)
            .map(|v| v.position),
        _ => None,
    }
}

fn uuid_of(item: ItemRef) -> Uuid {
    match item {
        ItemRef::Zone { zone, .. } => zone,
        ItemRef::Graphic { graphic, .. } => graphic,
        ItemRef::Text(id)
        | ItemRef::FreePad(id)
        | ItemRef::Arc(id)
        | ItemRef::Dimension(id)
        | ItemRef::Track(id)
        | ItemRef::Via(id) => id,
        other => panic!("not a kind this test pastes: {other:?}"),
    }
}

/// The one selected item of `item`'s kind other than the source: the copy
/// the paste selected.
fn pasted_of(app: &Signex, item: ItemRef) -> Uuid {
    let picked: Vec<Uuid> = (app.interaction_state.pcb_selection.selection().items())
        .filter(|picked| std::mem::discriminant(picked) == std::mem::discriminant(&item))
        .map(uuid_of)
        .collect();
    assert_eq!(picked.len(), 1, "{item:?}: the copy alone is selected");
    assert_ne!(picked[0], uuid_of(item), "{item:?} takes a new id");
    picked[0]
}

#[test]
fn copy_then_paste_places_each_kind_at_the_cursor_in_one_undo_step() {
    for item in new_kinds() {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = app_with_board(dir.path());
        let before = live(&app, &path);
        select(&mut app, &[item]);
        run(&mut app, "copy");
        let copy = app.interaction_state.pcb_clipboard.as_ref();
        let copy = copy.unwrap_or_else(|| panic!("{item:?} is copied"));
        assert_eq!(copy.len(), 1, "{item:?}");
        let origin = copy.origin();

        run(&mut app, "paste");
        point_at(&mut app, 30.3, 60.1);
        assert_eq!(live(&app, &path), before, "{item:?}: nothing lands yet");
        click(&mut app, 30.3, 60.1);
        assert!(app.interaction_state.pcb_carry.is_none(), "{item:?}");

        let new = pasted_of(&app, item);
        let board = live_board(&app, &path);
        let source = first_point(board, item, uuid_of(item)).expect("the source stays");
        let pasted = first_point(board, item, new).expect("the copy is on the board");
        let to = on_grid(board, Point::new(30.3, 60.1));
        let expected = Point::new(to.x + (source.x - origin.x), to.y + (source.y - origin.y));
        assert!(
            (pasted.x - expected.x).abs() < 1e-9 && (pasted.y - expected.y).abs() < 1e-9,
            "{item:?}: {pasted:?} is not {expected:?}"
        );

        let _ = app.update(Message::Edit(EditMsg::Undo));
        assert_eq!(live(&app, &path), before, "{item:?}: one undo");
    }
}

#[test]
fn a_pasted_pour_and_pad_keep_their_net_and_layer() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let pour = new_kinds()[0];
    let pad = ItemRef::FreePad(PAD);
    select(&mut app, &[pour, pad]);
    run(&mut app, "duplicate");
    let board = live_board(&app, &path);
    let zone = board.zones.iter().find(|z| z.uuid != POUR).expect("pasted");
    assert_eq!(
        (zone.net, zone.net_name.as_str(), zone.layer.as_str()),
        (1, "GND", "TopCopper")
    );
    let free = board
        .free
        .pads
        .iter()
        .find(|p| p.uuid != PAD)
        .expect("pasted");
    let net = free.net.as_ref().expect("GND is kept");
    assert_eq!((net.number, free.number.as_str()), (1, "3"));
    assert_eq!(free.layers, board.free.pads[0].layers);
}

#[test]
fn cut_then_paste_moves_a_pour_and_a_string() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let before = live(&app, &path);
    let pour = new_kinds()[0];
    select(&mut app, &[pour, ItemRef::Text(TEXT)]);
    run(&mut app, "cut");
    let board = live_board(&app, &path);
    assert!(
        board.zones.is_empty() && board.texts.is_empty(),
        "both are cut"
    );
    let cut = live(&app, &path);

    run(&mut app, "paste");
    point_at(&mut app, 40.0, 60.0);
    click(&mut app, 40.0, 60.0);
    let board = live_board(&app, &path);
    assert_eq!((board.zones.len(), board.texts.len()), (1, 1), "moved");
    assert_ne!(board.zones[0].uuid, POUR);
    assert_ne!(board.zones[0].outline, board_zone_outline());

    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(live(&app, &path), cut, "one undo takes the paste back");
    let _ = app.update(Message::Edit(EditMsg::Undo));
    assert_eq!(live(&app, &path), before, "a second puts the cut back");
}

fn board_zone_outline() -> Vec<Point> {
    board().zones[0].outline.clone()
}

#[test]
fn a_mixed_paste_round_trips_through_save_and_load() {
    let dir = tempfile::tempdir().unwrap();
    let text = SnxPcb::new(board()).write_string().expect("saves");
    std::fs::write(dir.path().join("board.snxpcb"), text).expect("the board file is there");
    let (mut app, path) = app_with_board(dir.path());
    let mixed = [
        ItemRef::Track(TRACK),
        ItemRef::Via(VIA),
        new_kinds()[0],
        ItemRef::Text(TEXT),
    ];
    select(&mut app, &mixed);
    run(&mut app, "copy");
    run(&mut app, "paste");
    point_at(&mut app, 30.0, 60.0);
    click(&mut app, 30.0, 60.0);
    let pasted: Vec<(ItemRef, Uuid, Point)> = mixed
        .iter()
        .map(|item| {
            let new = pasted_of(&app, *item);
            let at = first_point(live_board(&app, &path), *item, new).expect("pasted");
            (*item, new, at)
        })
        .collect();

    let task = app.update(Message::File(FileMsg::Save));
    settle_task(&mut app, task);
    let saved = std::fs::read_to_string(&path).expect("the board is saved");
    let loaded = SnxPcb::parse(&saved).expect("the board loads").board;
    assert!(loaded.unknown.load_repairs.is_empty(), "no id is repaired");
    assert_ne!(saved, SnxPcb::new(board()).write_string().unwrap(), "saved");
    let mut reopened = app_workspace(&dir.path().to_string_lossy(), &[]);
    let again = dir.path().join("again.snxpcb");
    reopened.open_pcb_tab(again.clone(), "again".into(), loaded);
    let board = live_board(&reopened, &again);
    // The file keeps whole nanometres, so a point survives as its stored nm.
    let stored = |p: Point| (mm_as_stored_nm(p.x), mm_as_stored_nm(p.y));
    for (item, new, at) in pasted {
        let reread = first_point(board, item, new).map(stored);
        assert_eq!(reread, Some(stored(at)), "{item:?} survives");
    }
}

/// #3549 nit 15: Cut deletes what it copied. A pour that follows a Net
/// Blanket is not copied, so it stays on the board; the string beside it
/// is cut.
#[test]
fn cut_leaves_a_blanket_pour_it_did_not_copy() {
    use signex_types::schematic::InstancePath;
    use signex_types::zone_blanket::BlanketPourLink;
    let dir = tempfile::tempdir().unwrap();
    let mut source = board();
    let link = BlanketPourLink::new(InstancePath::default(), Uuid::from_u128(0x51));
    source.zones[0].blanket = Some(link);
    let (mut app, path) = app_with(dir.path(), source);
    select(&mut app, &[new_kinds()[0], ItemRef::Text(TEXT)]);
    run(&mut app, "cut");
    let board = live_board(&app, &path);
    assert!(board.texts.is_empty(), "the string is cut");
    assert_eq!(board.zones.len(), 1, "the blanket pour stays");
    let copy = app
        .interaction_state
        .pcb_clipboard
        .as_ref()
        .expect("a copy");
    assert_eq!(copy.len(), 1, "only the string was copied");
}

/// #3575 item 13: the Cut that keeps a Net Blanket pour says so in
/// Messages, with the reason.
#[test]
fn a_cut_that_keeps_a_blanket_pour_says_why() {
    use signex_types::schematic::InstancePath;
    use signex_types::zone_blanket::BlanketPourLink;
    let dir = tempfile::tempdir().unwrap();
    let mut source = board();
    let link = BlanketPourLink::new(InstancePath::default(), Uuid::from_u128(0x51));
    source.zones[0].blanket = Some(link);
    let (mut app, _path) = app_with(dir.path(), source);
    // After the count's isolation marks, so a plain `contains` finds it.
    let needle = "Update PCB keeps one pour per Net Blanket";
    // The Cut is handled in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();
    select(&mut app, &[new_kinds()[0], ItemRef::Text(TEXT)]);
    run(&mut app, "cut");
    assert_eq!(caught.count(needle), 1);
    let said = crate::diagnostics::recent_entries()
        .into_iter()
        .map(|entry| entry.message.replace(['\u{2068}', '\u{2069}'], ""))
        .any(|line| {
            line == "Cut: 1 Net Blanket pour stays on the board. Update PCB keeps one pour \
                     per Net Blanket, so a pour that follows one is not copied or cut."
        });
    assert!(said, "the line gives the reason");
}

/// #3549 nit 17: a paste onto a board without a copper layer the copy
/// uses is refused whole, with the Messages line naming the layer.
#[test]
fn a_paste_onto_a_board_without_the_copys_layer_says_so() {
    use signex_engine::pcb::{BoardClipboard, BoardItemId};
    // #4135: counts only this thread's lines; a sibling paste test logs the
    // same words at the same time.
    let scope = crate::test_scope::TestScope::begin();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let mut four_layers = board();
    four_layers.layers = serde_json::from_value(serde_json::json!([
        {"id": 0, "name": "TopCopper", "layer_type": "signal"},
        {"id": 1, "name": "Inner1Copper", "layer_type": "signal"},
        {"id": 2, "name": "Inner2Copper", "layer_type": "signal"},
        {"id": 31, "name": "BottomCopper", "layer_type": "signal"}
    ]))
    .unwrap();
    four_layers.texts[0].layer = "Inner1Copper".into();
    let copy = BoardClipboard::copy(&four_layers, &[BoardItemId::Text(TEXT)], 1.0)
        .unwrap()
        .expect("the string is copied");
    app.interaction_state.pcb_clipboard = Some(copy);
    let needle = "which this board does not have";
    let before = scope.count(needle);
    let unchanged = live(&app, &path);
    run(&mut app, "paste");
    point_at(&mut app, 30.0, 60.0);
    click(&mut app, 30.0, 60.0);
    assert_eq!(live(&app, &path), unchanged, "nothing was pasted");
    assert_eq!(scope.count(needle), before + 1);
    let said = (scope.lines().into_iter())
        .map(|entry| entry.message.replace(['\u{2068}', '\u{2069}'], ""))
        .any(|line| {
            line.contains("Paste: nothing was pasted. The copy holds an item on Inner1Copper")
        });
    assert!(said, "the line names the command and the layer");
}
