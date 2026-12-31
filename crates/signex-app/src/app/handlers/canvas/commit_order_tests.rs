//! What the canvas tools, a drag and the sheet symbol commands do when an
//! edit is barred, and what one of them leaves when it is not (#2704): the
//! first refusal, its one line in Messages, one undo step, and whether the
//! selection fields of Properties are taken anew.

use signex_engine::Engine;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{
    ChildSheet, FillType, NoErcDirective, Point, SchematicSheet, SelectedItem, SelectedKind, Wire,
};
use uuid::Uuid;

use super::placement_tests::click;
use crate::app::command::queries::tests::{app_with, path};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::editing_commands::net_color_driver as fixture;
use crate::app::{Message, Signex, Tool};
use crate::canvas::CanvasEvent;
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::panels::{NoErcRuleEdit, PanelMsg};
use crate::test_scope::OwnLines;

const CHANNEL: &str = "is a compiled view";
const READ_ONLY: &str = "is read-only";
const WIRE: Uuid = Uuid::from_u128(0x2704_0101);
const SYMBOL: Uuid = Uuid::from_u128(0x2704_0102);
const NO_ERC: Uuid = Uuid::from_u128(0x2704_0103);

/// What stands in the way of an edit of the sheet.
#[derive(Clone, Copy, Debug)]
struct Bars {
    channel: bool,
    leased: bool,
    read_only: bool,
}

const ALL: Bars = Bars {
    channel: true,
    leased: true,
    read_only: true,
};
const LEASED_CHANNEL: Bars = Bars {
    read_only: false,
    ..ALL
};
const LEASED_READ_ONLY: Bars = Bars {
    channel: false,
    ..ALL
};
const ONLY_CHANNEL: Bars = Bars {
    leased: false,
    ..LEASED_CHANNEL
};
const ONLY_READ_ONLY: Bars = Bars {
    leased: false,
    ..LEASED_READ_ONLY
};

/// A wire, a sheet symbol without entries and a No-ERC directive.
fn sheet() -> SchematicSheet {
    SchematicSheet {
        uuid: Uuid::from_u128(0x2704),
        paper_size: "A4".into(),
        wires: vec![Wire {
            uuid: WIRE,
            start: Point::new(25.4, 25.4),
            end: Point::new(50.8, 25.4),
            ..Default::default()
        }],
        child_sheets: vec![ChildSheet {
            uuid: SYMBOL,
            name: "Charger".into(),
            filename: "charger.snxsch".into(),
            position: Point::new(101.6, 50.8),
            size: (25.4, 25.4),
            stroke_width: 0.0,
            fill: FillType::None,
            stroke_color: None,
            fill_color: None,
            fields_autoplaced: false,
            pins: Vec::new(),
            instances: Vec::new(),
            library_sheet: None,
            name_font: Default::default(),
            filename_font: Default::default(),
        }],
        no_erc_directives: vec![NoErcDirective::new(NO_ERC, Point::new(76.2, 25.4))],
        ..Default::default()
    }
}

/// The sheet `file` in view with nothing in its way, and what bars it.
fn open(file: &str) -> (Signex, impl Fn(&mut Signex, Bars) + use<>) {
    let (host, book) = holder_host();
    let mut app = app_with(&[]).with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    app.ui_state.snap_enabled = true;
    app.ui_state.grid_size_mm = 1.27;
    // The folder a sheet symbol's file is looked up in.
    std::fs::create_dir_all(path(file).parent().expect("a folder")).expect("the folder");
    fixture::add_sheet_with(&mut app, &path(file), sheet());
    app.document_state.mark_document_clean(&path(file));
    let file = file.to_string();
    let bar = move |app: &mut Signex, bars: Bars| {
        if bars.read_only {
            let mut newer = sheet();
            newer.unknown.newer_minor_source = Some("snxsch/9.9".into());
            let engine = Engine::new(newer).expect("engine");
            app.document_state.engines.insert(path(&file), engine);
        }
        if bars.channel {
            place_as_repeat(app, &path(&file));
            app.set_shown_channel(path(&file), Some(1));
        }
        if bars.leased {
            hold(&book, &path(&file));
        }
    };
    (app, bar)
}

fn document(app: &Signex, file: &str) -> serde_json::Value {
    let engine = &app.document_state.engines[&path(file)];
    serde_json::to_value(engine.document()).expect("a sheet serialises")
}

/// The lines Messages took in `caught` that name one of the refusals here.
fn said_since(caught: &OwnLines) -> Vec<String> {
    let wanted = [CHANNEL, HELD_REASON, READ_ONLY, "Engine command"];
    (caught.messages().into_iter())
        .filter(|line| wanted.iter().any(|part| line.contains(part)))
        .collect()
}

/// One edit made on the canvas.
#[derive(Clone, Copy, Debug)]
enum Gesture {
    /// The clicks of a tool; the last one places.
    Clicks(Tool, &'static [(f64, f64)]),
    /// The wire, selected, dragged.
    Move,
    /// The wire's end, dragged.
    WireEnd,
}

/// Tools whose placement leaves the selection fields as they are.
const FIELDS_KEPT: [Gesture; 10] = [
    Gesture::Clicks(Tool::Wire, &[(25.4, 76.2), (63.5, 50.8)]),
    Gesture::Clicks(Tool::Bus, &[(25.4, 76.2), (63.5, 50.8)]),
    Gesture::Clicks(Tool::HarnessWire, &[(25.4, 76.2), (63.5, 50.8)]),
    Gesture::Clicks(Tool::BusEntry, &[(50.8, 50.8)]),
    Gesture::Clicks(Tool::Label, &[(50.8, 50.8)]),
    Gesture::Clicks(Tool::Table, &[(50.8, 50.8)]),
    Gesture::Clicks(Tool::Rectangle, &[(25.4, 76.2), (50.8, 50.8)]),
    Gesture::Clicks(Tool::Ellipse, &[(50.8, 76.2), (25.4, 50.8)]),
    Gesture::Clicks(
        Tool::Bezier,
        &[(25.4, 76.2), (38.1, 50.8), (50.8, 76.2), (63.5, 50.8)],
    ),
    Gesture::Clicks(
        Tool::LinearDimension,
        &[(25.4, 76.2), (50.8, 76.2), (50.8, 50.8)],
    ),
];

/// Edits after which Properties takes the selection anew.
const FIELDS_ANEW: [Gesture; 5] = [
    Gesture::Clicks(Tool::HarnessConnector, &[(25.4, 76.2), (50.8, 50.8)]),
    Gesture::Clicks(Tool::SheetEntry, &[(101.6, 63.5)]),
    Gesture::Clicks(Tool::BreakWire, &[(38.1, 25.4)]),
    Gesture::Move,
    Gesture::WireEnd,
];

/// Everything of `gesture` before its last step.
fn begin(app: &mut Signex, gesture: Gesture) {
    match gesture {
        Gesture::Clicks(tool, points) => {
            app.interaction_state.current_tool = tool;
            let (_, before) = points.split_last().expect("a click");
            for point in before {
                click(app, *point);
            }
        }
        Gesture::Move => {
            let wire = SelectedItem::new(WIRE, SelectedKind::Wire);
            app.interaction_state.active_canvas_mut().selected = vec![wire];
        }
        Gesture::WireEnd => {}
    }
}

/// The step of `gesture` that edits the sheet.
fn finish(app: &mut Signex, gesture: Gesture) {
    let event = match gesture {
        Gesture::Clicks(_, points) => return click(app, *points.last().expect("a click")),
        Gesture::Move => CanvasEvent::MoveSelected {
            dx: 0.0,
            dy: 12.7,
            connections: Default::default(),
        },
        Gesture::WireEnd => CanvasEvent::WireEndDragged {
            wire: WIRE,
            start: false,
            x: 63.5,
            y: 25.4,
            connections: Default::default(),
        },
    };
    let _task = app.update(Message::CanvasEvent(event));
}

/// The channel view, the lease, then the read-only sheet: Messages says the
/// first of them and none behind it, and the sheet stays as it was.
#[test]
fn an_edit_on_the_canvas_names_the_channel_then_the_lease_then_read_only() {
    let file = "canvas-order.snxsch";
    for gesture in FIELDS_KEPT.into_iter().chain(FIELDS_ANEW) {
        for (bars, expected) in [
            (ALL, CHANNEL),
            (LEASED_READ_ONLY, HELD_REASON),
            (ONLY_READ_ONLY, READ_ONLY),
        ] {
            let (mut app, bar) = open(file);
            begin(&mut app, gesture);
            bar(&mut app, bars);
            let before = document(&app, file);
            // The canvas edit is handled in `update`, on this thread.
            let caught = OwnLines::begin();

            finish(&mut app, gesture);

            let said = said_since(&caught);
            assert_eq!(said.len(), 1, "{gesture:?} {bars:?}: {said:?}");
            assert!(said[0].contains(expected), "{gesture:?} {bars:?}: {said:?}");
            assert_eq!(document(&app, file), before, "{gesture:?} {bars:?}");
            assert!(!app.document_state.is_document_dirty(&path(file)));
        }
    }
}

/// With nothing in its way the edit is one undo step, a bent wire included.
#[test]
fn an_edit_on_the_canvas_is_one_undo_step() {
    let file = "canvas-undo.snxsch";
    for gesture in FIELDS_KEPT.into_iter().chain(FIELDS_ANEW) {
        let (mut app, _) = open(file);
        begin(&mut app, gesture);
        let before = document(&app, file);

        finish(&mut app, gesture);

        assert_ne!(document(&app, file), before, "{gesture:?} edits the sheet");
        assert!(app.document_state.is_document_dirty(&path(file)));
        assert!(app.apply_engine_undo(true), "{gesture:?}");
        assert_eq!(document(&app, file), before, "{gesture:?} undone");
    }
}

#[test]
fn an_edit_on_the_canvas_keeps_or_refreshes_the_selection_fields_as_its_kind_does() {
    let file = "canvas-fields.snxsch";
    let kept = FIELDS_KEPT.into_iter().map(|gesture| (gesture, true));
    let anew = FIELDS_ANEW.into_iter().map(|gesture| (gesture, false));
    for (gesture, is_kept) in kept.chain(anew) {
        let (mut app, _) = open(file);
        begin(&mut app, gesture);
        let info = &mut app.document_view.panel_ctx.selection_info;
        info.push(("2704".into(), "kept".into()));

        finish(&mut app, gesture);

        let info = &app.document_view.panel_ctx.selection_info;
        let shown = info.iter().any(|(name, _)| name == "2704");
        assert_eq!(shown, is_kept, "{gesture:?}");
    }
}

fn run(app: &mut Signex, id: &str, operands: &[String]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let operands: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&command, &operands).expect("operands");
    app.run_operands_settled(&command, &args).0
}

/// The commands that make the same edits, and what each answers on a channel
/// view.
fn commands() -> Vec<(&'static str, Vec<String>, &'static str)> {
    let given = |operands: &[&str]| operands.iter().map(|o| (*o).to_string()).collect();
    let run = ["start=25.4,50.8", "end=50.8,50.8", "allow_open=true"];
    vec![
        ("place_wire", given(&run), CHANNEL),
        ("place_bus", given(&run), CHANNEL),
        (
            "place_sheet_symbol",
            given(&[
                "start=25.4,101.6",
                "end=50.8,127",
                "name=Other",
                "file=other.snxsch",
                "allow_merge=true",
            ]),
            CHANNEL,
        ),
        (
            "place_sheet_entry",
            given(&["sheet=Charger", "at=101.6,63.5", "name=SDA"]),
            CHANNEL,
        ),
        (
            "edit_no_erc_rules",
            given(&[&format!("id={NO_ERC}"), "rules=builtin::unused_pin"]),
            CHANNEL,
        ),
    ]
}

/// A command names the read-only sheet, the lease, then the channel view.
#[test]
fn a_command_names_read_only_then_the_lease_then_the_channel() {
    let file = "command-order.snxsch";
    for (id, operands, on_channel) in commands() {
        for (bars, answer, line) in [
            (ALL, READ_ONLY, READ_ONLY),
            (LEASED_CHANNEL, HELD_REASON, HELD_REASON),
            (ONLY_CHANNEL, on_channel, CHANNEL),
        ] {
            let (mut app, bar) = open(file);
            bar(&mut app, bars);
            let before = document(&app, file);
            // The command is run and settled on this thread.
            let caught = OwnLines::begin();

            let reason = match run(&mut app, id, &operands) {
                CommandOutcome::Disabled { reason } => reason.render_en_us(),
                other => panic!("{id} {bars:?} is not refused: {other:?}"),
            };

            assert!(reason.contains(answer), "{id} {bars:?}: {reason}");
            let said = said_since(&caught);
            assert_eq!(said.len(), 1, "{id} {bars:?}: {said:?}");
            assert!(said[0].contains(line), "{id} {bars:?}: {said:?}");
            assert_eq!(document(&app, file), before, "{id} {bars:?}");
        }
    }
}

#[test]
fn a_command_answers_and_is_one_undo_step() {
    let file = "command-undo.snxsch";
    for (id, operands, _) in commands() {
        let (mut app, _) = open(file);
        let before = document(&app, file);

        let outcome = run(&mut app, id, &operands);

        let answered = matches!(outcome, CommandOutcome::Answered(_));
        assert!(answered, "{id}: {outcome:?}");
        assert_ne!(document(&app, file), before, "{id} edits the sheet");
        assert!(app.apply_engine_undo(true), "{id}");
        assert_eq!(document(&app, file), before, "{id} undone");
    }
}

/// A No-ERC directive set to the rules it has is answered, not refused.
#[test]
fn no_erc_rules_set_to_what_they_are_are_answered() {
    let file = "same-rules.snxsch";
    let (mut app, _) = open(file);
    let before = document(&app, file);
    let outcome = run(&mut app, "edit_no_erc_rules", &[format!("id={NO_ERC}")]);
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "{outcome:?}"
    );
    assert_eq!(document(&app, file), before);
}

/// One rule of the No-ERC directive ticked or unticked in Properties.
fn tick_a_rule(app: &mut Signex, silenced: bool) {
    let edit = NoErcRuleEdit::Rule {
        rule_id: "builtin::unused_pin".into(),
        silenced,
    };
    let message = DockMessage::Panel(PanelMsg::EditNoErcRules(NO_ERC, edit));
    let _task = app.update(Message::Dock(message));
}

#[test]
fn a_ticked_no_erc_rule_names_the_channel_then_the_lease_then_read_only() {
    let file = "rule-order.snxsch";
    for (bars, expected) in [
        (ALL, CHANNEL),
        (LEASED_READ_ONLY, HELD_REASON),
        (ONLY_READ_ONLY, READ_ONLY),
    ] {
        let (mut app, bar) = open(file);
        bar(&mut app, bars);
        let before = document(&app, file);
        // The tick is handled in `update`, on this thread.
        let caught = OwnLines::begin();

        tick_a_rule(&mut app, true);

        let said = said_since(&caught);
        assert_eq!(said.len(), 1, "{bars:?}: {said:?}");
        assert!(said[0].contains(expected), "{bars:?}: {said:?}");
        assert_eq!(document(&app, file), before, "{bars:?}");
        assert!(!app.document_state.is_document_dirty(&path(file)));
    }
}

/// Each tick is an undo step of its own; the canvas, its overlay and
/// Properties follow it. An unchanged list is no edit and says nothing.
#[test]
fn a_ticked_no_erc_rule_is_one_undo_step_and_is_shown() {
    let file = "rule-undo.snxsch";
    let (mut app, _) = open(file);
    let steps = |app: &Signex| app.document_state.engines[&path(file)].undo_position();
    let (before, at) = (document(&app, file), steps(&app));
    // The ticks are handled in `update`, on this thread.
    let caught = OwnLines::begin();
    tick_a_rule(&mut app, false);
    assert_eq!(steps(&app), at, "the rule was not listed");
    assert!(!app.document_state.is_document_dirty(&path(file)));
    assert_eq!(said_since(&caught), Vec::<String>::new());

    let info = &mut app.document_view.panel_ctx.selection_info;
    info.push(("2326".into(), "kept".into()));
    let canvas = app.interaction_state.active_canvas();
    let (content, overlay) = (canvas.content_cache_clears, canvas.overlay_cache_clears);
    tick_a_rule(&mut app, true);

    let ticked = document(&app, file);
    assert_ne!(ticked, before);
    assert_eq!(steps(&app), at + 1);
    let canvas = app.interaction_state.active_canvas();
    assert!(canvas.content_cache_clears > content, "the canvas");
    assert!(canvas.overlay_cache_clears > overlay, "the overlay");
    let info = &app.document_view.panel_ctx.selection_info;
    assert!(info.iter().all(|(name, _)| name != "2326"), "Properties");

    tick_a_rule(&mut app, false);
    assert_eq!(steps(&app), at + 2, "a tick joins no typing run");
    assert!(app.apply_engine_undo(true));
    assert_eq!(document(&app, file), ticked);
}
