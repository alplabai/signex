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
use crate::app::state::reads::SheetReads;
use crate::app::state::{CaseFold, EditSheets};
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
    planned_for(app, ADD, args)
}

/// What the core plans for `command` with `args` as they are.
fn planned_for(
    app: &Signex,
    command: &str,
    args: &CommandArgs,
) -> Result<CommandPlan, PlanRefusal> {
    let (_, handler) = (CORE_COMMANDS.iter())
        .find(|(id, _)| *id == command)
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

/// The name of a copied variant is a word of the window's language.
#[test]
fn the_window_names_the_copy_of_a_variant() {
    const COPY: &str = "project_duplicate_variant";
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = app_workspace(&dir.path().to_string_lossy(), &[]);
    let project = &mut app.document_state.projects[0];
    project.data.variant_definitions = vec!["Lite".to_string()];
    let document = format!("document={}", project.path.display());

    let (command, args) = parsed(COPY, &[&document, "name=lite"]);
    let filled = with_window_values(&app, &command, &args);
    assert_eq!(filled.operand("value").cloned(), text("Lite copy"));

    // The project has no sheet, so the read the command asks for is empty.
    let sheets = EditSheets {
        project: app.document_state.projects[0].id,
        sheets: Ok(SheetReads::new(CaseFold::default())),
    };
    app.document_state.give_edit_sheets(Some(sheets));
    let (_, args) = parsed(COPY, &[&document, "name=Base"]);
    let reason = match planned_for(&app, COPY, &args) {
        Err(PlanRefusal::Named(reason)) => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    };
    app.document_state.give_edit_sheets(None);
    assert!(reason.contains("no free name for the copy"), "{reason}");

    let (command, args) = parsed(COPY, &[&document, "name=Lite", "value=Two"]);
    let filled = with_window_values(&app, &command, &args);
    assert_eq!(*filled, args);
}

const USB_P: Uuid = Uuid::from_u128(0x111);
const USB_N: Uuid = Uuid::from_u128(0x112);
const CLK_P: Uuid = Uuid::from_u128(0x113);
const NO_NET: Uuid = Uuid::from_u128(0x114);

/// A board in view with those tracks, all selected with the last first, and
/// its `document=`.
fn app_with_selected_tracks(dir: &Path) -> (Signex, String) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    let path = dir.join("board.snxpcb");
    let track = |id: Uuid, y: f64, length: f64, net: u32| {
        serde_json::json!({
            "uuid": id, "start": {"x": 0.0, "y": y}, "end": {"x": length, "y": y},
            "width": 0.25, "layer": "TopCopper", "net": net
        })
    };
    let board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0x3a12),
        "setup": {"grid_size": 0.5, "trace_width": 0.25, "clearance": 0.2},
        "nets": [
            {"number": 1, "name": "USB_P"},
            {"number": 2, "name": "USB_N"},
            {"number": 3, "name": "CLK_P"},
        ],
        "segments": [
            track(NO_NET, 0.0, 5.0, 0),
            track(USB_P, 10.0, 20.0, 1),
            track(USB_N, 20.0, 15.0, 2),
            track(CLK_P, 40.0, 10.0, 3),
        ],
    }))
    .expect("a board");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    let tracks = [CLK_P, USB_N, USB_P, NO_NET].map(pcb_geom::ItemRef::Track);
    app.with_pcb_selection(|state, board| state.select_items(board, &tracks))
        .expect("a board in view");
    (app, format!("document={}", path.display()))
}

#[test]
fn a_tuning_that_names_no_net_takes_the_selected_tracks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (app, document) = app_with_selected_tracks(dir.path());
    for (name, tracks) in [
        ("tune_net_length", vec![USB_P, USB_N, CLK_P]),
        ("tune_diff_pair", vec![USB_P]),
    ] {
        let (command, args) = parsed(name, &[&document, "net= "]);
        let filled = with_window_values(&app, &command, &args);
        let expected = OperandValue::Targets(tracks);
        assert_eq!(filled.operand("ids"), Some(&expected), "{name}");

        let clock = format!("ids={CLK_P}");
        for given in ["net=USB_P", clock.as_str()] {
            let (command, args) = parsed(name, &[&document, given]);
            let filled = with_window_values(&app, &command, &args);
            assert!(matches!(filled, Cow::Borrowed(_)), "{name} {given}");
        }
    }
}

/// The pair width takes every selected track, so a track of no pair refuses
/// it; the core itself reads no selection.
#[test]
fn a_pair_width_that_names_no_net_takes_every_selected_track() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (app, document) = app_with_selected_tracks(dir.path());
    let name = "set_diff_pair_width";
    let (command, args) = parsed(name, &[&document, "net= ", "width=0.2"]);
    let filled = with_window_values(&app, &command, &args);
    let all = OperandValue::Targets(vec![NO_NET, USB_P, USB_N, CLK_P]);
    assert_eq!(filled.operand("ids"), Some(&all));

    let Err(PlanRefusal::Text(reason)) = planned_for(&app, name, &args) else {
        panic!("planned without a net");
    };
    assert_eq!(
        reason,
        "name a net of the pair with `net`, or select its tracks"
    );

    let ids = format!("ids={USB_P}");
    for given in ["net=USB_P", ids.as_str()] {
        let (command, args) = parsed(name, &[&document, given, "width=0.2"]);
        let filled = with_window_values(&app, &command, &args);
        assert!(matches!(filled, Cow::Borrowed(_)), "{given}");
        let plan = planned_for(&app, name, &args);
        assert!(matches!(plan, Ok(CommandPlan::Board(_))), "{given}");
    }
}

/// The core reads no selection, and each new track's id is the call's.
#[test]
fn the_core_tunes_only_what_the_call_names_with_ids_from_the_call() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (app, document) = app_with_selected_tracks(dir.path());
    let ids = format!("ids={USB_P},{USB_N}");
    for name in ["tune_net_length", "tune_diff_pair"] {
        let (_, args) = parsed(name, &[&document]);
        let Err(PlanRefusal::Text(reason)) = planned_for(&app, name, &args) else {
            panic!("{name}: planned without a net");
        };
        assert!(reason.starts_with("name a net "), "{reason}");

        let (_, args) = parsed(name, &[&document, &ids]);
        let Ok(CommandPlan::Board(plan)) = planned_for(&app, name, &args) else {
            panic!("{name}: not planned");
        };
        let expected = SequentialIds::default().next_id().to_string();
        let commands = format!("{:?}", plan.commands);
        assert!(commands.contains(&expected), "{commands}");
    }
}
