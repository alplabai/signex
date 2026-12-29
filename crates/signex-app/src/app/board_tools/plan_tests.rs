//! #2326 slice 6 — the board Tools commands planned in the core: new items
//! take their id from the call, the answer is the tool's own report, and a
//! refusal keeps its words and its order.

use std::path::Path;

use serde_json::json;
use signex_i18n::RenderTranslatable;
use signex_types::object_id::{IdSource, SequentialIds};
use signex_types::pcb::PcbBoard;

use super::copper_tests::{
    app_with, app_with_board, board, board_of, id, live, run_operands, undo,
};
use crate::app::Signex;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::core::call_context::CallIds;
use crate::app::document_ids::DocumentTarget;
use crate::app::state::commands::{CORE_COMMANDS, CommandPlan};
use crate::keymap::AppCommandId;

fn refusal(app: &mut Signex, path: &Path, command: &str, operands: &[&str]) -> String {
    match run_operands(app, path, command, operands) {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("{command} {operands:?}: {other:?}"),
    }
}

/// The loop of net-less lines of the board, as `ids`.
fn loop_ids() -> String {
    let ids = [80, 81, 82, 83].map(|n| id(n).to_string());
    format!("ids={}", ids.join(","))
}

#[test]
fn what_a_board_tool_adds_takes_its_id_from_the_call() {
    let dir = tempfile::tempdir().unwrap();
    let (app, path) = app_with_board(dir.path());
    let document = format!("document={}", path.display());
    let lines = loop_ids();
    let expected = SequentialIds::default().next_id().to_string();
    let cases: [(&str, &[&str]); 3] = [
        (
            "stitch_vias",
            &["start=-4,-4", "end=4,4", "net=GND", "pitch=2"],
        ),
        ("add_teardrops", &["net=GND"]),
        ("keepout_from_selection", &[&lines]),
    ];
    for (name, operands) in cases {
        let command = AppCommandId::new(name).expect("a catalog id");
        let mut texts = vec![document.as_str()];
        texts.extend_from_slice(operands);
        let args = CommandArgs::parse_operands(&command, &texts).expect("operands parse");
        let target = DocumentTarget::Path(path.display().to_string());
        let mut call = app.call_context(app.resolve_document_target(&target));
        call.ids = CallIds::new(SequentialIds::default());
        let (_, handler) = (CORE_COMMANDS.iter())
            .find(|(id, _)| *id == name)
            .expect("a command of the core");

        let plan = handler(&app.document_state, &call, args.operand_values());

        let Ok(CommandPlan::Board(plan)) = plan else {
            panic!("{name} is not planned: {plan:?}");
        };
        let commands = format!("{:?}", plan.commands);
        assert!(commands.contains(&expected), "{name}: {commands}");
    }
}

/// The report's `changed` lists the items; the router's own `changed` flag
/// must not take its place, or the menu row cannot read the answer back.
#[test]
fn a_changed_zone_is_answered_by_its_id() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let zone = format!("ids={}", id(10));
    let outcome = run_operands(&mut app, &path, "keepout_from_selection", &[&zone]);
    let CommandOutcome::Answered(answer) = outcome else {
        panic!("{outcome:?}");
    };
    assert_eq!(answer, json!({ "changed": [id(10)] }));
}

#[test]
fn a_document_that_is_no_board_is_refused_in_the_tools_words() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _) = app_with_board(dir.path());
    let project = dir.path().join("ProjectA.snxprj");
    for command in ["add_teardrops", "remove_unused_pad_shapes"] {
        let why = refusal(&mut app, &project, command, &[]);
        assert!(
            why.starts_with("this acts on a board, and ") && why.ends_with(" is a project"),
            "{command}: {why}"
        );
    }
}

/// A clearance rule that cannot be read is said before a wrong operand of a
/// tool that lays copper, and does not stop one that lays none.
#[test]
fn the_clearance_rule_is_read_before_the_operands() {
    let dir = tempfile::tempdir().unwrap();
    let mut unreadable = board();
    unreadable.setup.as_mut().expect("a setup").clearance = 1e30;
    let (mut app, path) = app_with(dir.path(), unreadable);
    for command in ["stitch_vias", "add_teardrops"] {
        let why = refusal(&mut app, &path, command, &["net=NOPE"]);
        assert!(
            why.starts_with("the clearance rule cannot be read: "),
            "{command}: {why}"
        );
    }
    let why = refusal(&mut app, &path, "remove_teardrops", &["net=NOPE"]);
    assert_eq!(why, "the net NOPE is not on the board");
}

#[test]
fn stitching_refuses_an_area_it_cannot_read() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let before = live(&app, &path);
    let zone = format!("id={}", id(10));
    let no_area = "name the area with `id` (a zone) or with `start` and `end`";
    let cases: [(&[&str], &str); 4] = [
        (&[], no_area),
        (&["start=0,0"], no_area),
        (&[&zone, "start=0,0", "end=1,1"], no_area),
        (&["id=GND"], "`GND` in `id` is not a uuid"),
    ];
    for (operands, why) in cases {
        assert_eq!(refusal(&mut app, &path, "stitch_vias", operands), why);
    }
    assert_eq!(live(&app, &path), before);
}

/// The board with inner layers and one through via no copper meets on them.
fn board_with_unused_rings() -> PcbBoard {
    let layer = |id: u8, name: &str| json!({"id": id, "name": name, "layer_type": "signal"});
    let mut board = board();
    board.layers = serde_json::from_value(json!([
        layer(0, "TopCopper"),
        layer(1, "Inner1Copper"),
        layer(2, "Inner2Copper"),
        layer(31, "BottomCopper")
    ]))
    .expect("layers");
    board
}

#[test]
fn pad_shapes_come_off_and_back_as_steps_with_their_report() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with(dir.path(), board_with_unused_rings());
    let before = live(&app, &path);
    let via = format!("ids={}", id(20));
    let report = json!({
        "changed": [id(20)],
        "pad_shapes": [
            {"layer": "Inner1Copper", "vias": 1, "pads": 0},
            {"layer": "Inner2Copper", "vias": 1, "pads": 0},
        ],
    });

    let outcome = run_operands(&mut app, &path, "remove_unused_pad_shapes", &[&via]);
    assert!(
        matches!(&outcome, CommandOutcome::Answered(answer) if *answer == report),
        "{outcome:?}"
    );
    assert_eq!(board_of(&app, &path).vias[0].removed_rings.len(), 2);
    let outcome = run_operands(&mut app, &path, "restore_pad_shapes", &["nets=GND"]);
    assert!(
        matches!(&outcome, CommandOutcome::Answered(answer) if *answer == report),
        "{outcome:?}"
    );
    undo(&mut app);
    undo(&mut app);
    assert_eq!(live(&app, &path), before, "each run was one step");
}

#[test]
fn a_pad_shape_scope_the_board_lacks_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = app_with_board(dir.path());
    let track = format!("ids={}", id(30));
    let not_a_ring = format!("{} is not a via, a pad or a footprint of the board", id(30));
    let cases: [(&[&str], &str); 3] = [
        (&[&track, "nets=NOPE"], &not_a_ring),
        (
            &["nets=GND,NOPE", "kinds=all"],
            "the net NOPE is not on the board",
        ),
        (&["kinds=all"], "`kinds` is vias, pads or both, not all"),
    ];
    for command in ["remove_unused_pad_shapes", "restore_pad_shapes"] {
        for (operands, why) in cases {
            assert_eq!(refusal(&mut app, &path, command, operands), why);
        }
    }
}
