//! `bind_timing_lane` and the two Properties presses that make the same edit
//! (inventory row 189 of docs/architecture/adr-0006-command-inventory.md):
//! what refuses each first when more than one thing would, what Messages
//! says, which sheet changes, and how an agent's step records it.

use signex_engine::Engine;
use signex_i18n::RenderTranslatable;
use signex_types::schematic::{
    Label, LabelType, LaneBinding, Point, SchDrawing, SchTimingDiagram, SchematicSheet,
};
use uuid::Uuid;

use super::args::Operands;
use super::{CommandArgs, CommandOutcome, OperandValue};
use crate::app::Signex;
use crate::app::command::agent_edit_cross_sheet_tests::top;
use crate::app::command::project_name_tests::project_app;
use crate::app::command::queries::tests::{app_with, path};
use crate::app::compiled_design::channel_view_tests::place_as_repeat;
use crate::app::document_lease::tests::{HELD_REASON, hold, holder_host};
use crate::app::handlers::editing_commands::net_color_driver as fixture;
use crate::app::timing::TimingLaneMsg;
use crate::diagnostics::recent_entries;
use crate::keymap::AppCommandId;

// The command on the command client's socket.
mod socket_tests;

const LANES: &str = r#"{ signal: [
  { name: "clk", wave: "p..." },
  { name: "DQ2", wave: "x=x." }
] }"#;
const LANE_CLK: u32 = 0;
/// Bound to D2 under its earlier name DATA2.
const LANE_DQ2: u32 = 1;
const NO_SUCH_LANE: u32 = 9;
const ID: Uuid = Uuid::from_u128(0x2704_0189);

const LOCK: &str = "is locked";
const CHANNEL: &str = "is a compiled view";
const READ_ONLY: &str = "is read-only";
const NO_LANE: &str = "the diagram has no lane 9";
const UNKNOWN_NET: &str = "is not a net of this design";

/// What stands in the way of an edit of the sheet.
#[derive(Clone, Copy, Debug, Default)]
struct Bars {
    locked: bool,
    channel: bool,
    leased: bool,
    read_only: bool,
}

const ALL: Bars = Bars {
    locked: true,
    channel: true,
    leased: true,
    read_only: true,
};

/// The sheet `id`: the nets CLK and D2, and the diagram with its lane DQ2 bound to D2.
fn lanes_sheet(id: u128) -> SchematicSheet {
    let at = Point::new(100.0, 100.0);
    let mut diagram = SchTimingDiagram::new(ID, at, LANES.to_string(), [0.0, 0.0]);
    diagram.bindings.push(LaneBinding {
        lane: LANE_DQ2,
        lane_name: "DATA2".into(),
        net: "D2".into(),
        unknown: Default::default(),
    });
    let label = |id: u128, text: &str| Label {
        uuid: Uuid::from_u128(id),
        ..Label::new(text, Point::new(0.0, 0.0), LabelType::Net)
    };
    SchematicSheet {
        uuid: Uuid::from_u128(id),
        paper_size: "A4".into(),
        labels: vec![label(11, "CLK"), label(12, "D2")],
        drawings: vec![SchDrawing::TimingDiagram(diagram)],
        ..Default::default()
    }
}

fn diagram_of(sheet: &mut SchematicSheet) -> &mut SchTimingDiagram {
    match &mut sheet.drawings[0] {
        SchDrawing::TimingDiagram(diagram) => diagram,
        other => panic!("not a timing diagram: {other:?}"),
    }
}

/// `sheet` open as `file`, clean and in view.
fn add_sheet(app: &mut Signex, file: &str, sheet: SchematicSheet) {
    fixture::add_sheet_with(app, &path(file), sheet);
    app.document_state.mark_document_clean(&path(file));
}

/// [`lanes_sheet`] open as `file`, clean and in view.
fn add_lanes_sheet(app: &mut Signex, file: &str, id: u128) {
    add_sheet(app, file, lanes_sheet(id));
}

/// The sheet `file` in view, behind `bars`.
fn barred(file: &str, bars: Bars) -> Signex {
    barred_sheet(file, lanes_sheet(1), bars)
}

/// [`barred`], with `sheet` as the file's sheet.
fn barred_sheet(file: &str, mut sheet: SchematicSheet, bars: Bars) -> Signex {
    let (host, book) = holder_host();
    let mut app = app_with(&[]).with_extensions(host);
    add_sheet(&mut app, file, sheet.clone());
    if bars.locked || bars.read_only {
        diagram_of(&mut sheet).locked = bars.locked;
        if bars.read_only {
            sheet.unknown.newer_minor_source = Some("snxsch/9.9".into());
        }
        let engine = Engine::new(sheet).expect("engine");
        app.document_state.engines.insert(path(file), engine);
    }
    if bars.channel {
        place_as_repeat(&mut app, &path(file));
        app.set_shown_channel(path(file), Some(1));
    }
    if bars.leased {
        hold(&book, &path(file));
    }
    app
}

fn document(app: &Signex, file: &str) -> serde_json::Value {
    let engine = &app.document_state.engines[&path(file)];
    serde_json::to_value(engine.document()).expect("a sheet serialises")
}

fn bindings(app: &Signex, file: &str) -> Vec<(u32, String, String)> {
    let engine = &app.document_state.engines[&path(file)];
    let diagram = (engine.document().timing_diagrams().next()).expect("a diagram");
    (diagram.bindings.iter())
        .map(|b| (b.lane, b.lane_name.clone(), b.net.clone()))
        .collect()
}

/// The bindings once the lane clk is bound to CLK.
fn clk_bound() -> Vec<(u32, String, String)> {
    vec![
        (LANE_CLK, "clk".into(), "CLK".into()),
        (LANE_DQ2, "DATA2".into(), "D2".into()),
    ]
}

fn pick(lane: u32, net: &str) -> TimingLaneMsg {
    TimingLaneMsg::NetPicked {
        diagram: ID,
        lane,
        net: Some(net.to_string()),
    }
}

fn keep(lane: u32) -> TimingLaneMsg {
    TimingLaneMsg::NameKept { diagram: ID, lane }
}

/// The Messages lines `msg` adds. Every line counts, so it needs the process
/// of its own that nextest gives a test.
fn lines_of(app: &mut Signex, msg: TimingLaneMsg) -> Vec<String> {
    let last = recent_entries().last().map(|entry| entry.id);
    app.timing_lane_msg(msg);
    (recent_entries().into_iter())
        .filter(|entry| last.is_none_or(|last| entry.id > last))
        .map(|entry| entry.message)
        .collect()
}

fn command_id(name: &str) -> AppCommandId {
    AppCommandId::new(name).expect("a catalog id")
}

fn run(app: &mut Signex, name: &str, operands: &[String]) -> CommandOutcome {
    let id = command_id(name);
    let refs: Vec<&str> = operands.iter().map(String::as_str).collect();
    let args = CommandArgs::parse_operands(&id, &refs).expect("operands parse");
    app.run_operands_settled(&id, &args).0
}

fn bind(app: &mut Signex, file: &str, rest: &[&str]) -> CommandOutcome {
    let mut operands = vec![format!("document={}", path(file).display())];
    operands.extend(rest.iter().map(|text| (*text).to_string()));
    run(app, "bind_timing_lane", &operands)
}

fn refusal(outcome: CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Disabled { reason } => reason.render_en_us(),
        other => panic!("not refused: {other:?}"),
    }
}

fn answered(outcome: CommandOutcome) -> serde_json::Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

/// A pick and Keep for: a lane the diagram lacks, the lock, the channel
/// view, the lease, then the read-only sheet. Each says the first reason and
/// none of those behind it.
#[test]
fn a_press_names_the_lane_then_the_lock_then_the_channel_then_the_lease_then_read_only() {
    let unlocked = Bars {
        locked: false,
        ..ALL
    };
    let leased_read_only = Bars {
        leased: true,
        read_only: true,
        ..Bars::default()
    };
    let read_only = Bars {
        read_only: true,
        ..Bars::default()
    };
    // The channel view's, the lease's and the read-only sheet's own line,
    // then the press's.
    let cases = [
        ("no-lane", ALL, NO_SUCH_LANE, NO_LANE, 1),
        ("locked", ALL, LANE_CLK, LOCK, 1),
        ("channel", unlocked, LANE_CLK, CHANNEL, 2),
        ("leased", leased_read_only, LANE_CLK, HELD_REASON, 2),
        ("read-only", read_only, LANE_CLK, READ_ONLY, 2),
    ];
    for (name, bars, lane, expected, lines) in cases {
        let file = format!("press-{name}.snxsch");
        let mut app = barred(&file, bars);
        let before = document(&app, &file);

        let said = lines_of(&mut app, pick(lane, "CLK"));

        assert_eq!(said.len(), lines, "{name}: {said:?}");
        assert!(
            said.iter().all(|l| l.contains(expected)),
            "{name}: {said:?}"
        );
        assert_eq!(document(&app, &file), before, "{name}");

        let kept = if lane == NO_SUCH_LANE { lane } else { LANE_DQ2 };
        let mut app = barred(&file, bars);
        let said = lines_of(&mut app, keep(kept));
        assert_eq!(said.len(), lines, "Keep for, {name}: {said:?}");
        assert!(
            said.iter().all(|l| l.contains(expected)),
            "Keep for, {name}: {said:?}"
        );
        assert_eq!(document(&app, &file), before, "Keep for, {name}");
    }
}

/// [`lanes_sheet`] with D2 bound under the lane's own name.
fn kept_sheet() -> SchematicSheet {
    let mut sheet = lanes_sheet(1);
    diagram_of(&mut sheet).bindings[0].lane_name = "DQ2".into();
    sheet
}

/// A pick of the net the lane has under the lane's own name changes nothing,
/// so nothing is asked and nothing is said, whatever bars the sheet.
#[test]
fn a_pick_that_changes_nothing_is_silent_on_a_barred_sheet() {
    let mut app = barred_sheet("press-nothing.snxsch", kept_sheet(), ALL);

    assert_eq!(lines_of(&mut app, pick(LANE_DQ2, "D2")), [""; 0]);
    assert_eq!(lines_of(&mut app, keep(LANE_DQ2)), [""; 0]);
    assert_eq!(lines_of(&mut app, pick(LANE_CLK, "CLK")).len(), 1);
}

/// The command answers the same on a locked diagram: nothing changed.
#[test]
fn a_command_that_changes_nothing_answers_on_a_locked_diagram() {
    let file = "command-nothing.snxsch";
    let locked = Bars {
        locked: true,
        ..Bars::default()
    };
    let mut app = barred_sheet(file, kept_sheet(), locked);
    let id = format!("id={ID}");

    let answer = answered(bind(&mut app, file, &[&id, "lane=1", "net=D2"]));

    let bindings = serde_json::json!([{ "lane": 1, "lane_name": "DQ2", "net": "D2" }]);
    assert_eq!(answer["changed"], false);
    assert_eq!(answer["bindings"], bindings);
    let reason = refusal(bind(&mut app, file, &[&id, "lane=0", "net=CLK"]));
    assert!(reason.contains(LOCK), "{reason}");
}

/// A diagram the sheet lacks and a lane with no binding to keep.
#[test]
fn a_press_on_a_missing_diagram_or_an_unbound_lane_says_so_once() {
    let mut app = barred("press-missing.snxsch", ALL);
    let missing = Uuid::from_u128(1);
    let gone = TimingLaneMsg::NetPicked {
        diagram: missing,
        lane: LANE_CLK,
        net: None,
    };
    assert_eq!(
        lines_of(&mut app, gone),
        [format!("no timing diagram {missing} on this sheet")]
    );
    assert_eq!(lines_of(&mut app, keep(LANE_CLK)), ["lane 0 is not bound"]);
}

/// From operands: the read-only sheet, the lease, the operands themselves,
/// the unknown net, the diagram, its lane, the lock, then the channel view.
#[test]
fn the_command_names_read_only_the_lease_the_operands_the_net_the_lane_then_the_lock() {
    let id = format!("id={ID}");
    let other = format!("id={}", Uuid::from_u128(1));
    let not_read_only = Bars {
        read_only: false,
        ..ALL
    };
    let locked_channel = Bars {
        locked: true,
        channel: true,
        ..Bars::default()
    };
    let channel = Bars {
        channel: true,
        ..Bars::default()
    };
    let cases: [(Bars, [&str; 3], &str); 9] = [
        (ALL, ["id=x", "lane=x", "net=NOPE"], READ_ONLY),
        (not_read_only, ["id=x", "lane=x", "net=NOPE"], HELD_REASON),
        (
            locked_channel,
            ["id=x", "lane=x", "net=NOPE"],
            "`id` must be a timing diagram id (a uuid), got `x`",
        ),
        (
            locked_channel,
            [&other, "lane=x", "net=NOPE"],
            "`lane` must be a lane index from 0, got `x`",
        ),
        (locked_channel, [&other, "lane=9", "net=NOPE"], UNKNOWN_NET),
        (
            locked_channel,
            [&other, "lane=9", "net=CLK"],
            "no timing diagram",
        ),
        (locked_channel, [&id, "lane=9", "net=CLK"], NO_LANE),
        (locked_channel, [&id, "lane=0", "net=CLK"], LOCK),
        (channel, [&id, "lane=0", "net=CLK"], CHANNEL),
    ];
    for (bars, operands, expected) in cases {
        let file = "command-order.snxsch";
        let mut app = barred(file, bars);
        let before = document(&app, file);

        let reason = refusal(bind(&mut app, file, &operands));

        assert!(reason.contains(expected), "{operands:?}: {reason}");
        assert_eq!(document(&app, file), before, "{operands:?}");
        assert!(app.document_state.agent_edits.target.is_none());
    }
}

/// The same bind by a pick and from operands leaves the same sheet, one undo
/// step, and the command answers with the bindings the sheet holds.
#[test]
fn a_pick_and_the_command_make_the_same_edit() {
    let (by_pick, by_command) = ("same-pick.snxsch", "same-command.snxsch");
    let mut app = app_with(&[]);
    add_lanes_sheet(&mut app, by_command, 1);
    add_lanes_sheet(&mut app, by_pick, 2);
    let before = [by_pick, by_command].map(|file| document(&app, file));

    assert_eq!(lines_of(&mut app, pick(LANE_CLK, "CLK")), [""; 0]);
    let id = format!("id={ID}");
    let answer = answered(bind(&mut app, by_command, &[&id, "lane=0", "net=CLK"]));

    assert_eq!(bindings(&app, by_pick), clk_bound());
    let drawings = |file| document(&app, file)["drawings"].clone();
    assert_eq!(drawings(by_pick), drawings(by_command));
    assert_eq!(
        answer,
        serde_json::json!({
            "changed": true,
            "bindings": [
                { "lane": 0, "lane_name": "clk", "net": "CLK" },
                { "lane": 1, "lane_name": "DATA2", "net": "D2" },
            ],
        })
    );
    let again = answered(bind(&mut app, by_command, &[&id, "lane=0", "net=CLK"]));
    assert_eq!(again["changed"], false);
    assert_eq!(again["bindings"], answer["bindings"]);
    for (file, before) in [by_pick, by_command].into_iter().zip(before) {
        assert!(app.document_state.is_document_dirty(&path(file)));
        let engine = (app.document_state.engines.get_mut(&path(file))).expect("open");
        assert!(engine.undo().expect("it undoes").is_some());
        assert!(!engine.can_undo(), "{file}: one step");
        assert_eq!(document(&app, file), before, "{file}");
    }
}

/// `document` names a sheet behind the one in view: the edit, its undo step
/// and the dirty mark are that sheet's, and the view stays. The sheet in view
/// has the same diagram with no binding, so a plan made from it would show.
#[test]
fn a_named_sheet_behind_the_view_takes_the_edit() {
    let (seen, named) = ("lane-seen.snxsch", "lane-named.snxsch");
    let mut app = app_with(&[]);
    add_lanes_sheet(&mut app, named, 1);
    let mut unbound = lanes_sheet(2);
    diagram_of(&mut unbound).bindings.clear();
    add_sheet(&mut app, seen, unbound);
    let before = document(&app, seen);
    let tab = app.document_state.active_tab;

    let id = format!("id={ID}");
    answered(bind(&mut app, named, &[&id, "lane=0", "net=CLK"]));

    assert_eq!(bindings(&app, named), clk_bound());
    assert_eq!(document(&app, seen), before);
    assert!(app.document_state.is_document_dirty(&path(named)));
    assert!(!app.document_state.is_document_dirty(&path(seen)));
    assert!(app.document_state.engines[&path(named)].can_undo());
    assert!(!app.document_state.engines[&path(seen)].can_undo());
    assert_eq!(app.document_state.active_path, Some(path(seen)));
    assert_eq!(app.document_state.active_tab, tab);
    assert!(app.document_state.agent_edits.target.is_none());
}

/// The bind of the lane clk to CLK without `document`, which only code below
/// the operand parser can leave out.
fn bind_without_a_document(app: &mut Signex) -> CommandOutcome {
    let text = |value: &str| OperandValue::Text(value.to_string());
    let values = [
        ("id".to_string(), text(&ID.to_string())),
        ("lane".to_string(), text("0")),
        ("net".to_string(), text("CLK")),
    ];
    let args = CommandArgs {
        operands: Operands {
            values: values.into(),
            ..Operands::default()
        },
        ..CommandArgs::none()
    };
    app.run_operands_settled(&command_id("bind_timing_lane"), &args)
        .0
}

/// Without `document` the sheet the edit acts on takes it, and refuses it
/// when read-only.
#[test]
fn without_a_document_the_edit_lands_on_the_edit_target() {
    let (seen, behind) = ("lane-target.snxsch", "lane-behind.snxsch");
    let mut app = app_with(&[]);
    add_lanes_sheet(&mut app, behind, 1);
    add_lanes_sheet(&mut app, seen, 2);
    let before = document(&app, behind);

    answered(bind_without_a_document(&mut app));
    assert_eq!(bindings(&app, seen), clk_bound());
    assert_eq!(document(&app, behind), before);

    let read_only = Bars {
        read_only: true,
        ..Bars::default()
    };
    let mut app = barred("lane-target-ro.snxsch", read_only);
    let reason = refusal(bind_without_a_document(&mut app));
    assert!(reason.contains(READ_ONLY), "{reason}");
}

/// A read-only sheet behind the view refuses the bind on both routes, named
/// by `document` and as the edit target without it. Neither sheet changes.
#[test]
fn a_read_only_sheet_behind_the_view_is_refused_with_and_without_a_document() {
    let (seen, behind) = ("lane-ro-seen.snxsch", "lane-ro-behind.snxsch");
    let read_only = Bars {
        read_only: true,
        ..Bars::default()
    };
    let mut app = barred(behind, read_only);
    add_lanes_sheet(&mut app, seen, 2);
    let before = [seen, behind].map(|file| document(&app, file));

    let id = format!("id={ID}");
    let named = bind(&mut app, behind, &[&id, "lane=0", "net=CLK"]);
    let unnamed = app.on_edit_target(&path(behind), bind_without_a_document);

    for reason in [named, unnamed].map(refusal) {
        assert!(reason.contains(behind), "{reason}");
        assert!(reason.contains(READ_ONLY), "{reason}");
    }
    assert_eq!([seen, behind].map(|file| document(&app, file)), before);
    assert_eq!(app.document_state.active_path, Some(path(seen)));
    assert!(app.document_state.agent_edits.target.is_none());
}

/// In an agent's list: one undo step, and nothing at all when a later edit is
/// refused.
#[test]
fn an_agents_bind_lands_as_its_step_and_rolls_back_with_its_list() {
    let file = "lane-agent.snxsch";
    let mut app = app_with(&[]);
    add_lanes_sheet(&mut app, file, 1);
    let before = document(&app, file);
    let edit = |lane: &str| {
        serde_json::json!({
            "id": "bind_timing_lane",
            "args": { "id": ID.to_string(), "lane": lane, "net": "CLK" },
        })
    };
    let list = |app: &mut Signex, edits: serde_json::Value| {
        let revision = app.document_state.engines[&path(file)].revision();
        let operands = [
            format!("document={}", path(file).display()),
            format!("expect_revision={revision}"),
            format!("edits={edits}"),
        ];
        run(app, "apply_edits", &operands)
    };

    let reason = refusal(list(&mut app, serde_json::json!([edit("0"), edit("9")])));
    assert!(reason.contains(NO_LANE), "{reason}");
    assert_eq!(document(&app, file), before);
    assert!(!app.document_state.engines[&path(file)].can_undo());

    let answer = answered(list(&mut app, serde_json::json!([edit("0")])));
    assert_eq!(answer["results"][0]["changed"], true, "{answer}");
    assert_eq!(bindings(&app, file), clk_bound());
    let engine = (app.document_state.engines.get_mut(&path(file))).expect("open");
    assert!(engine.undo().expect("it undoes").is_some());
    assert!(!engine.can_undo(), "one step");
}

/// One bind on the command client's socket: one step under a group of its
/// own, labelled with the command and the sheet.
#[test]
fn a_bind_on_the_socket_is_one_labelled_step() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut app = project_app(&dir);
    let top = top(&dir);
    let engine = Engine::new(lanes_sheet(1)).expect("engine");
    app.document_state.engines.insert(top.clone(), engine);
    let file = top.to_str().expect("a UTF-8 path");

    app.agent.serving = true;
    let id = format!("id={ID}");
    let answer = answered(bind(&mut app, file, &[&id, "lane=0", "net=CLK"]));
    app.agent.serving = false;
    assert_eq!(answer["changed"], true);
    let group = (app.document_state.engines[&top].next_undo_group()).expect("one grouped step");
    assert_eq!(
        app.document_state.agent_edits.labels.get(&group),
        Some(&"Command client: bind_timing_lane on top.snxsch".to_string())
    );
    assert_eq!(bindings(&app, file), clk_bound());
}
