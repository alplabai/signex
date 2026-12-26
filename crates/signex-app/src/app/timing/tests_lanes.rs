//! #3522 W6, mockup #m231 "Lanes and nets": a lane's net as Properties
//! shows it (auto, bound, ambiguous, stale), binding by a pick, Keep for
//! <new name> and `bind_timing_lane`, each one undo step, and
//! `query_timing_diagrams`; no lanes anywhere while the source does not
//! read, and Esc on the open Template ▾ list (#3575 items 8 and 10).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use iced::widget::text_editor::{Action, Edit};
use signex_erc::RuleKind;
use signex_net::LaneHow;
use signex_types::schematic::{
    Label, LabelType, LaneBinding, Point, SchDrawing, SchTimingDiagram, SchematicSheet,
    SelectedItem, SelectedKind,
};
use uuid::Uuid;

use super::{TimingLaneMsg, TimingPanelMsg};
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::editing_commands::net_color_driver::add_sheet_with;
use crate::app::{EditMsg, Message, Signex};
use crate::keymap::AppCommandId;
use crate::panels::{AnnotationPanelMsg, PanelKind, PanelMsg, TimingLanesView};
use crate::task_driver::TaskDriver;

const LANES: &str = r#"{ signal: [
  { name: "clk", wave: "p..." },
  { name: "hold_n", wave: "1.0." },
  {},
  { name: "DQ2", wave: "x=x." },
  { name: "WP_N", wave: "1..." }
], head: { text: "spi-read" } }"#;

fn diagram_id() -> Uuid {
    Uuid::from_u128(0x3522_0060)
}

fn label(text: &str) -> Label {
    Label::new(text, Point::new(0.0, 0.0), LabelType::Net)
}

/// One sheet: nets CLK, HOLD_N, Hold_N, D2 and WP, and the diagram, its
/// lane DQ2 (index 3, after a spacer) bound as DATA2 to D2. A binding to a
/// net the design lacks is unmatched (#3575), so D2 and WP are labelled.
fn app_in(dir: &Path) -> (Signex, PathBuf) {
    app_with_dq2_on(dir, "D2")
}

/// [`app_in`] with the lane DQ2 bound to `net`.
fn app_with_dq2_on(dir: &Path, net: &str) -> (Signex, PathBuf) {
    let (mut app, _task) = Signex::new();
    let mut diagram = SchTimingDiagram::new(
        diagram_id(),
        Point::new(100.0, 100.0),
        LANES.to_string(),
        [0.0, 0.0],
    );
    diagram.bindings.push(LaneBinding {
        lane: 3,
        lane_name: "DATA2".into(),
        net: net.into(),
        unknown: Default::default(),
    });
    let sheet = SchematicSheet {
        paper_size: "A4".into(),
        labels: vec![
            label("CLK"),
            label("HOLD_N"),
            label("Hold_N"),
            label("D2"),
            label("WP"),
        ],
        drawings: vec![SchDrawing::TimingDiagram(diagram)],
        ..Default::default()
    };
    let path = dir.join("main.snxsch");
    add_sheet_with(&mut app, &path, sheet);
    (app, path)
}

fn diagram(app: &Signex) -> SchTimingDiagram {
    let engine = app.document_state.active_engine().expect("engine");
    let mut diagrams = engine.document().timing_diagrams();
    diagrams.next().cloned().expect("diagram")
}

fn bindings(app: &Signex) -> Vec<(u32, String, String)> {
    (diagram(app).bindings.iter())
        .map(|b| (b.lane, b.lane_name.clone(), b.net.clone()))
        .collect()
}

fn lanes_view(app: &mut Signex) -> std::sync::Arc<TimingLanesView> {
    app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(diagram_id(), SelectedKind::Drawing)];
    app.update_selection_info();
    app.refresh_panel_ctx();
    let ctx = &app.document_view.panel_ctx;
    ctx.annotation.timing_lanes.clone().expect("Lanes and nets")
}

/// `msg` through Properties ▸ Timing Diagram, the path a person's press
/// takes, with the diagram selected.
fn panel(app: &mut Signex, msg: TimingPanelMsg) {
    if app.document_view.panel_ctx.selected_uuid != Some(diagram_id()) {
        let _ = lanes_view(app);
    }
    let msg = PanelMsg::Annotation(AnnotationPanelMsg::Timing(msg));
    let _ = app.update(Message::Dock(crate::dock::DockMessage::Panel(msg)));
}

fn lane(app: &mut Signex, msg: TimingLaneMsg) {
    panel(app, TimingPanelMsg::Lane(msg));
}

fn undo(app: &mut Signex) {
    let _ = app.update(Message::Edit(EditMsg::Undo));
}

pub(super) fn run(app: &mut Signex, id: &str, operands: &[&str]) -> CommandOutcome {
    let command = AppCommandId::new(id).expect("a catalog id");
    let args = CommandArgs::parse_operands(&command, operands).expect("operands");
    if let Some((outcome, _task)) = app.run_query(&command, &args) {
        return outcome;
    }
    app.run_operands_settled(&command, &args).0
}

pub(super) fn answered(outcome: CommandOutcome) -> serde_json::Value {
    match outcome {
        CommandOutcome::Answered(value) => value,
        other => panic!("not answered: {other:?}"),
    }
}

#[test]
fn case_fold_only_when_unique() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    let view = lanes_view(&mut app);
    let row = |name: &str| {
        let row = view.rows.iter().find(|r| r.link.name == name);
        row.expect("a row").clone()
    };
    let clk = row("clk");
    assert_eq!(clk.link.how, LaneHow::CaseFolded);
    assert_eq!(clk.link.net.as_deref(), Some("CLK"));
    let hold = row("hold_n");
    assert_eq!(hold.link.how, LaneHow::Ambiguous);
    assert_eq!(hold.link.net, None);
    let names: Vec<&str> = hold.candidates.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["HOLD_N", "Hold_N"]);
    assert_eq!(row("WP_N").link.how, LaneHow::None);
    assert_eq!(view.rows.len(), 4, "the spacer has no row");
}

#[test]
fn an_ambiguous_lane_is_not_bound_until_a_net_is_picked() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    let _ = lanes_view(&mut app);
    assert_eq!(bindings(&app).len(), 1, "showing the rows binds nothing");

    let diagram = diagram_id();
    lane(&mut app, TimingLaneMsg::PickToggled { diagram, lane: 1 });
    assert_eq!(lanes_view(&mut app).open, Some(1), "its list is open");
    let picked = TimingLaneMsg::NetPicked {
        diagram,
        lane: 1,
        net: Some("HOLD_N".to_string()),
    };
    lane(&mut app, picked);
    assert!(bindings(&app).contains(&(1, "hold_n".into(), "HOLD_N".into())));
    let view = lanes_view(&mut app);
    assert_eq!(view.open, None, "a pick closes the list");
    let hold = view.rows.iter().find(|r| r.link.lane == 1).expect("row");
    assert_eq!(hold.link.how, LaneHow::Bound);

    undo(&mut app);
    assert_eq!(bindings(&app).len(), 1, "one undo step");
}

#[test]
fn a_stale_binding_is_shown_stale_and_keep_for_rewrites_it_in_place() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    let view = lanes_view(&mut app);
    let dq2 = view.rows.iter().find(|r| r.link.lane == 3).expect("DQ2");
    assert_eq!(dq2.link.stale_as.as_deref(), Some("DATA2"));
    assert_eq!(dq2.link.net.as_deref(), Some("D2"), "kept, not moved");

    lane(
        &mut app,
        TimingLaneMsg::NameKept {
            diagram: diagram_id(),
            lane: 3,
        },
    );
    assert_eq!(bindings(&app), [(3, "DQ2".into(), "D2".into())]);
    let view = lanes_view(&mut app);
    let dq2 = view.rows.iter().find(|r| r.link.lane == 3).expect("DQ2");
    assert_eq!(dq2.link.stale_as, None);

    undo(&mut app);
    assert_eq!(
        bindings(&app),
        [(3, "DATA2".into(), "D2".into())],
        "one undo step"
    );
}

/// A lane pick is an edit: a Source draft typed before it is written
/// first, and both the typed source and the binding are on the sheet.
#[test]
fn a_pending_source_draft_is_written_before_a_lane_pick() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    let typed = LANES.replace("spi-read", "spi-read-2");
    panel(&mut app, TimingPanelMsg::SourceActed(Action::SelectAll));
    let paste = Edit::Paste(Arc::new(typed.clone()));
    panel(&mut app, TimingPanelMsg::SourceActed(Action::Edit(paste)));
    assert_eq!(diagram(&app).source, LANES, "still a draft");

    let picked = TimingLaneMsg::NetPicked {
        diagram: diagram_id(),
        lane: 1,
        net: Some("HOLD_N".to_string()),
    };
    lane(&mut app, picked);
    assert_eq!(diagram(&app).source, typed, "the draft was written");
    assert!(bindings(&app).contains(&(1, "hold_n".into(), "HOLD_N".into())));
}

#[test]
fn picking_auto_removes_the_binding() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    let picked = TimingLaneMsg::NetPicked {
        diagram: diagram_id(),
        lane: 3,
        net: None,
    };
    lane(&mut app, picked);
    assert!(bindings(&app).is_empty());
}

#[test]
fn bind_timing_lane_headless_binds_and_unbinds_in_one_step_each() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_in(dir.path());
    let document = format!("document={}", path.display());
    let uuid = format!("id={}", diagram_id());

    let bind = |app: &mut Signex, rest: &[&str]| {
        let mut operands = vec![document.as_str(), uuid.as_str()];
        operands.extend_from_slice(rest);
        run(app, "bind_timing_lane", &operands)
    };

    let answer = answered(bind(&mut app, &["lane=4", "net=WP"]));
    assert_eq!(answer["changed"], true);
    assert!(bindings(&app).contains(&(4, "WP_N".into(), "WP".into())));
    undo(&mut app);
    assert_eq!(bindings(&app).len(), 1);

    let answer = answered(bind(&mut app, &["lane=3"]));
    assert_eq!(answer["bindings"].as_array().map(Vec::len), Some(0));

    let refused = bind(&mut app, &["lane=9", "net=X"]);
    let is_refused = matches!(refused, CommandOutcome::Disabled { .. });
    assert!(is_refused, "{refused:?}");
}

/// #3575: a net no sheet of the design names is refused, saying which;
/// nothing is bound and no undo step is made.
#[test]
fn bind_timing_lane_refuses_a_net_the_design_lacks() {
    use signex_i18n::RenderTranslatable as _;
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_in(dir.path());
    let document = format!("document={}", path.display());
    let uuid = format!("id={}", diagram_id());
    let before = bindings(&app);
    let revision = |app: &Signex| {
        app.document_state
            .active_engine()
            .expect("engine")
            .revision()
    };
    let at = revision(&app);

    let operands = [document.as_str(), uuid.as_str(), "lane=0", "net=NOPE"];
    let refused = run(&mut app, "bind_timing_lane", &operands);
    let CommandOutcome::Disabled { reason } = &refused else {
        panic!("not refused: {refused:?}");
    };
    let reason = reason.render_en_us();
    assert!(reason.contains("NOPE"), "{reason}");
    assert!(reason.contains("is not a net of this design"), "{reason}");
    assert_eq!(bindings(&app), before);
    assert_eq!(revision(&app), at, "no undo step");

    // A net of the design binds; a lane the diagram lacks is still refused
    // for the lane, with a known net.
    let operands = [document.as_str(), uuid.as_str(), "lane=0", "net=CLK"];
    let answer = answered(run(&mut app, "bind_timing_lane", &operands));
    assert_eq!(answer["changed"], true);
    let operands = [document.as_str(), uuid.as_str(), "lane=9", "net=CLK"];
    let refused = run(&mut app, "bind_timing_lane", &operands);
    let CommandOutcome::Disabled { reason } = &refused else {
        panic!("not refused: {refused:?}");
    };
    assert!(
        !reason.render_en_us().contains("is not a net"),
        "{refused:?}"
    );
}

/// The two Properties routes take a net the design lacks, which
/// `bind_timing_lane` refuses above: a pick that went stale while its list
/// was open still binds, and Keep keeps the net the lane has.
#[test]
fn a_pick_and_keep_accept_a_net_the_design_lacks() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_with_dq2_on(dir.path(), "GONE");
    let names = app.document_state.lane_net_names(&path);
    assert!(names.is_complete(), "every sheet is known");
    assert!(!names.contains("GONE") && !names.contains("NOPE"));

    let kept = TimingLaneMsg::NameKept {
        diagram: diagram_id(),
        lane: 3,
    };
    lane(&mut app, kept);
    assert_eq!(bindings(&app), [(3, "DQ2".into(), "GONE".into())]);

    let picked = TimingLaneMsg::NetPicked {
        diagram: diagram_id(),
        lane: 0,
        net: Some("NOPE".to_string()),
    };
    lane(&mut app, picked);
    assert!(bindings(&app).contains(&(0, "clk".into(), "NOPE".into())));
}

#[test]
fn query_timing_diagrams_answers_each_lane_with_its_net_and_how() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_in(dir.path());
    let document = format!("document={}", path.display());
    let answer = answered(run(&mut app, "query_timing_diagrams", &[&document]));
    let diagrams = answer["diagrams"].as_array().expect("a list");
    assert_eq!(diagrams.len(), 1);
    let d = &diagrams[0];
    assert_eq!(d["id"], diagram_id().to_string());
    assert_eq!(d["name"], "spi-read", "named by its head text");
    assert_eq!(d["kind"], "signal");
    assert!(d["error"].is_null());
    let lanes = d["lanes"].as_array().expect("lanes");
    let how = |name: &str| {
        let lane = lanes.iter().find(|l| l["name"] == name).expect("lane");
        let how = lane["how"].as_str().unwrap().to_string();
        (how, lane["net"].clone())
    };
    assert_eq!(how("clk"), ("case_folded".into(), serde_json::json!("CLK")));
    assert_eq!(how("hold_n").0, "ambiguous");
    assert_eq!(how("DQ2"), ("bound".into(), serde_json::json!("D2")));
    assert_eq!(how("WP_N"), ("none".into(), serde_json::Value::Null));
    let dq2 = lanes.iter().find(|l| l["name"] == "DQ2").expect("DQ2");
    assert_eq!(dq2["stale_as"], "DATA2");
    assert_eq!(dq2["index"], 3, "spacers count");
}

/// #3575 item 8: Esc closes the open Template ▾ list first and goes no
/// further, so the diagram stays selected.
#[test]
fn esc_closes_the_template_list_before_the_canvas() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, _path) = app_in(dir.path());
    app.ui_state.first_run_tour_open = false;
    app.document_view.dock.show_panel(PanelKind::Properties);
    panel(&mut app, TimingPanelMsg::TemplateToggled);
    let is_open = |app: &Signex| app.document_view.panel_ctx.annotation.timing.template_open;
    assert!(is_open(&app));
    assert!(
        app.timing_template_escape().is_some(),
        "the list claims Esc"
    );

    let esc = crate::app::InputMsg::EscapePressed { window: None };
    let _ = app.update(Message::Input(esc));
    assert!(!is_open(&app), "Esc closed the list");
    let selected = &app.interaction_state.active_canvas().selected;
    assert_eq!(selected.len(), 1, "the diagram stays selected");
    assert!(
        app.timing_template_escape().is_none(),
        "the next Esc goes on"
    );
}

/// Run every task `app` owes, the drawings included.
fn settle(app: &mut Signex) {
    let task = app.update(Message::noop());
    TaskDriver::new()
        .settle(app, task)
        .expect("the tasks settle");
}

/// The `timing_lane_unmatched` findings ERC raises on the sheet at `path`.
fn erc_lanes(app: &Signex, path: &Path) -> usize {
    let engine = app.document_state.engines.get(path).expect("engine");
    let found = signex_erc::run(engine.document());
    (found.iter())
        .filter(|v| v.rule == RuleKind::TimingLaneUnmatched)
        .count()
}

/// #3575 item 10: a stored source that does not read has no lanes
/// anywhere, though the canvas still shows its last good drawing greyed.
/// Properties marks the error and lists none, as ERC, the query and
/// `bind_timing_lane` see none.
#[test]
fn a_source_that_does_not_read_has_no_lanes_anywhere() {
    let dir = tempfile::tempdir().expect("tempdir");
    let (mut app, path) = app_in(dir.path());
    settle(&mut app);
    assert!(app.shown_timing_drawing(&path, diagram_id()).is_some());
    assert_eq!(lanes_view(&mut app).rows.len(), 4, "lanes while it reads");
    assert!(erc_lanes(&app, &path) > 0, "WP_N matches no net");

    let broken = r#"{ signal: [ { name: "clk" "#;
    panel(&mut app, TimingPanelMsg::SourceActed(Action::SelectAll));
    let paste = Edit::Paste(Arc::new(broken.to_string()));
    panel(&mut app, TimingPanelMsg::SourceActed(Action::Edit(paste)));
    panel(&mut app, TimingPanelMsg::SourceCommitted);
    settle(&mut app);
    assert_eq!(diagram(&app).source, broken);
    let shown = app.shown_timing_drawing(&path, diagram_id());
    assert!(shown.is_some(), "the canvas keeps the last good drawing");

    let view = lanes_view(&mut app);
    assert!(view.rows.is_empty(), "Properties lists no lanes");
    let timing = &app.document_view.panel_ctx.annotation.timing;
    let facts = &timing.source.as_ref().expect("the field").facts;
    assert!(facts.error.is_some(), "Properties marks the error");

    assert_eq!(erc_lanes(&app, &path), 0, "ERC reads no lanes");

    let document = format!("document={}", path.display());
    let answer = answered(run(&mut app, "query_timing_diagrams", &[&document]));
    let d = &answer["diagrams"][0];
    assert!(!d["error"].is_null(), "the query names the error");
    assert_eq!(d["lanes"].as_array().map(Vec::len), Some(0));

    let uuid = format!("id={}", diagram_id());
    let refused = run(&mut app, "bind_timing_lane", &[&document, &uuid, "lane=4"]);
    let is_refused = matches!(refused, CommandOutcome::Disabled { .. });
    assert!(is_refused, "{refused:?}");
}
