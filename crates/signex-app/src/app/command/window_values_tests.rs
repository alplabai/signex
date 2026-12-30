//! What the window adds to a command, and what the core does without it.

use std::borrow::Cow;
use std::path::Path;

use signex_i18n::RenderTranslatable;
use signex_types::object_id::{IdSource, SequentialIds};
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use uuid::Uuid;

use super::document_operands::named;
use super::window_values::with_window_values;
use super::{CommandArgs, OperandValue};
use crate::app::core::call_context::CallIds;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::commands::{CORE_COMMANDS, CommandPlan, PlanRefusal};
use crate::app::{PcbViewMsg, Signex};
use crate::keymap::AppCommandId;

const ADD: &str = "add_board_graphic";

/// A board whose active layer is the bottom copper, and its `document=`.
fn app_with_board(dir: &Path) -> (Signex, String) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    let board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0x3a11),
        "layers": [
            {"id": 0, "name": "TopCopper", "layer_type": "signal"},
            {"id": 31, "name": "BottomCopper", "layer_type": "signal"},
        ],
    }))
    .expect("a board");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    let bottom = PcbLayer::Copper(CopperLayer::Bottom);
    assert!(app.apply_pcb_view_event_at(&path, PcbViewMsg::ActiveLayerPicked(bottom)));
    (app, format!("document={}", path.display()))
}

fn parsed(name: &str, operands: &[&str]) -> (AppCommandId, CommandArgs) {
    let command = AppCommandId::new(name).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    (command, args)
}

fn text(value: &str) -> Option<OperandValue> {
    Some(OperandValue::Text(value.to_string()))
}

/// What the core plans for `add_board_graphic` with `args` as they are.
fn planned(app: &Signex, args: &CommandArgs) -> Result<CommandPlan, PlanRefusal> {
    let (_, handler) = (CORE_COMMANDS.iter())
        .find(|(id, _)| *id == ADD)
        .expect("a command of the core");
    let mut call = app.call_context(named(app, args));
    call.ids = CallIds::new(SequentialIds::default());
    handler(&app.document_state, &call, &args.operands.values)
}

#[test]
fn the_window_fills_in_what_the_caller_left_out() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (app, document) = app_with_board(dir.path());
    let frame = ["kind=text_frame", "start=1,1", "end=9,5"];
    let (command, args) = parsed(ADD, &[[document.as_str()].as_slice(), &frame].concat());
    let given = args.clone();

    let filled = with_window_values(&app, &command, &args);

    assert_eq!(filled.operand("layer").cloned(), text("BottomCopper"));
    assert_eq!(filled.operand("text").cloned(), text("Text"));
    assert_eq!(args, given, "the call stays as the caller gave it");

    let (command, wire) = parsed("place_wire", &["start=0,0", "end=5.08,5.08"]);
    let filled = with_window_values(&app, &command, &wire);
    assert!(filled.operand("corner").is_some());
    assert_eq!(wire.operand("corner"), None);
}

#[test]
fn the_window_leaves_what_the_caller_gave() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (app, document) = app_with_board(dir.path());
    let frame = ["kind=text_frame", "layer=TopFab", "text="];
    let line = ["kind=line", "layer=TopFab"];
    for (name, operands) in [(ADD, frame.as_slice()), (ADD, line.as_slice())] {
        let (command, args) = parsed(name, &[[document.as_str()].as_slice(), operands].concat());
        let filled = with_window_values(&app, &command, &args);
        assert!(matches!(filled, Cow::Borrowed(_)), "{operands:?}");
    }
    let (command, args) = parsed("place_wire", &["start=0,0", "end=5,5", "corner=any_angle"]);
    let filled = with_window_values(&app, &command, &args);
    assert_eq!(*filled, args);
    // A command that takes no value of the window.
    let (command, args) = parsed("reset_layer_colors", &[&document]);
    let filled = with_window_values(&app, &command, &args);
    assert_eq!(*filled, args);
}

/// The core knows the window's active layer and word as little as any other
/// front end's: it says what is missing.
#[test]
fn the_core_refuses_a_missing_window_value_by_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (app, document) = app_with_board(dir.path());
    let points = ["start=1,1", "end=9,5"];
    for (operands, why) in [
        (vec!["kind=line"], "a line needs the operand `layer`"),
        (
            vec!["kind=text_frame", "layer=TopFab"],
            "a text_frame needs the operand `text`",
        ),
    ] {
        let all = [[document.as_str()].as_slice(), &points, &operands].concat();
        let (_, args) = parsed(ADD, &all);
        let reason = match planned(&app, &args) {
            Err(PlanRefusal::Text(reason)) => reason,
            Err(PlanRefusal::Named(reason)) => reason.render_en_us(),
            other => panic!("not refused: {other:?}"),
        };
        assert_eq!(reason, why);
    }
}

#[test]
fn a_new_drawing_takes_its_id_from_the_call() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (app, document) = app_with_board(dir.path());
    let line = [
        document.as_str(),
        "kind=line",
        "layer=TopFab",
        "start=1,1",
        "end=9,5",
    ];
    let (_, args) = parsed(ADD, &line);

    let plan = planned(&app, &args);

    let Ok(CommandPlan::Board(plan)) = plan else {
        panic!("not planned: {plan:?}");
    };
    let expected = SequentialIds::default().next_id().to_string();
    let commands = format!("{:?}", plan.commands);
    assert!(commands.contains(&expected), "{commands}");
}
