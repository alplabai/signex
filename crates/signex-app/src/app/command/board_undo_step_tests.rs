//! What the router adds to a board command planned in the core (#2326): the
//! name of its one undo step, and the words around a run that fails.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::pcb::{PcbBoard, Point, Room, RoomOutline, RoomSource};
use signex_types::pcb_panel::BoardPanel;
use signex_types::pcb_stack::LayerStack;
use signex_types::schematic::InstancePath;
use uuid::Uuid;

use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::keymap::AppCommandId;

const SHEET: Uuid = Uuid::from_u128(0xA);
const PART: Uuid = Uuid::from_u128(0x10);
const PAD: Uuid = Uuid::from_u128(0x11);
const SECOND_PART: Uuid = Uuid::from_u128(0x20);
const SECOND_PAD: Uuid = Uuid::from_u128(0x21);
const TRACK: Uuid = Uuid::from_u128(0x101);
const LOCKED_TRACK: Uuid = Uuid::from_u128(0x102);
const VIA: Uuid = Uuid::from_u128(0x201);
const POUR: Uuid = Uuid::from_u128(0x301);

fn part(id: Uuid, pad: Uuid, reference: &str, x: f64) -> Value {
    json!({
        "uuid": id, "reference": reference,
        "position": {"x": x, "y": 10.0}, "layer": "TopCopper",
        "pads": [{"uuid": pad, "number": "1", "pad_type": "smd", "shape": "circle",
                  "position": {"x": 0.0, "y": 0.0}, "size": {"x": 2.0, "y": 2.0},
                  "drill": null, "layers": ["TopCopper"],
                  "net": {"number": 1, "name": "GND"}}],
        "schematic_link": {"sheet": [SHEET], "units": [Uuid::from_u128(id.as_u128() + 0x1000)]}
    })
}

/// A 60 x 40 mm board of four copper layers with a panel: two parts of the
/// room `dcdc` left of it, and a free track, a locked one, a via and a pour
/// below them.
fn board() -> PcbBoard {
    let layer = |id: u8, name: &str| json!({"id": id, "name": name, "layer_type": "signal"});
    let at = |x: f64, y: f64| json!({"x": x, "y": y});
    let track = |id: Uuid, y: f64, locked: bool| {
        json!({"uuid": id, "start": at(2.0, y), "end": at(12.0, y), "width": 0.25,
               "layer": "TopCopper", "net": 1, "locked": locked})
    };
    let mut board: PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "thickness": 1.6,
        "setup": {"grid_size": 0.5},
        "outline": [at(0.0, 0.0), at(60.0, 0.0), at(60.0, 40.0), at(0.0, 40.0)],
        "layers": [layer(0, "TopCopper"), layer(1, "Inner1Copper"),
                   layer(2, "Inner2Copper"), layer(31, "BottomCopper")],
        "nets": [{"number": 1, "name": "GND"}],
        "footprints": [part(PART, PAD, "R1", 10.0), part(SECOND_PART, SECOND_PAD, "R2", 14.0)],
        "segments": [track(TRACK, 20.0, false), track(LOCKED_TRACK, 22.0, true)],
        "vias": [{"uuid": VIA, "position": at(20.0, 21.0), "diameter": 0.6,
                  "drill": 0.3, "layers": ["TopCopper", "BottomCopper"], "net": 1}],
        "zones": [{"uuid": POUR, "net": 1, "net_name": "GND", "layer": "TopCopper",
                   "fill_type": "pour", "thermal_relief": false,
                   "outline": [at(2.0, 25.0), at(12.0, 25.0), at(12.0, 35.0), at(2.0, 35.0)]}]
    }))
    .expect("the fixture board");
    let outline = RoomOutline::rect_between(Point::new(30.0, 5.0), Point::new(55.0, 30.0));
    let mut room = Room::drawn(Uuid::from_u128(0x401), "dcdc".into(), "#336699", outline);
    room.source = Some(RoomSource {
        sheet: InstancePath::from_chain(vec![SHEET]),
        channel: None,
    });
    board.rooms.push(room);
    board.options.panel = Some(BoardPanel::default());
    board
}

fn app_with_board(dir: &Path) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board());
    (app, path)
}

fn run(app: &mut Signex, path: &Path, command: &str, operands: &[String]) -> CommandOutcome {
    let id = AppCommandId::new(command).expect("a catalog id");
    let document = format!("document={}", path.display());
    let mut texts = vec![document.as_str()];
    texts.extend(operands.iter().map(String::as_str));
    let args = CommandArgs::parse_operands(&id, &texts).expect("operands parse");
    app.run_operands(&id, &args).0
}

/// The number of steps to undo and the name of the last one.
fn last_step(app: &Signex, path: &Path) -> (usize, Option<String>) {
    let engine = app.document_state.board_engine(path).expect("the board");
    (engine.undo_len(), engine.undo_label().map(str::to_owned))
}

type Case = (&'static str, Vec<String>, &'static str);

/// `ids` naming `id`, then `rest`.
fn on(id: Uuid, rest: &[&str]) -> Vec<String> {
    let mut operands = vec![format!("ids={id}")];
    operands.extend(texts(rest));
    operands
}

fn texts(operands: &[&str]) -> Vec<String> {
    operands.iter().map(|text| (*text).to_string()).collect()
}

fn board_cases() -> Vec<Case> {
    let stack = LayerStack::derived(&board().layers, 1.6);
    let stack = serde_json::to_string(&stack).expect("a stack as JSON");
    vec![
        ("arrange_in_room", texts(&["room=dcdc"]), "Arrange in room"),
        ("auto_place", texts(&["rooms=dcdc"]), "Auto place in rooms"),
        (
            "set_board_room",
            texts(&["room=dcdc", "start=32,-5", "end=57,-30"]),
            "Move room",
        ),
        (
            "set_board_room",
            texts(&["room=dcdc", "locked=true"]),
            "Edit room",
        ),
        ("remove_board_panel", Vec::new(), "Panel"),
        (
            "set_board_panel",
            texts(&["field=columns", "value=3"]),
            "Panel",
        ),
        (
            "set_layer_stack",
            vec![format!("stack={stack}")],
            "Layer Stack",
        ),
        ("set_teardrop_rule", texts(&["pads=false"]), "Teardrop rule"),
        (
            "set_length_group",
            texts(&["name=DDR", "skew=0.1"]),
            "Length Matching",
        ),
        (
            "set_mechanical_pair",
            texts(&["layer=1", "partner=2"]),
            "Board options",
        ),
    ]
}

fn item_cases() -> Vec<Case> {
    let via_sizes = "sizes=top=0.6;middle=0.4;bottom=0.6";
    let pad_sizes = "sizes=top=2x2;middle=1x1;bottom=2x2";
    vec![
        ("lock_board_items", on(TRACK, &[]), "Lock"),
        ("unlock_board_items", on(LOCKED_TRACK, &[]), "Lock"),
        (
            "set_via_span",
            on(VIA, &["layers=TopCopper,Inner2Copper"]),
            "Name",
        ),
        ("set_layer_sizes", on(VIA, &[via_sizes]), "Via Stack"),
        ("set_layer_sizes", on(PAD, &[pad_sizes]), "Pad Stack"),
        ("set_pad_shape", on(PAD, &["shape=rect"]), "Shape"),
        (
            "set_pad_teardrop",
            on(PAD, &["teardrop=off"]),
            "Pad teardrop",
        ),
        (
            "set_pad_thermal_relief",
            on(PAD, &["air_gap=1"]),
            "Thermal Relief",
        ),
        (
            "set_pour_thermal_relief",
            on(POUR, &["on=true"]),
            "Thermal Relief",
        ),
        (
            "set_footprint_rotation",
            on(PART, &["degrees=90"]),
            "Rotation",
        ),
        ("set_footprint_side", on(PART, &["side=bottom"]), "Layer"),
    ]
}

#[test]
fn each_labelled_board_command_is_one_undo_step_under_its_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    for (command, operands, label) in board_cases().into_iter().chain(item_cases()) {
        let (mut app, path) = app_with_board(dir.path());
        let (steps, _) = last_step(&app, &path);
        let outcome = run(&mut app, &path, command, &operands);
        assert!(
            matches!(outcome, CommandOutcome::Answered(_)),
            "{command} {operands:?}: {outcome:?}"
        );
        assert_eq!(
            last_step(&app, &path),
            (steps + 1, Some(label.to_string())),
            "{command} {operands:?}"
        );
    }
}

/// The plan does not ask for the lease, so a held board refuses at the run.
#[test]
fn a_run_refused_by_a_lease_is_said_in_the_words_of_its_command() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_board(dir.path());
    let (host, book) = holder_host();
    app.install_extensions(host);
    hold(&book, &path);
    let before = last_step(&app, &path);
    let held = format!("Not changed: board.snxpcb cannot be edited now. {HELD_REASON}");

    for (command, operands, expected) in [
        (
            "arrange_in_room",
            texts(&["room=dcdc"]),
            format!("Room not changed: {held}"),
        ),
        (
            "set_footprint_rotation",
            on(PART, &["degrees=90"]),
            format!("Footprint not changed: {held}"),
        ),
        (
            "set_length_group",
            texts(&["name=DDR", "skew=0.1"]),
            held.clone(),
        ),
        (
            "set_mechanical_pair",
            texts(&["layer=1", "partner=2"]),
            held.clone(),
        ),
        ("lock_board_items", on(TRACK, &[]), held),
    ] {
        let outcome = run(&mut app, &path, command, &operands);
        let CommandOutcome::Disabled { reason } = outcome else {
            panic!("{command} was not refused: {outcome:?}");
        };
        assert_eq!(reason.render_en_us(), expected, "{command}");
    }
    assert_eq!(last_step(&app, &path), before, "nothing ran");
}

/// The length groups and the layer pairs name an operand they cannot read
/// first, then the read-only board, then what the board refuses.
#[test]
fn a_read_only_board_refuses_group_and_pair_edits_after_their_operands() {
    const READ_ONLY: &str = "This board opened read-only (a newer format), so it cannot be edited.";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let path = dir.path().join("board.snxpcb");
    let mut newer = board();
    newer.unknown.newer_minor_source = Some("snxpcb/1.999".into());
    app.open_pcb_tab(path.clone(), "board".into(), newer);

    for (command, operands, expected) in [
        (
            "set_length_group",
            texts(&["name=DDR", "topology=ring"]),
            "`topology` is star, chain, fly_by or t, not `ring`",
        ),
        ("set_length_group", texts(&["name=DDR"]), READ_ONLY),
        ("remove_length_group", texts(&["name=DDR"]), READ_ONLY),
        (
            "set_mechanical_pair",
            texts(&["layer=1", "partner=TopCopper"]),
            "`partner` is a mechanical layer, 1 to 32 or Mechanical1 to Mechanical32, not `TopCopper`",
        ),
        (
            "set_mechanical_pair",
            texts(&["layer=4", "partner=4"]),
            READ_ONLY,
        ),
    ] {
        let outcome = run(&mut app, &path, command, &operands);
        let CommandOutcome::Disabled { reason } = outcome else {
            panic!("{command} was not refused: {outcome:?}");
        };
        assert_eq!(reason.render_en_us(), expected, "{command} {operands:?}");
    }
}
