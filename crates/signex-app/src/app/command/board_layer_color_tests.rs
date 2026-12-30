//! `set_layer_color` and `reset_layer_colors` from their operands (#2326):
//! board data, one undo step each, the refusals in their order, and the
//! canvas and the layer chip that follow.

use std::path::{Path, PathBuf};

use signex_i18n::RenderTranslatable;
use signex_types::pcb::PcbBoard;
use signex_types::pcb_layer::{CopperLayer, PcbLayer};
use signex_types::theme::Color;
use uuid::Uuid;

use super::{CommandArgs, CommandOutcome, OperandError};
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::state::WindowKind;
use crate::app::{EditMsg, LayerTabMenuMsg, Message, PcbMsg, PcbViewMsg, Signex};
use crate::diagnostics::{entries_since, newest_entry_id};
use crate::dock::{DockMessage, PanelPosition};
use crate::keymap::AppCommandId;
use crate::panels::{PanelKind, PanelMsg};

const TOP: PcbLayer = PcbLayer::Copper(CopperLayer::Top);
const GREEN: Color = Color::new(0, 255, 0, 0xFF);
const MAGENTA: Color = Color::new(255, 0, 255, 0xFF);
const SET_GREEN: [&str; 2] = ["layer=TopCopper", "color=#00ff00"];
const NONE: [&str; 0] = [];

/// Two copper layers; `coloured` gives Top a colour of its own.
fn board(coloured: bool) -> PcbBoard {
    let mut board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": Uuid::from_u128(0xc0),
        "layers": [
            {"id": 0, "name": "TopCopper", "layer_type": "signal"},
            {"id": 31, "name": "BottomCopper", "layer_type": "signal"},
        ],
    }))
    .expect("a board");
    if coloured {
        board.options.set_layer_color(TOP, Some(MAGENTA));
    }
    board
}

fn open(dir: &Path, board: PcbBoard) -> (Signex, PathBuf) {
    let mut app = app_workspace(&dir.to_string_lossy(), &[]);
    app.ui_state.first_run_tour_open = false;
    let path = dir.join("board.snxpcb");
    app.open_pcb_tab(path.clone(), "board".into(), board);
    (app, path)
}

/// Run `name` with `operands` as given.
fn run(app: &mut Signex, name: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(name).expect("a command id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    app.run_operands(&command, &args).0
}

/// [`run`] on the document at `path`.
fn run_on(app: &mut Signex, path: &Path, name: &str, operands: &[&str]) -> CommandOutcome {
    let document = format!("document={}", path.display());
    let mut all = operands.to_vec();
    all.push(&document);
    run(app, name, &all)
}

fn refusal(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn top_colour(app: &Signex, path: &Path) -> Option<Color> {
    let board = app.document_state.pcb_board(path).expect("the board");
    board.options.layer_color(TOP)
}

/// The revision and the label of the next undo.
fn history(app: &Signex, path: &Path) -> (u64, Option<String>) {
    let engine = app.document_state.board_engine(path).expect("the board");
    (engine.revision(), engine.undo_label().map(str::to_string))
}

fn undo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Undo));
}

#[test]
fn a_colour_command_is_one_undo_step_named_board_options() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open(dir.path(), board(true));

    let set = run_on(&mut app, &path, "set_layer_color", &SET_GREEN);
    assert_eq!(set, CommandOutcome::Ran);
    assert_eq!(top_colour(&app, &path), Some(GREEN));
    assert_eq!(history(&app, &path).1.as_deref(), Some("Board options"));
    assert!(app.document_state.is_document_dirty(&path));

    let reset = run_on(&mut app, &path, "reset_layer_colors", &[]);
    assert_eq!(reset, CommandOutcome::Ran);
    assert_eq!(top_colour(&app, &path), None);
    assert_eq!(history(&app, &path).1.as_deref(), Some("Board options"));

    undo(&mut app);
    assert_eq!(top_colour(&app, &path), Some(GREEN), "the reset alone");
    undo(&mut app);
    assert_eq!(top_colour(&app, &path), Some(MAGENTA), "the colour before");
}

#[test]
fn a_colour_command_with_nothing_to_change_runs_and_makes_no_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let green = "color=#00ff00";
    for (coloured, name, operands) in [
        (false, "reset_layer_colors", vec![]),
        (false, "set_layer_color", vec!["layer=TopCopper"]),
        (true, "set_layer_color", vec!["layer=TopCopper", green]),
    ] {
        let mut board = board(false);
        if coloured {
            board.options.set_layer_color(TOP, Some(GREEN));
        }
        let (mut app, path) = open(dir.path(), board);
        let before = history(&app, &path);

        let outcome = run_on(&mut app, &path, name, &operands);

        assert_eq!(outcome, CommandOutcome::Ran, "{name} {operands:?}");
        assert_eq!(history(&app, &path), before, "{name} {operands:?}");
        assert!(!app.document_state.is_document_dirty(&path), "{name}");
    }
}

/// A read-only board is refused first, then the document, then the layer.
#[test]
fn a_colour_command_refuses_in_its_order() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut newer = board(true);
    newer.unknown.newer_minor_source = Some("snxpcb/9.9".into());
    let (mut app, path) = open(dir.path(), newer);
    let read_only = "The board opens read-only, so its layer colors cannot change";
    let nowhere = ["layer=Nowhere"];
    let set = run_on(&mut app, &path, "set_layer_color", &nowhere);
    assert_eq!(refusal(&set), read_only);
    let reset = run_on(&mut app, &path, "reset_layer_colors", &[]);
    assert_eq!(refusal(&reset), read_only);

    let (mut app, path) = open(dir.path(), board(false));
    app.document_state.projects[0].data.pcb_file = Some("closed.snxpcb".into());
    let sheet = dir.path().join("sheet.snxsch");
    add_sheet_with(&mut app, &sheet, Default::default());
    let closed = dir.path().join("closed.snxpcb");
    for (name, operands) in [
        ("set_layer_color", nowhere.as_slice()),
        ("reset_layer_colors", NONE.as_slice()),
    ] {
        // Refused before the command runs: a call always names its board.
        let command = AppCommandId::new(name).expect("a command id");
        let missing = OperandError::Missing {
            command: name.to_string(),
            operand: "document".to_string(),
        };
        let parsed = CommandArgs::parse_operands(&command, operands);
        assert_eq!(parsed.err(), Some(missing), "{name}");
        assert_eq!(
            refusal(&run_on(&mut app, &sheet, name, operands)),
            "the layer strip belongs to a board, and sheet is a schematic",
            "{name}"
        );
        assert_eq!(
            refusal(&run_on(&mut app, &closed, name, operands)),
            "closed is referenced by a project but not loaded; open it first",
            "{name}"
        );
    }
    let set = run_on(&mut app, &path, "set_layer_color", &nowhere);
    assert_eq!(
        refusal(&set),
        "`Nowhere` is not a board layer: name it as the board file does, e.g. `BottomCopper`"
    );
    for layer in ["layer=TopKeepout", "layer=BottomKeepout"] {
        let set = run_on(&mut app, &path, "set_layer_color", &[layer]);
        assert_eq!(
            refusal(&set),
            "the board view cannot recolour this layer yet",
            "{layer}"
        );
    }
}

#[test]
fn a_layer_the_board_does_not_have_takes_a_colour() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open(dir.path(), board(false));
    let operands = ["layer=Inner5Copper", "color=#00ff00"];

    let outcome = run_on(&mut app, &path, "set_layer_color", &operands);

    assert_eq!(outcome, CommandOutcome::Ran);
    let board = app.document_state.pcb_board(&path).expect("the board");
    let inner = signex_types::format::parse_pcb_layer("Inner5Copper").expect("a layer");
    assert_eq!(board.options.layer_color(inner), Some(GREEN));
}

/// The board in view: its canvas and the chip of the Layers panel.
#[test]
fn the_canvas_and_the_chip_follow_a_colour_command() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open(dir.path(), board(false));
    app.refresh_panel_ctx();
    let chip = |app: &Signex| app.document_view.panel_ctx.pcb_layers.colour(TOP);
    let drawn = |app: &Signex| {
        let canvas = &app.interaction_state.pcb_canvas;
        let snapshot = canvas.active_renderer_snapshot().expect("a drawn board");
        snapshot.paint.colour(TOP)
    };
    let palette = chip(&app);
    assert_eq!(drawn(&app), None);

    let set = run_on(&mut app, &path, "set_layer_color", &SET_GREEN);
    assert_eq!(set, CommandOutcome::Ran);
    assert_eq!(drawn(&app), Some([0, 255, 0]));
    assert_eq!(chip(&app), iced::Color::from_rgb8(0, 255, 0));

    let reset = run_on(&mut app, &path, "reset_layer_colors", &[]);
    assert_eq!(reset, CommandOutcome::Ran);
    assert_eq!(drawn(&app), None);
    assert_eq!(chip(&app), palette);
}

/// A board in a window of its own, with a sheet in the main window.
#[test]
fn an_undocked_boards_canvas_and_chip_follow_a_colour_command() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = open(dir.path(), board(false));
    let dock = &mut app.document_view.dock;
    dock.add_panel(PanelPosition::Right, PanelKind::Layers);
    let window = iced::window::Id::unique();
    let shown = WindowKind::UndockedTab {
        path: path.clone(),
        title: "board".into(),
    };
    app.ui_state.windows.insert(window, shown);
    let slot = crate::canvas::CanvasSlot::new();
    app.interaction_state.canvases.insert(window, slot);
    let canvas = app.new_pcb_canvas_for(&path).expect("a board canvas");
    app.interaction_state.pcb_canvases.insert(window, canvas);
    let sheet = dir.path().join("sheet.snxsch");
    add_sheet_with(&mut app, &sheet, Default::default());
    app.refresh_window_panel_ctxs(None);
    let chip = |app: &Signex| app.panel_ctx_for(window).pcb_layers.colour(TOP);
    let drawn = |app: &Signex| {
        let canvas = &app.interaction_state.pcb_canvases[&window];
        let snapshot = canvas.active_renderer_snapshot().expect("a drawn board");
        snapshot.paint.colour(TOP)
    };
    let palette = chip(&app);

    let set = run_on(&mut app, &path, "set_layer_color", &SET_GREEN);
    assert_eq!(set, CommandOutcome::Ran);
    assert_eq!(drawn(&app), Some([0, 255, 0]));
    assert_eq!(chip(&app), iced::Color::from_rgb8(0, 255, 0));

    let reset = run_on(&mut app, &path, "reset_layer_colors", &[]);
    assert_eq!(reset, CommandOutcome::Ran);
    assert_eq!(drawn(&app), None);
    assert_eq!(chip(&app), palette);
}

/// Another program holds the board: the command is refused with the reason,
/// Messages says it too, and the board stays as it was.
#[test]
fn a_colour_command_on_a_held_board_is_refused_with_the_reason() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let (host, book) = holder_host();
    let (app, path) = open(dir.path(), board(true));
    let mut app = app.with_extensions(host);
    hold(&book, &path);
    for (name, operands) in [
        ("set_layer_color", SET_GREEN.as_slice()),
        ("reset_layer_colors", NONE.as_slice()),
    ] {
        let mark = newest_entry_id();

        let outcome = run_on(&mut app, &path, name, operands);

        let is_said = |message: &str| {
            message.starts_with("Board option not changed:") && message.contains(HELD_REASON)
        };
        let reason = refusal(&outcome);
        assert!(is_said(&reason), "{name}: {reason}");
        let said = entries_since(mark).entries;
        assert!(
            said.iter().any(|line| is_said(&line.message)),
            "{name}: {said:?}"
        );
        assert_eq!(top_colour(&app, &path), Some(MAGENTA), "{name}");
    }
}

/// The Layers panel, the layer tab menu and the command make one edit.
#[test]
fn the_panel_the_layer_tab_and_the_command_leave_the_same_board() {
    let set = PcbViewMsg::LayerColourSet {
        layer: TOP,
        colour: Some([0, 255, 0]),
    };
    let panel = |app: &mut Signex, event: PcbViewMsg| {
        let _ = app.update(Message::Dock(DockMessage::Panel(PanelMsg::PcbLayers(
            event,
        ))));
    };
    let tab = |app: &mut Signex, event: PcbViewMsg| {
        let opened = LayerTabMenuMsg::Opened {
            window: None,
            layer: TOP,
        };
        let _ = app.update(Message::Pcb(PcbMsg::LayerTabMenu(opened)));
        let picked = LayerTabMenuMsg::Picked(event);
        let _ = app.update(Message::Pcb(PcbMsg::LayerTabMenu(picked)));
    };
    for (name, operands, event) in [
        ("set_layer_color", SET_GREEN.as_slice(), set),
        (
            "reset_layer_colors",
            NONE.as_slice(),
            PcbViewMsg::LayerColoursReset,
        ),
    ] {
        let after = |edit: &dyn Fn(&mut Signex, &Path)| {
            let dir = tempfile::tempdir().expect("tempdir");
            let (mut app, path) = open(dir.path(), board(true));
            edit(&mut app, &path);
            let board = app.document_state.pcb_board(&path).expect("the board");
            (board.options.clone(), history(&app, &path))
        };
        let commanded = after(&|app, path| {
            assert_eq!(run_on(app, path, name, operands), CommandOutcome::Ran);
        });
        assert!(commanded.0 != board(true).options, "{name} changed it");
        assert!(after(&|app, _| panel(app, event)) == commanded, "{name}");
        assert!(after(&|app, _| tab(app, event)) == commanded, "{name}");
    }
}
