//! Board edits from their operands (#2326): each is one step that undo takes
//! back and redo brings again exactly, and a board that is held or read-only
//! refuses it. A bar is asked after the edit is planned, so the first test
//! also shows that the refusals are not about the operands.

use super::*;

const AREA: Uuid = Uuid::from_u128(0x20);
const VIA: Uuid = Uuid::from_u128(0x21);
const STRING: Uuid = Uuid::from_u128(0x22);
const BEND: [Uuid; 2] = [Uuid::from_u128(0x30), Uuid::from_u128(0x31)];
const LOOP: [Uuid; 4] = [
    Uuid::from_u128(0x40),
    Uuid::from_u128(0x41),
    Uuid::from_u128(0x42),
    Uuid::from_u128(0x43),
];

/// Four copper layers inside an outline; a GND area round the origin and a
/// GND pour; a GND via with a track out of it and no copper on the inner
/// layers; a bent SIG route; four lines without a net that close a loop; a
/// circle, a string and the part R1.
pub(in crate::app) fn full_board() -> PcbBoard {
    let at = |x: f64, y: f64| json!({"x": x, "y": y});
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| {
        json!([at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)])
    };
    let layer = |id: u8, name: &str| json!({"id": id, "name": name, "layer_type": "signal"});
    let track = |id: Uuid, a: Value, b: Value, net: u32| json!({"uuid": id, "start": a, "end": b, "width": 0.25, "layer": "TopCopper", "net": net});
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "clearance": 0.2, "via_diameter": 0.6, "via_drill": 0.3},
        "outline": rect(-20.0, -20.0, 130.0, 80.0),
        "layers": [layer(0, "TopCopper"), layer(1, "Inner1Copper"),
                   layer(2, "Inner2Copper"), layer(31, "BottomCopper")],
        "nets": [{"number": 1, "name": "GND"}, {"number": 2, "name": "SIG"}],
        "zones": [
            {"uuid": AREA, "net": 1, "net_name": "GND", "layer": "TopCopper",
             "outline": rect(-5.0, -5.0, 5.0, 5.0), "fill_type": "solid"},
            {"uuid": POUR, "net": 1, "net_name": "GND", "layer": "TopCopper",
             "outline": rect(0.0, 50.0, 10.0, 60.0), "fill_type": "pour", "priority": 0}
        ],
        "vias": [{"uuid": VIA, "position": at(20.0, 0.0), "diameter": 1.0, "drill": 0.5,
                  "layers": ["TopCopper", "BottomCopper"], "net": 1}],
        "segments": [
            track(TRACK, at(20.0, 0.0), at(25.0, 0.0), 1),
            track(BEND[0], at(40.0, 0.0), at(45.0, 0.0), 2),
            track(BEND[1], at(45.0, 0.0), at(45.0, 5.0), 2),
            track(LOOP[0], at(100.0, 0.0), at(110.0, 0.0), 0),
            track(LOOP[1], at(110.0, 0.0), at(110.0, 8.0), 0),
            track(LOOP[2], at(110.0, 8.0), at(100.0, 8.0), 0),
            track(LOOP[3], at(100.0, 8.0), at(100.0, 0.0), 0)
        ],
        "graphics": [{"uuid": CIRCLE, "graphic_type": "circle", "layer": "TopSilkscreen",
                      "width": 0.2, "start": null, "end": at(25.0, 20.0),
                      "center": at(20.0, 20.0), "radius": 5.0}],
        "texts": [{"uuid": STRING, "text": "REV A", "position": at(30.0, 30.0),
                   "layer": "TopSilkscreen", "font_size": 1.0}],
        "footprints": [{"uuid": Uuid::from_u128(0x50), "reference": "R1",
                        "position": at(60.0, 30.0), "layer": "TopCopper",
                        "properties": [{"key": "Reference", "value": "R1",
                                        "layer": "TopSilkscreen"}]}]
    }))
    .expect("the fixture board")
}

/// One command, the texts of its operands besides `document`, and the board
/// it edits.
pub(in crate::app) struct Edit {
    pub(in crate::app) id: &'static str,
    pub(in crate::app) operands: Vec<String>,
    pub(in crate::app) board: PcbBoard,
}

pub(in crate::app) fn list(name: &str, ids: &[Uuid]) -> String {
    let ids: Vec<String> = ids.iter().map(Uuid::to_string).collect();
    format!("{name}={}", ids.join(","))
}

/// The board once `id` ran on it: what the command that takes it back needs.
pub(in crate::app) fn after(id: &str, operands: &[&str]) -> PcbBoard {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, _) = open(dir.path(), full_board());
    assert_ran(&run(&mut app, &path, id, operands), id);
    board_at(&app, &path).clone()
}

/// The edits of a drawing, a string, a part's text, a pour and the board.
fn setting_edits() -> Vec<(&'static str, Vec<String>)> {
    let set = |id: Uuid, field: &str, value: &str| {
        vec![
            list("id", &[id]),
            format!("field={field}"),
            format!("value={value}"),
        ]
    };
    let texts = |texts: &[&str]| texts.iter().map(|text| (*text).to_string()).collect();
    let pour = |setting: &str| vec![list("ids", &[POUR]), setting.to_string()];
    vec![
        (
            "add_board_graphic",
            texts(&["kind=line", "start=1,1", "end=5,1", "layer=TopSilkscreen"]),
        ),
        ("set_board_graphic", set(CIRCLE, "radius", "4")),
        ("set_board_string", set(STRING, "bold", "true")),
        (
            "set_footprint_text",
            texts(&["designator=R1", "text=designator", "field=x", "value=63"]),
        ),
        ("set_pour_corners", pour("corners=rounded")),
        ("set_pour_fill", pour("fill=hatched")),
        ("set_pour_properties", pour("priority=3")),
        ("set_board_outline", texts(&["start=0,0", "end=30,20"])),
        ("panelize_board", Vec::new()),
        (
            "place_board_room",
            texts(&["start=5,-5", "end=25,-20", "name=dcdc"]),
        ),
        (
            "layout_plan_set",
            texts(&["stage=placement", "weights=connection:3", "keep=R1"]),
        ),
    ]
}

/// The board tools that build from what is on the board.
fn tool_edits() -> Vec<(&'static str, Vec<String>)> {
    let gnd = || vec!["net=GND".to_string()];
    vec![
        (
            "stitch_vias",
            vec![list("id", &[AREA]), "pitch=2".to_string()],
        ),
        ("add_teardrops", gnd()),
        ("gloss_selected_routes", vec![list("ids", &BEND)]),
        ("remove_unused_pad_shapes", vec![list("ids", &[VIA])]),
        ("board_shape_from_selection", vec![list("ids", &LOOP)]),
        ("keepout_from_selection", vec![list("ids", &[AREA])]),
    ]
}

/// [`setting_edits`], [`tool_edits`] and the two that take a tool's edit back.
fn edits() -> Vec<Edit> {
    let mut edits: Vec<Edit> = (setting_edits().into_iter())
        .chain(tool_edits())
        .map(|(id, operands)| Edit {
            id,
            operands,
            board: full_board(),
        })
        .collect();
    edits.push(Edit {
        id: "remove_teardrops",
        operands: vec!["net=GND".to_string()],
        board: after("add_teardrops", &["net=GND"]),
    });
    let via = list("ids", &[VIA]);
    edits.push(Edit {
        id: "restore_pad_shapes",
        operands: vec![via.clone()],
        board: after("remove_unused_pad_shapes", &[&via]),
    });
    edits
}

/// [`edits`] and the click tools' [`EDITS`], for the route table
/// (`agent/tests/edit_routes/boards.rs`).
pub(in crate::app) fn every_edit() -> Vec<Edit> {
    let clicked = EDITS.into_iter().map(|(id, operands, _)| Edit {
        id,
        operands: operands.iter().map(|text| (*text).to_string()).collect(),
        board: board(),
    });
    edits().into_iter().chain(clicked).collect()
}

fn assert_ran(outcome: &CommandOutcome, what: &str) {
    assert!(
        matches!(outcome, CommandOutcome::Ran | CommandOutcome::Answered(_)),
        "{what}: {outcome:?}"
    );
}

/// `id` on `board` is one step; undo gives back the exact board before it and
/// redo the exact board after it.
fn assert_undone_and_redone(id: &str, operands: &[&str], board: PcbBoard) {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, _) = open(dir.path(), board);
    let before = live(&app, &path);
    let (steps, _) = last_step(&app, &path);

    assert_ran(&run(&mut app, &path, id, operands), id);
    let edited = live(&app, &path);
    assert_ne!(edited, before, "{id} edited the board");
    assert_eq!(last_step(&app, &path).0, steps + 1, "{id}: one step");

    assert_ran(&run(&mut app, &path, "undo", &[]), id);
    assert_eq!(live(&app, &path), before, "{id}: undone");
    assert_eq!(last_step(&app, &path).0, steps, "{id}: undone");

    assert_ran(&run(&mut app, &path, "redo", &[]), id);
    assert_eq!(live(&app, &path), edited, "{id}: redone");
    assert_eq!(last_step(&app, &path).0, steps + 1, "{id}: redone");
}

/// Every edit is refused naming `expected` on its board once `bar` stands in
/// its way, with the board and its history as they were.
fn assert_each_refused(bar: fn(&mut Signex, &Path), read_only: bool, expected: &str) {
    for edit in edits() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut board = edit.board;
        if read_only {
            board.unknown.newer_minor_source = Some("snxpcb/9.9".into());
        }
        let (mut app, path, _) = open(dir.path(), board);
        bar(&mut app, &path);
        let (before, steps) = (live(&app, &path), last_step(&app, &path));
        let operands: Vec<&str> = edit.operands.iter().map(String::as_str).collect();

        let reason = refused(&mut app, &path, edit.id, &operands);

        assert!(reason.contains(expected), "{}: {reason}", edit.id);
        assert_eq!(live(&app, &path), before, "{}", edit.id);
        assert_eq!(last_step(&app, &path), steps, "{}", edit.id);
    }
}

#[test]
fn each_board_edit_is_one_step_undone_and_redone_exactly() {
    for edit in edits() {
        let operands: Vec<&str> = edit.operands.iter().map(String::as_str).collect();
        assert_undone_and_redone(edit.id, &operands, edit.board);
    }
}

#[test]
fn each_click_tool_edit_is_redone_exactly() {
    for (id, operands, _) in EDITS {
        assert_undone_and_redone(id, operands, board());
    }
}

#[test]
fn a_read_only_board_refuses_each_board_edit() {
    assert_each_refused(|_, _| {}, true, "read-only");
}

#[test]
fn a_held_board_refuses_each_board_edit() {
    let held = |app: &mut Signex, path: &Path| {
        let (host, book) = holder_host();
        app.install_extensions(host);
        hold(&book, path);
    };
    assert_each_refused(held, false, HELD_REASON);
}
