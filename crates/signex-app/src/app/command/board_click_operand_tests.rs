//! #4418 — the edits of the board's click tools from their operands: each is
//! one undo step on the board it names, whatever board is in view, answers
//! with its typed reply, and refuses in words where a click does nothing.
//! That a click makes the same object is `handlers/pcb_tool/`
//! `click_command_tests.rs`.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_i18n::RenderTranslatable;
use signex_types::pcb::{PcbBoard, Point};
use signex_types::pcb_dimension_style::DimensionDefaults;
use uuid::Uuid;

use super::document_operands::named;
use super::operands::OperandError;
use super::{CommandArgs, CommandOutcome};
use crate::app::Signex;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::commands::CORE_COMMANDS;
use crate::keymap::AppCommandId;

pub(in crate::app) mod board_edit_bar_tests;

const TRACK: Uuid = Uuid::from_u128(0x10);
const LEVEL: Uuid = Uuid::from_u128(0x11);
const CIRCLE: Uuid = Uuid::from_u128(0x12);
const POUR: Uuid = Uuid::from_u128(0x14);
const LOCKED_POUR: Uuid = Uuid::from_u128(0x15);

/// Two copper layers; a net-3 track along y = 0 and a free one level with
/// it; a drawn circle; a pour over (50, 50)..(60, 60) and a locked one over
/// (70, 50)..(80, 60). The origin is the model's zero, so a typed point is
/// the board's with its Y turned over.
fn board() -> PcbBoard {
    let at = |x: f64, y: f64| json!({"x": x, "y": y});
    let pour = |id: Uuid, x: f64, locked: bool| {
        json!({"uuid": id, "net": 3, "net_name": "GND", "layer": "TopCopper",
               "fill_type": "pour", "thermal_relief": false, "locked": locked,
               "outline": [at(x, 50.0), at(x + 10.0, 50.0), at(x + 10.0, 60.0), at(x, 60.0)]})
    };
    let track = |id: Uuid, y: f64, net: u32| {
        json!({"uuid": id, "start": at(0.0, y), "end": at(10.0, y),
               "width": 0.5, "layer": "TopCopper", "net": net})
    };
    serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 1.0, "trace_width": 0.3, "clearance": 0.2},
        "nets": [{"number": 3, "name": "GND"}, {"number": 4, "name": "VCC"}],
        "segments": [track(TRACK, 0.0, 3), track(LEVEL, 30.0, 0)],
        "graphics": [{"uuid": CIRCLE, "graphic_type": "circle", "layer": "TopSilkscreen",
                      "width": 0.2, "start": null, "end": at(25.0, 20.0),
                      "center": at(20.0, 20.0), "radius": 5.0}],
        "zones": [pour(POUR, 50.0, false), pour(LOCKED_POUR, 70.0, true)]
    }))
    .expect("the fixture board")
}

/// `board` open in a project that names it, another board in view.
fn open(dir: &Path, board: PcbBoard) -> (Signex, PathBuf, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".into());
    let (path, other) = (dir.join("board.snxpcb"), dir.join("other.snxpcb"));
    app.open_pcb_tab(path.clone(), "board".into(), board);
    let second = PcbBoard {
        uuid: Uuid::from_u128(2),
        ..self::board()
    };
    app.open_pcb_tab(other.clone(), "other".into(), second);
    assert_eq!(app.active_tab_path().as_deref(), Some(other.as_path()));
    (app, path, other)
}

fn run(app: &mut Signex, path: &Path, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let document = format!("document={}", path.display());
    let mut texts = vec![document.as_str()];
    texts.extend(operands);
    let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

/// The answer of `id`, once it matches the schema `describe` serves for it.
fn answered(app: &mut Signex, path: &Path, id: &str, operands: &[&str]) -> Value {
    let answer = match run(app, path, id, operands) {
        CommandOutcome::Answered(answer) => answer,
        other => panic!("{id} {operands:?}: not answered: {other:?}"),
    };
    let schema = signex_commands::reply::output_schema(id).expect("a reply type");
    if let Err(why) = super::queries::schema_check::matches(&schema, &answer) {
        panic!("{id}: the answer is off its schema: {why}\n{answer}");
    }
    answer
}

fn refused(app: &mut Signex, path: &Path, id: &str, operands: &[&str]) -> String {
    match run(app, path, id, operands) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("{id} {operands:?}: not refused: {other:?}"),
    }
}

fn live(app: &Signex, path: &Path) -> String {
    serde_json::to_string(board_at(app, path)).expect("a board as JSON")
}

fn board_at<'a>(app: &'a Signex, path: &Path) -> &'a PcbBoard {
    app.document_state.pcb_board(path).expect("board")
}

/// The number of steps to undo and the name of the last one.
fn last_step(app: &Signex, path: &Path) -> (usize, Option<String>) {
    let engine = app.document_state.board_engine(path).expect("the board");
    (engine.undo_len(), engine.undo_label().map(str::to_owned))
}

/// Each command with operands it accepts, and the name of its undo step.
const EDITS: [(&str, &[&str], &str); 6] = [
    ("move_board_origin", &["at=12,-8"], "Board options"),
    ("add_board_pad", &["at=4,-3", "layer=TopCopper"], "Pad"),
    (
        "add_board_string",
        &["at=4,-3", "layer=TopSilkscreen", "text=REV A"],
        "String",
    ),
    (
        "add_board_arc",
        &["layer=TopCopper", "start=0,0", "through=3,-2", "end=6,0"],
        "Arc",
    ),
    (
        "slice_board_pours",
        &["layer=TopCopper", "start=53,-45", "end=53,-65"],
        "Slice Pour",
    ),
    (
        "add_board_dimension",
        &[
            "kind=aligned",
            "layer=TopCopper",
            "start=1,-3",
            "end=6,-3",
            "at=6,-5",
        ],
        "Aligned Dimension",
    ),
];

#[test]
fn each_edit_is_one_undo_step_on_the_named_board_and_not_on_the_one_in_view() {
    for (id, operands, label) in EDITS {
        let dir = tempfile::tempdir().expect("tempdir");
        let (mut app, path, other) = open(dir.path(), board());
        let (before, in_view) = (live(&app, &path), live(&app, &other));
        let (steps, _) = last_step(&app, &path);

        let answer = answered(&mut app, &path, id, operands);

        assert_eq!(answer["document"], path.display().to_string(), "{id}");
        assert_ne!(live(&app, &path), before, "{id} edited the board");
        assert_eq!(live(&app, &other), in_view, "{id}: the board in view");
        assert_eq!(
            last_step(&app, &path),
            (steps + 1, Some(label.to_string())),
            "{id}"
        );
        let undone = run(&mut app, &path, "undo", &[]);
        assert!(
            !matches!(undone, CommandOutcome::Disabled { .. }),
            "{undone:?}"
        );
        assert_eq!(live(&app, &path), before, "{id}: undone exactly");
    }
}

/// `document` is required, by the catalog and by the core handler: with a
/// board in view, a call that names none is refused and not run on that one.
#[test]
fn an_edit_that_names_no_board_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (app, path, _) = open(dir.path(), board());
    let document = format!("document={}", path.display());
    for (id, operands, _) in EDITS {
        let command = AppCommandId::new(id).expect("a catalog id");
        assert_eq!(
            CommandArgs::parse_operands(&command, operands).err(),
            Some(OperandError::Missing {
                command: id.to_string(),
                operand: "document".to_string(),
            }),
            "{id}"
        );

        let mut texts = vec![document.as_str()];
        texts.extend(operands);
        let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
        let mut unnamed = args.operands.values.clone();
        unnamed.remove("document");
        let (_, handler) = (CORE_COMMANDS.iter())
            .find(|(name, _)| *name == id)
            .expect("a command of the core");
        let plan = handler(
            &app.document_state,
            &app.call_context(named(&app, &args)),
            &unnamed,
        );
        let refusal = format!("{:?}", plan.expect_err("no board is named"));
        assert!(
            refusal.contains("needs the operand `document`"),
            "{id}: {refusal}"
        );
    }
}

#[test]
fn a_read_only_board_takes_none_of_the_edits() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut newer = board();
    newer.unknown.newer_minor_source = Some("snxpcb/9.9".into());
    let (mut app, path, _) = open(dir.path(), newer);
    let before = live(&app, &path);
    for (id, operands, _) in EDITS {
        assert_eq!(
            refused(&mut app, &path, id, operands),
            "This board opened read-only (a newer format), so it cannot be edited.",
            "{id}"
        );
    }
    assert_eq!(live(&app, &path), before);
}

#[test]
fn a_board_another_program_holds_takes_none_of_the_edits() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, _) = open(dir.path(), board());
    let (host, book) = holder_host();
    app.install_extensions(host);
    hold(&book, &path);
    let before = live(&app, &path);
    for (id, operands, _) in EDITS {
        let reason = refused(&mut app, &path, id, operands);
        assert!(reason.contains(HELD_REASON), "{id}: {reason}");
    }
    assert_eq!(live(&app, &path), before);
}

/// `at` counts from the origin the board has, as every board point; a move to
/// where the origin is makes no undo step.
#[test]
fn the_origin_moves_from_where_it_is() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, _) = open(dir.path(), board());

    let first = answered(&mut app, &path, "move_board_origin", &["at=10,-20"]);
    let second = answered(&mut app, &path, "move_board_origin", &["at=1,2"]);
    let steps = last_step(&app, &path).0;
    let third = answered(&mut app, &path, "move_board_origin", &["at=0,0"]);

    assert_eq!(first["origin"], json!([10.0, 20.0]));
    assert_eq!(second["origin"], json!([11.0, 18.0]));
    assert_eq!(
        board_at(&app, &path).options.origin.at,
        Point::new(11.0, 18.0)
    );
    assert_eq!(second["changed"], true);
    assert_eq!(third["changed"], false);
    assert_eq!(last_step(&app, &path).0, steps, "no step for no move");
}

/// The operands a click has no counterpart for, and what the answer says.
#[test]
fn a_pad_a_string_and_an_arc_take_their_values() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, _) = open(dir.path(), board());

    let pad = [
        "at=20,-40",
        "layer=TopSilkscreen",
        "designator=A1",
        "size=2,1.6",
        "hole=1",
        "shape=rect",
        "degrees=-90",
        "net=VCC",
    ];
    let answer = answered(&mut app, &path, "add_board_pad", &pad);
    assert_eq!(
        (&answer["kind"], &answer["net"]),
        (&json!("pad"), &json!("VCC"))
    );
    let placed = &board_at(&app, &path).free.pads[0];
    assert_eq!(answer["id"], placed.uuid.to_string());
    assert_eq!(placed.number, "A1");
    assert_eq!((placed.size.x, placed.size.y), (2.0, 1.6));
    assert_eq!(placed.drill.as_ref().map(|drill| drill.diameter), Some(1.0));
    assert_eq!(placed.rotation, 270.0);

    let string = [
        "at=1,1",
        "layer=TopSilkscreen",
        "text=REV A",
        "font_size=2",
        "degrees=45",
    ];
    let answer = answered(&mut app, &path, "add_board_string", &string);
    assert_eq!(answer["net"], Value::Null);
    let placed = &board_at(&app, &path).texts[0];
    assert_eq!((placed.font_size, placed.rotation), (2.0, 45.0));
    assert_eq!(placed.text, "REV A");

    let arc = [
        "layer=TopCopper",
        "start=0,0",
        "through=3,-2",
        "end=6,0",
        "width=0.8",
        "net=",
        "end_cap=square",
    ];
    let answer = answered(&mut app, &path, "add_board_arc", &arc);
    assert_eq!(answer["net"], Value::Null, "an empty `net` is no net");
    let placed = &board_at(&app, &path).free.arcs[0];
    assert_eq!((placed.width, placed.net), (0.8, 0));
    assert_eq!(placed.end_cap.token(), "square");
}

/// Where a click does nothing, or a tool cannot be in that state, the command
/// says why and adds nothing.
#[test]
fn a_refused_edit_says_why_and_changes_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, _) = open(dir.path(), board());
    let before = live(&app, &path);
    let parallel = format!("target={TRACK},{LEVEL}");
    let not_a_circle = format!("target={TRACK}");
    let (top, pad) = ("layer=TopCopper", "add_board_pad");
    let (arc, slice, dimension) = ("add_board_arc", "slice_board_pours", "add_board_dimension");
    let cases: Vec<(&str, Vec<&str>, &str)> = vec![
        (
            pad,
            vec!["at=1,1", "layer=Top"],
            "`Top` is not a board layer",
        ),
        (
            pad,
            vec!["at=1,1", "layer=Inner1Copper"],
            "Inner1Copper is not",
        ),
        (pad, vec!["at=1,1", top, "hole=0.5"], "without a hole"),
        (pad, vec!["at=1,1", top, "net=NOPE"], "no net named `NOPE`"),
        (pad, vec!["at=1,1", top, "shape=custom"], "delta or corners"),
        (
            pad,
            vec!["at=1,1", top, "size=2,1"],
            "as wide as it is high",
        ),
        (pad, vec!["at=1,1", "layer=TopSilkscreen", "hole=4"], "hole"),
        (
            "add_board_string",
            vec!["at=1,1", "layer=TopSolderMask", "text=A"],
            "takes no string",
        ),
        (
            arc,
            vec![top, "start=0,0", "through=3,0", "end=6,0"],
            "make no arc",
        ),
        (
            arc,
            vec![
                "layer=TopSilkscreen",
                "start=0,0",
                "through=3,2",
                "end=6,0",
                "net=VCC",
            ],
            "copper layer has a net",
        ),
        (slice, vec![top, "start=1,1", "end=1,1"], "the same point"),
        (
            slice,
            vec![top, "start=1,1", "end=2,2"],
            "cuts no polygon pour",
        ),
        (
            slice,
            vec![top, "start=73,-45", "end=73,-65"],
            "only locked",
        ),
        (
            dimension,
            vec!["kind=round", top],
            "is not a dimension kind",
        ),
        (
            dimension,
            vec!["kind=aligned", top, "start=1,1", "end=1,1", "at=2,2"],
            "measure nothing",
        ),
        (
            dimension,
            vec!["kind=aligned", top, "start=1,1", "end=2,1"],
            "needs the operand `at`",
        ),
        (
            dimension,
            vec!["kind=aligned", top, "points=1,1;2,2"],
            "does not take `points`",
        ),
        (
            dimension,
            vec!["kind=radial", top, not_a_circle.as_str(), "at=1,1"],
            "is not an arc, a circle or a round pad",
        ),
        (
            dimension,
            vec!["kind=angular", top, parallel.as_str(), "at=1,1"],
            "parallel",
        ),
        (
            dimension,
            vec!["kind=baseline", top, "points=1,1"],
            "a baseline dimension needs its base",
        ),
    ];
    for (id, operands, needle) in cases {
        let reason = refused(&mut app, &path, id, &operands);
        assert!(reason.contains(needle), "{id} {operands:?}: {reason}");
    }
    assert_eq!(live(&app, &path), before);
}

/// An empty string is refused before the board is looked at.
#[test]
fn an_empty_board_string_is_refused_with_its_operand() {
    let dir = tempfile::tempdir().expect("tempdir");
    let document = format!("document={}", dir.path().join("board.snxpcb").display());
    let command = AppCommandId::new("add_board_string").expect("a catalog id");
    let operands = [document.as_str(), "at=1,1", "layer=TopSilkscreen", "text= "];
    let refused = CommandArgs::parse_operands(&command, &operands);
    let named = matches!(&refused, Err(OperandError::Invalid { operand, .. }) if operand == "text");
    assert!(named, "{refused:?}");
}

#[test]
fn a_slice_names_what_it_cut_added_and_left_locked() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, _) = open(dir.path(), board());
    let across_both = ["layer=TopCopper", "start=45,-54", "end=85,-54"];

    let answer = answered(&mut app, &path, "slice_board_pours", &across_both);

    let zones = &board_at(&app, &path).zones;
    assert_eq!(zones.len(), 3, "one new piece");
    assert_eq!(answer["cut"], json!([POUR]));
    assert_eq!(answer["added"], json!([zones[2].uuid]));
    assert_eq!(answer["locked"], json!([LOCKED_POUR]));
}

/// A leader follows only what `target` names (Hakan, 2026-12-30); a circle
/// kind follows its circle.
#[test]
fn a_dimension_says_what_it_follows() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, _) = open(dir.path(), board());
    let on_the_track = ["kind=leader", "layer=TopCopper", "points=5,0;8,4"];
    let bare = answered(&mut app, &path, "add_board_dimension", &on_the_track);
    assert_eq!(bare["follows"], json!([]));
    assert_eq!(board_at(&app, &path).free.dimensions[0].measures, None);

    let circle = format!("target={CIRCLE}");
    let radial = [
        "kind=radial",
        "layer=TopCopper",
        circle.as_str(),
        "at=20,-25",
    ];
    let radial = answered(&mut app, &path, "add_board_dimension", &radial);
    assert_eq!(radial["follows"], json!([CIRCLE]));
    assert_eq!(
        board_at(&app, &path).free.dimensions[1].measures,
        Some(CIRCLE)
    );
}

/// The look starts from the project's defaults, else the built-in ones, never
/// from the person's Preferences (Hakan, 2026-12-30).
#[test]
fn a_dimension_never_starts_from_preferences() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path, _) = open(dir.path(), board());
    let built_in = DimensionDefaults::default();
    let of_the_person = DimensionDefaults {
        precision: 5,
        ..DimensionDefaults::default()
    };
    assert_ne!(built_in, of_the_person);
    app.document_state.settings.pcb_dimension_defaults = of_the_person;
    let (_, aligned, _) = EDITS[5];

    answered(&mut app, &path, "add_board_dimension", aligned);
    let of_the_project = DimensionDefaults {
        precision: 1,
        ..DimensionDefaults::default()
    };
    app.document_state.projects[0]
        .data
        .project_defaults
        .dimension = Some(of_the_project);
    answered(&mut app, &path, "add_board_dimension", aligned);

    let placed = &board_at(&app, &path).free.dimensions;
    assert_eq!(placed[0].precision, built_in.precision);
    assert_eq!(placed[1].precision, 1);
}
