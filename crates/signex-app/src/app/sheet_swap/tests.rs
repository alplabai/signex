//! #1261 — pin and gate swap started on the schematic, through the headless
//! path an agent and the CLI take and through `Signex::update` (the Part
//! Actions row, the palette or a key on the clicked pin or the selected
//! units). Only the sheet changes; the board waits for Update PCB.

use std::path::{Path, PathBuf};

use serde_json::json;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{Point, SchematicSheet, SelectedItem, SelectedKind};
use uuid::Uuid;

use super::{SheetSwapMsg, SwapReady};
use crate::app::command::{CommandArgs, CommandOutcome, OperandValue, translator};
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::handlers::pcb_component::part_swap_tests::{
    SHEET, UNIT_A, UNIT_B, app_with_part, pad_nets, sheet, tip,
};
use crate::app::{Message, Signex};
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::test_scope::OwnLines;

fn headless(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).unwrap();
    let args = CommandArgs::parse_operands(&command, operands).expect("operands parse");
    app.run_headless_command_in_test(&command, args).0
}

fn answered(outcome: CommandOutcome) -> serde_json::Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn live(app: &Signex, path: &Path) -> SchematicSheet {
    app.document_state.engines[path].document().clone()
}

fn wire_start(app: &Signex, path: &Path, n: u128) -> Point {
    live(app, path)
        .wires
        .iter()
        .find(|w| w.uuid == Uuid::from_u128(n))
        .unwrap()
        .start
}

fn units(app: &Signex, path: &Path) -> Vec<(Uuid, u32)> {
    live(app, path)
        .symbols
        .iter()
        .map(|s| (s.uuid, s.unit))
        .collect()
}

/// The part's sheet alone, open in the main window.
fn sheet_app(dir: &Path) -> (Signex, PathBuf) {
    let (mut app, _task) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let path = dir.join(SHEET);
    add_sheet_with(&mut app, &path, sheet());
    (app, path)
}

fn select(app: &mut Signex, symbols: &[Uuid]) {
    app.interaction_state.active_canvas_mut().selected = symbols
        .iter()
        .map(|id| SelectedItem::new(*id, SelectedKind::Symbol))
        .collect();
}

fn click_pin(app: &mut Signex, path: &Path, symbol: Uuid, pin: &str) {
    select(app, &[symbol]);
    app.interaction_state.clicked_pin = Some(crate::app::state::ClickedPin {
        sheet: path.to_path_buf(),
        placement: None,
        symbol,
        pin: pin.to_string(),
    });
}

fn run(app: &mut Signex, id: &str) {
    let _ = app.update(Message::Menu(MenuMessage::command(id)));
}

#[test]
fn an_agent_swaps_two_pins_on_the_sheet_and_the_board_waits_for_update_pcb() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board, path) = app_with_part(dir.path());
    let before = live(&app, &path);
    let pads = pad_nets(&app, &board);
    let document = format!("document={}", path.display());

    let answer = answered(headless(
        &mut app,
        "swap_schematic_pins",
        &[&document, "designator=U1", "pins=1,2"],
    ));

    assert_eq!(answer["designator"], "U1");
    assert_eq!(answer["kind"], "pins");
    assert_eq!(answer["swapped"], json!(["1", "2"]));
    assert_eq!(answer["pairs"], json!([["1", "2"]]));
    assert_eq!(answer["changed"], true);
    assert_eq!(
        wire_start(&app, &path, 0x101),
        tip(&before, UNIT_A, "2"),
        "pin 1's wire is on pin 2"
    );
    assert_eq!(
        wire_start(&app, &path, 0x102),
        tip(&before, UNIT_A, "1"),
        "pin 2's wire is on pin 1"
    );
    assert_eq!(
        pad_nets(&app, &board),
        pads,
        "the board waits for Update PCB"
    );

    assert_eq!(app.step_sheet_on(&path, true), Ok(true));
    assert_eq!(live(&app, &path).wires, before.wires, "one undo step");
}

#[test]
fn an_agent_swaps_two_gates_of_the_unit_it_names() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board, path) = app_with_part(dir.path());
    let pads = pad_nets(&app, &board);
    let document = format!("document={}", path.display());
    let ids = format!("ids={UNIT_B}");

    let answer = answered(headless(
        &mut app,
        "swap_schematic_gates",
        &[&document, &ids, "units=1,2"],
    ));

    assert_eq!(answer["kind"], "gates");
    assert_eq!(answer["pairs"], json!([["1", "3"], ["2", "4"]]));
    assert_eq!(units(&app, &path), [(UNIT_A, 2), (UNIT_B, 1)]);
    assert_eq!(pad_nets(&app, &board), pads);
}

#[test]
fn a_swap_the_part_does_not_allow_or_names_no_part_is_refused_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, _board, path) = app_with_part(dir.path());
    let before = live(&app, &path);
    let document = format!("document={}", path.display());
    let ids = format!("ids={UNIT_A}");

    for (operands, says) in [
        (vec!["designator=U1", "pins=1,3"], "pin swap group"),
        (vec!["designator=U1", "units=1,1"], "gate swap group"),
        (vec!["designator=U9", "pins=1,2"], "no part U9"),
        (vec![ids.as_str(), "designator=U1", "pins=1,2"], "not both"),
        (vec!["pins=1,2"], "name the part"),
        (vec!["designator=U1", "pins=1"], "two members"),
    ] {
        let id = if operands.iter().any(|o| o.starts_with("units")) {
            "swap_schematic_gates"
        } else {
            "swap_schematic_pins"
        };
        let mut texts = vec![document.as_str()];
        texts.extend(operands.iter().copied());
        let why = refusal(headless(&mut app, id, &texts));
        assert!(why.contains(says), "{operands:?}: {why}");
    }
    assert_eq!(live(&app, &path).wires, before.wires);
    assert_eq!(units(&app, &path), [(UNIT_A, 1), (UNIT_B, 2)]);
}

#[test]
fn a_swap_named_at_a_board_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, board, _) = app_with_part(dir.path());
    let document = format!("document={}", board.display());
    let why = refusal(headless(
        &mut app,
        "swap_schematic_pins",
        &[&document, "designator=U1", "pins=1,2"],
    ));
    assert!(why.contains("acts on a sheet"), "{why}");
}

/// The Part Actions row on the clicked pin runs the operand handler and
/// leaves the sheet as the operands do.
#[test]
fn swap_pins_on_the_clicked_pin_is_its_operand_handler() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = sheet_app(dir.path());
    let before = live(&app, &path);
    click_pin(&mut app, &path, UNIT_A, "1");

    run(&mut app, "swap_schematic_pins");

    assert!(translator::ran("swap_schematic_pins"));
    assert_eq!(wire_start(&app, &path, 0x101), tip(&before, UNIT_A, "2"));
    assert_eq!(wire_start(&app, &path, 0x102), tip(&before, UNIT_A, "1"));
}

#[test]
fn swap_gates_on_the_two_selected_units_is_its_operand_handler() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = sheet_app(dir.path());
    select(&mut app, &[UNIT_A, UNIT_B]);

    run(&mut app, "swap_schematic_gates");

    assert!(translator::ran("swap_schematic_gates"));
    assert_eq!(units(&app, &path), [(UNIT_A, 2), (UNIT_B, 1)]);
}

#[test]
fn a_swap_with_nothing_to_swap_says_why_in_messages() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = sheet_app(dir.path());
    let before = live(&app, &path);
    let mark = crate::diagnostics::newest_entry_id();

    let _ = app.update(Message::from(SheetSwapMsg::PinsRequested));

    let said = crate::diagnostics::entries_since(mark).entries;
    assert!(
        said.iter()
            .any(|e| e.message.contains("did nothing") && e.message.contains("click the pin")),
        "{said:?}"
    );
    assert_eq!(live(&app, &path).wires, before.wires);
}

/// What stands in the way of a swap on the sheet.
#[derive(Clone, Copy, Debug)]
struct Bars {
    read_only: bool,
    leased: bool,
    /// A wire is being drawn on the sheet.
    drawing: bool,
    channel: bool,
}

/// The part's sheet behind `bars`, its first unit's pin 1 clicked.
fn barred(dir: &Path, bars: Bars) -> (Signex, PathBuf) {
    let (app, path) = sheet_app(dir);
    let (host, book) = holder_host();
    let mut app = app.with_extensions(host);
    if bars.read_only {
        let mut newer = live(&app, &path);
        newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
        let engine = signex_engine::Engine::new(newer).unwrap();
        app.document_state.engines.insert(path.clone(), engine);
    }
    if bars.leased {
        hold(&book, &path);
    }
    if bars.channel {
        place_as_repeat(&mut app, &path);
        app.set_shown_channel(path.clone(), Some(1));
    }
    click_pin(&mut app, &path, UNIT_A, "1");
    app.interaction_state.wire_drawing = bars.drawing;
    (app, path)
}

const READ_ONLY: &str = "is read-only";
const DRAWING: &str = "the person is drawing on this sheet";
const NOT_ALLOWED: &str = "pin swap group";
const CHANNEL: &str = "is a compiled view";

/// A swap from operands: read-only, the lease, what the person is doing, the
/// part's own rule, then the channel view. Nothing changes on any of them.
#[test]
fn a_swap_from_operands_names_its_refusals_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let all = Bars {
        read_only: true,
        leased: true,
        drawing: true,
        channel: true,
    };
    let leased = Bars {
        read_only: false,
        ..all
    };
    let drawing = Bars {
        leased: false,
        ..leased
    };
    let channel = Bars {
        drawing: false,
        ..drawing
    };
    for (bars, pins, says) in [
        (all, "pins=1,3", READ_ONLY),
        (leased, "pins=1,3", HELD_REASON),
        (drawing, "pins=1,3", DRAWING),
        (channel, "pins=1,3", NOT_ALLOWED),
        (channel, "pins=1,2", CHANNEL),
    ] {
        let (mut app, path) = barred(dir.path(), bars);
        let before = live(&app, &path);
        let document = format!("document={}", path.display());
        let operands = [document.as_str(), "designator=U1", pins];

        let why = refusal(headless(&mut app, "swap_schematic_pins", &operands));

        assert!(why.contains(says), "{bars:?} {pins}: {why}");
        assert_eq!(live(&app, &path).wires, before.wires, "{bars:?}");
        assert!(!app.document_state.is_document_dirty(&path));
        assert!(app.document_state.agent_edits.target.is_none());
    }
}

/// The Part Actions row asks in the same order, but the person's own wire
/// does not stop the person's own swap. Messages says the reason.
#[test]
fn a_swap_from_the_row_names_its_refusals_in_order_and_runs_while_drawing() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let bars = |read_only, leased, channel| Bars {
        read_only,
        leased,
        drawing: true,
        channel,
    };
    for (bars, says) in [
        (bars(true, true, true), READ_ONLY),
        (bars(false, true, true), HELD_REASON),
        (bars(false, false, true), CHANNEL),
    ] {
        let (mut app, path) = barred(dir.path(), bars);
        let before = live(&app, &path);
        let mark = crate::diagnostics::newest_entry_id();

        let _ = app.update(Message::from(SheetSwapMsg::PinsRequested));

        let said = crate::diagnostics::entries_since(mark).entries;
        let line =
            (said.iter().find(|e| e.message.contains("did nothing"))).expect("the row says why");
        assert!(line.message.contains(says), "{bars:?}: {}", line.message);
        assert_eq!(live(&app, &path).wires, before.wires, "{bars:?}");
    }

    let (mut app, path) = barred(dir.path(), bars(false, false, false));
    let before = live(&app, &path);
    let _ = app.update(Message::from(SheetSwapMsg::PinsRequested));
    assert_eq!(wire_start(&app, &path, 0x101), tip(&before, UNIT_A, "2"));
}

/// A swap of two pins that nothing ends on changes nothing: it answers so,
/// and a channel view has nothing to refuse.
#[test]
fn a_swap_with_nothing_on_either_pin_answers_unchanged_on_a_channel_view_too() {
    let dir = tempfile::tempdir().unwrap();
    for channel in [false, true] {
        let bars = Bars {
            read_only: false,
            leased: false,
            drawing: false,
            channel,
        };
        let (mut app, path) = barred(dir.path(), bars);
        let document = format!("document={}", path.display());
        let ids = format!("ids={UNIT_B}");
        let answer = answered(headless(
            &mut app,
            "swap_schematic_pins",
            &[&document, &ids, "pins=3,4"],
        ));
        assert_eq!(answer["changed"], false, "{answer}");
        assert!(!app.document_state.is_document_dirty(&path));
    }
}

/// It makes no undo step, and Messages says that nothing was there.
#[test]
fn a_swap_with_nothing_on_either_pin_is_no_undo_step_and_says_so() {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = sheet_app(dir.path());
    let steps = app.document_state.engines[&path].undo_position();
    let document = format!("document={}", path.display());
    let ids = format!("ids={UNIT_B}");
    let mark = crate::diagnostics::newest_entry_id();

    answered(headless(
        &mut app,
        "swap_schematic_pins",
        &[&document, &ids, "pins=3,4"],
    ));

    assert_eq!(app.document_state.engines[&path].undo_position(), steps);
    let said = crate::diagnostics::entries_since(mark).entries;
    assert!(
        (said.iter()).any(|e| e.level == crate::diagnostics::DiagnosticLevel::Info
            && e.message.contains("nothing ends on pins")),
        "{said:?}"
    );
}

/// What the person is in the middle of on the sheet, each in its own words,
/// refuses a swap from operands and is left as it was.
#[test]
fn each_thing_the_person_is_busy_with_refuses_a_swap_from_operands() {
    type Begin = fn(&mut Signex);
    let typing: Begin = |app| {
        app.interaction_state.editing_text = Some(crate::app::TextEditState {
            uuid: UNIT_A,
            kind: SelectedKind::Symbol,
            text: "U1".into(),
            original_text: "U1".into(),
            world_x: 0.0,
            world_y: 0.0,
            sheet: None,
            placement: None,
        });
    };
    let moving: Begin = |app| {
        let armed = Some(crate::canvas::MovePick::Object);
        app.interaction_state.active_canvas_mut().move_pick = armed;
    };
    let drawing: Begin = |app| app.interaction_state.wire_drawing = true;
    for (begin, says) in [
        (
            drawing,
            "the person is drawing on this sheet; try again when the wire is done",
        ),
        (
            typing,
            "the person is typing into an item of this sheet; try again when done",
        ),
        (
            moving,
            "the person has a move armed on this sheet; try again when it is done",
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let (mut app, path) = sheet_app(dir.path());
        begin(&mut app);
        let before = live(&app, &path);
        let document = format!("document={}", path.display());

        let why = refusal(headless(
            &mut app,
            "swap_schematic_gates",
            &[&document, "designator=U1", "units=1,2"],
        ));

        assert!(why.ends_with(says), "{why}");
        assert_eq!(live(&app, &path).symbols, before.symbols);
        assert_eq!(app.person_busy_on(&path), Some(says), "still at it");
    }
}

/// Busy with more than one thing, the person is said to draw before they are
/// said to type, and to type before a move waits.
#[test]
fn of_several_things_the_person_is_busy_with_the_first_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = sheet_app(dir.path());
    let says = |app: &Signex, what: &str| {
        let busy = app.person_busy_on(&path).unwrap_or_default();
        assert!(busy.contains(what), "{busy}");
    };

    let armed = Some(crate::canvas::MovePick::Object);
    app.interaction_state.active_canvas_mut().move_pick = armed;
    says(&app, "a move armed");
    app.interaction_state.editing_text = Some(crate::app::TextEditState {
        uuid: UNIT_A,
        kind: SelectedKind::Symbol,
        text: "U1".into(),
        original_text: "U1".into(),
        world_x: 0.0,
        world_y: 0.0,
        sheet: None,
        placement: None,
    });
    says(&app, "is typing");
    app.interaction_state.wire_drawing = true;
    says(&app, "is drawing");
    assert_eq!(app.person_busy_on(Path::new("/w/other.snxsch")), None);
}

/// The `caught` warnings that say a swap did nothing because of `why`.
fn warned(caught: &OwnLines, why: &str) -> usize {
    caught
        .lines()
        .iter()
        .filter(|e| e.level == crate::diagnostics::DiagnosticLevel::Warning)
        .filter(|e| e.message.contains("did nothing") && e.message.contains(why))
        .count()
}

/// A refusal is one line in Messages when operands ran the swap, and none
/// when a view did: that one says it itself.
#[test]
fn a_refused_swap_warns_once_from_operands_and_not_for_a_view() {
    // Both swaps run by direct calls, on this thread.
    let caught = OwnLines::begin();
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = sheet_app(dir.path());
    let document = format!("document={}", path.display());

    let why = refusal(headless(
        &mut app,
        "swap_schematic_pins",
        &[&document, "designator=UOPERANDS", "pins=1,2"],
    ));
    assert!(why.contains("did nothing"), "{why}");
    assert_eq!(warned(&caught, "no part UOPERANDS on this sheet"), 1);

    let operands = vec![
        ("designator", OperandValue::Text("UVIEW".into())),
        ("pins", OperandValue::Text("1,2".into())),
    ];
    let (outcome, _) = translator::run(&mut app, "swap_schematic_pins", &path, operands);
    assert!(refusal(outcome).contains("no part UVIEW on this sheet"));
    assert_eq!(warned(&caught, "no part UVIEW on this sheet"), 0);
}

/// The canvas menu's rows are live by what the clicked pin and the
/// selection name.
#[test]
fn the_rows_are_ready_by_the_clicked_pin_and_the_selected_units() {
    let dir = tempfile::tempdir().unwrap();
    let (mut app, path) = sheet_app(dir.path());
    let ready = |app: &Signex| {
        let doc = app.document_state.engines[&path].document();
        app.sheet_swap_ready(doc, app.interaction_state.active_canvas())
    };
    assert_eq!(ready(&app), SwapReady::default(), "nothing selected");

    click_pin(&mut app, &path, UNIT_A, "1");
    assert_eq!(
        ready(&app),
        SwapReady {
            pins: true,
            gates: true
        },
        "pin 1 trades with pin 2; gate 1 with the placed gate 2"
    );

    select(&mut app, &[UNIT_B]);
    assert!(
        !ready(&app).pins,
        "the clicked pin's part is no longer selected"
    );
}
