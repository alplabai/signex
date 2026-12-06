//! #3522 W6, mockup #m231: the lane ↔ net cross-probe both ways, end to
//! end on a two-sheet project on disk. `root` holds R1 on the global net
//! SCK and a timing diagram with lanes SCK and MISO; `other` holds R2 on
//! SCK. Hovering a lane previews its net, clicking a lane of the selected
//! diagram highlights it on every sheet and on the board, and a
//! highlighted net lights the lanes that stand for it.

use std::path::PathBuf;
use std::sync::Arc;

use serde_json::json;
use signex_erc::{ErcConfig, RuleKind};
use signex_net::LaneHow;
use signex_output::timing::TimingPlacement;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{
    InstancePath, LaneBinding, Point, SchDrawing, SchTimingDiagram, SchematicSheet, SelectedItem,
    SelectedKind, Symbol,
};
use uuid::Uuid;

use crate::app::handlers::menu::export::tests::{app_workspace, sheet_with_net};
use crate::app::mutation_gateway::MutationOutcome;
use crate::app::state::net_nav::NetHighlight;
use crate::app::{Message, NetNavMsg, Signex, UiMsg};
use crate::canvas::CanvasEvent;
use crate::task_driver::TaskDriver;

const SPI: &str = r#"{ signal: [
  { name: "SCK", wave: "p..." },
  { name: "MISO", wave: "x=x." },
  { name: "DATA3", wave: "x=x." },
  { name: "GND", wave: "0..." }
], head: { text: "spi-read" } }"#;

fn diagram_id() -> Uuid {
    Uuid::from_u128(0x3522_0006)
}

struct Probe {
    app: Signex,
    root: PathBuf,
    other: PathBuf,
    dir: tempfile::TempDir,
}

fn write(dir: &std::path::Path, name: &str, sheet: SchematicSheet) -> PathBuf {
    let path = dir.join(name);
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(&path, text).expect("write sheet");
    path
}

/// Send `msg` and run every task it starts, the drawings included.
fn send(app: &mut Signex, msg: Message) {
    let task = app.update(msg);
    TaskDriver::new()
        .settle(app, task)
        .expect("the tasks settle");
}

fn probe() -> Probe {
    probe_with(sheet_with_net("R2", "SCK", &[]))
}

/// The project with `other` as its second sheet.
fn probe_with(other: SchematicSheet) -> Probe {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut root = sheet_with_net("R1", "SCK", &["other.snxsch"]);
    root.drawings
        .push(SchDrawing::TimingDiagram(SchTimingDiagram::new(
            diagram_id(),
            Point::new(100.0, 100.0),
            SPI.to_string(),
            [0.0, 0.0],
        )));
    let root = write(dir.path(), "root.snxsch", root);
    let other = write(dir.path(), "other.snxsch", other);
    let mut app = app_workspace(
        &dir.path().to_string_lossy(),
        &["root.snxsch", "other.snxsch"],
    );
    for path in [&other, &root] {
        assert!(app.open_or_focus_sheet_path(path.clone()), "open {path:?}");
    }
    send(&mut app, Message::noop());
    app.settle_net_index_blocking();
    Probe {
        app,
        root,
        other,
        dir,
    }
}

impl Probe {
    fn root_sheet(&self) -> &SchematicSheet {
        let engines = &self.app.document_state.engines;
        engines.get(&self.root).expect("root").document()
    }

    fn diagram(&self) -> SchTimingDiagram {
        let mut diagrams = self.root_sheet().timing_diagrams();
        diagrams.next().cloned().expect("diagram")
    }

    /// The centre of lane `lane`'s band on the sheet.
    fn lane_point(&self, lane: u32) -> (f64, f64) {
        let drawn = self.app.shown_timing_drawing(&self.root, diagram_id());
        let drawn = drawn.expect("drawn");
        let size = (drawn.drawing.width_mm, drawn.drawing.height_mm);
        let placement = TimingPlacement::of(&self.diagram(), size);
        let band = drawn.lanes.iter().find(|l| l.index == lane).expect("lane");
        let [x, y] = placement.to_sheet(band.centre());
        (x, y)
    }

    fn hover(&mut self, (x, y): (f64, f64)) {
        let at = CanvasEvent::CursorAt {
            x: x as f32,
            y: y as f32,
            zoom_pct: 100.0,
        };
        send(&mut self.app, Message::CanvasEvent(at));
    }

    fn select_diagram(&mut self) {
        self.app.interaction_state.active_canvas_mut().selected =
            vec![SelectedItem::new(diagram_id(), SelectedKind::Drawing)];
    }

    fn bright(&self) -> Option<std::collections::HashSet<Uuid>> {
        let canvas = self.app.interaction_state.active_canvas();
        canvas.net_highlight().cloned()
    }

    /// R1's wire on root, on SCK.
    fn root_wire(&self) -> Uuid {
        self.root_sheet().wires[0].uuid
    }

    fn line(&self) -> String {
        let probe = &self.app.ui_state.timing.probe;
        probe.line.clone().expect("a probe line")
    }

    fn lit(&self) -> Vec<u32> {
        let renders = &self.app.ui_state.timing.renders;
        renders.marks().lit(&self.root, diagram_id()).to_vec()
    }
}

#[test]
fn hovering_a_lane_lights_its_net() {
    let mut p = probe();
    assert_eq!(p.bright(), None, "nothing is highlighted yet");
    let sck = p.lane_point(0);
    p.hover(sck);

    let preview = p.app.document_view.net_nav.lane_preview.as_ref();
    assert_eq!(preview.map(|h| h.name.as_str()), Some("SCK"));
    let bright = p.bright().expect("the preview draws like the highlight");
    assert!(bright.contains(&p.root_wire()), "R1's wire is bright");
    let line = p.line();
    assert!(line.starts_with("SCK lane ↔ net SCK"), "{line}");
    assert!(line.contains("R1"), "the line names the pins: {line}");
    let marks = p.app.ui_state.timing.renders.marks();
    assert_eq!(marks.hovered(), Some(&(p.root.clone(), diagram_id(), 0)));
    assert_eq!(marks.hovered_on(&p.other, diagram_id()), None, "per sheet");
    let nav = &p.app.document_view.net_nav;
    assert!(nav.highlight.is_none(), "a hover is no click");

    // Off the diagram the preview and the line go.
    p.hover((5.0, 5.0));
    assert!(p.app.document_view.net_nav.lane_preview.is_none());
    assert_eq!(p.bright(), None);
    assert!(p.app.ui_state.timing.probe.line.is_none());
}

#[test]
fn a_lane_with_no_net_previews_nothing_and_says_so() {
    let mut p = probe();
    let miso = p.lane_point(1);
    p.hover(miso);
    assert!(p.app.document_view.net_nav.lane_preview.is_none());
    assert_eq!(p.line(), "Lane MISO matches no net");
}

#[test]
fn clicking_a_lane_highlights_the_net_on_every_sheet_and_the_board() {
    let mut p = probe();
    let board: signex_types::pcb::PcbBoard = serde_json::from_value(json!({
        "uuid": Uuid::from_u128(1),
        "setup": {"grid_size": 0.5, "trace_width": 0.2, "clearance": 0.2},
        "nets": [{"number": 1, "name": "MISO"}, {"number": 2, "name": "SCK"}]
    }))
    .expect("a board");
    let board_path = p.dir.path().join("board.snxpcb");
    p.app.document_state.projects[0].data.pcb_file = Some("board.snxpcb".to_string());
    p.app
        .open_pcb_tab_behind(board_path.clone(), "board".into(), board);
    p.app.settle_net_index_blocking();
    let cross_select = &p.app.interaction_state.cross_select;
    assert!(cross_select.enabled, "on by default");

    // A click on a diagram that is not selected selects as always.
    let (x, y) = p.lane_point(0);
    assert!(p.app.timing_lane_clicked(x, y).is_none());

    p.select_diagram();
    send(
        &mut p.app,
        Message::CanvasEvent(CanvasEvent::Clicked {
            world_x: x,
            world_y: y,
        }),
    );
    p.app.settle_net_index_blocking();

    let highlight = p.app.document_view.net_nav.highlight.as_ref();
    let highlight = highlight.expect("highlighted");
    assert_eq!(highlight.name, "SCK");
    let sheets: std::collections::HashSet<&PathBuf> =
        highlight.elements.keys().map(|(path, _)| path).collect();
    let both = sheets.contains(&p.root) && sheets.contains(&p.other);
    assert!(both, "{sheets:?}");
    let board_lit = p.app.interaction_state.pcb_query.net_highlight.as_ref();
    assert!(
        board_lit.is_some_and(|h| h.path == board_path && h.net == 2 && h.name == "SCK"),
        "{board_lit:?}"
    );
    let selected = &p.app.interaction_state.active_canvas().selected;
    assert_eq!(selected.len(), 1, "the click kept the diagram selected");
}

#[test]
fn with_cross_select_off_a_lane_click_leaves_the_board() {
    let mut p = probe();
    p.app.interaction_state.cross_select.enabled = false;
    p.select_diagram();
    let (x, y) = p.lane_point(0);
    let _ = p.app.timing_lane_clicked(x, y);
    assert!(p.app.document_view.net_nav.highlight.is_some());
    assert!(p.app.interaction_state.pcb_query.net_highlight.is_none());
}

#[test]
fn highlighting_a_net_lights_its_lanes() {
    let mut p = probe();
    assert!(p.lit().is_empty());
    let label = {
        let engine = p.app.document_state.engines.get(&p.root).expect("root");
        engine.document().labels[0].uuid
    };
    p.app.interaction_state.active_canvas_mut().selected =
        vec![SelectedItem::new(label, SelectedKind::Label)];
    let _ = p.app.update(Message::Ui(UiMsg::NetNav(
        NetNavMsg::RelatedNetHighlightRequested,
    )));
    p.app.settle_net_index_blocking();
    p.app.interaction_state.active_canvas_mut().selected.clear();
    send(&mut p.app, Message::noop());
    assert_eq!(p.lit(), [0], "the SCK lane, not MISO");

    send(
        &mut p.app,
        Message::Ui(UiMsg::NetNav(NetNavMsg::HighlightClearRequested)),
    );
    assert!(p.lit().is_empty(), "a cleared highlight lights nothing");
}

#[test]
fn a_bound_lane_follows_its_bus_member() {
    // The bus D[0..3] on the other sheet: a binding to a net the design
    // lacks is unmatched (#3575), so D3 must be a member of the project.
    let mut other = sheet_with_net("R2", "SCK", &[]);
    other.labels.push(signex_types::schematic::Label::new(
        "D[0..3]",
        Point::new(0.0, 20.0),
        signex_types::schematic::LabelType::Net,
    ));
    let mut p = probe_with(other);
    let bound = SchTimingDiagram {
        bindings: vec![LaneBinding {
            lane: 2,
            lane_name: "DATA3".into(),
            net: "D3".into(),
            unknown: Default::default(),
        }],
        ..p.diagram()
    };
    let command = signex_engine::Command::UpdateSchDrawing {
        drawing: SchDrawing::TimingDiagram(bound),
    };
    let (outcome, _) = (p.app).apply_engine_commands_reporting(vec![command], true, true);
    assert_ne!(outcome, MutationOutcome::Failed);
    let project = p.app.document_state.projects[0].id;
    let anchor = signex_net::NetAnchor::new(
        signex_net::SheetKey::new("root.snxsch"),
        Uuid::nil(),
        InstancePath::root(),
    );
    p.app.document_view.net_nav.highlight = Some(NetHighlight {
        project,
        name: "D3".into(),
        anchor,
        cursor: None,
        elements: Default::default(),
    });
    p.app.sync_timing_lane_marks();
    assert_eq!(p.lit(), [2], "DATA3 stands for the bus member D3");
}

impl Probe {
    /// Store `bindings` on the diagram as one edit; no drawing task runs.
    fn bind(&mut self, bindings: Vec<LaneBinding>) {
        let bound = SchTimingDiagram {
            bindings,
            ..self.diagram()
        };
        let command = signex_engine::Command::UpdateSchDrawing {
            drawing: SchDrawing::TimingDiagram(bound),
        };
        let (outcome, _) = (self.app).apply_engine_commands_reporting(vec![command], true, true);
        assert_ne!(outcome, MutationOutcome::Failed);
    }

    /// Hold the highlight on `net` of the project.
    fn highlight(&mut self, net: &str) {
        let project = self.app.document_state.projects[0].id;
        let anchor = signex_net::NetAnchor::new(
            signex_net::SheetKey::new("root.snxsch"),
            Uuid::nil(),
            InstancePath::root(),
        );
        self.app.document_view.net_nav.highlight = Some(NetHighlight {
            project,
            name: net.into(),
            anchor,
            cursor: None,
            elements: Default::default(),
        });
    }
}

/// #3575 item 11: a binding edit while a highlight is held moves the lit
/// lanes with it. The edit leaves the source, the drawing and the caption
/// as they were, so only the sheet's revision in `lit_stamp` says the
/// lanes must be worked out again.
#[test]
fn a_binding_edit_under_a_held_highlight_moves_the_lit_lanes() {
    let mut p = probe();
    p.highlight("SCK");
    p.app.sync_timing_lane_marks();
    assert_eq!(p.lit(), [0], "the SCK lane, not MISO");
    assert!(
        !p.app.sync_timing_lane_marks(),
        "a second sync with nothing changed changes no mark"
    );

    p.bind(vec![LaneBinding {
        lane: 1,
        lane_name: "MISO".into(),
        net: "SCK".into(),
        unknown: Default::default(),
    }]);
    p.app.sync_timing_lane_marks();
    assert_eq!(p.lit(), [0, 1], "MISO now stands for SCK and lights too");
    assert!(!p.app.sync_timing_lane_marks());

    p.bind(Vec::new());
    p.app.sync_timing_lane_marks();
    assert_eq!(p.lit(), [0], "the binding gone, MISO goes dark again");
}

/// One input builder (`signex_net::sheet_lane_nets`) feeds both: a lane
/// named after a net only a power port names, on another sheet of the
/// project, links in Properties and raises nothing in ERC, as the ERC run
/// passes the project's names.
#[test]
fn a_lane_named_after_a_power_net_links_the_same_in_erc_and_properties() {
    let mut other = sheet_with_net("R2", "SCK", &[]);
    other.symbols.push(Symbol {
        uuid: Uuid::from_u128(77),
        lib_id: "power:GND".into(),
        is_power: true,
        value: "GND".into(),
        ..Default::default()
    });
    let mut p = probe_with(other);
    p.select_diagram();
    p.app.update_selection_info();
    p.app.refresh_panel_ctx();
    let annotation = &p.app.document_view.panel_ctx.annotation;
    let view = annotation.timing_lanes.clone().expect("Lanes and nets");
    let gnd = view.rows.iter().find(|r| r.link.name == "GND");
    let gnd = gnd.expect("GND");
    assert_eq!(gnd.link.how, LaneHow::Exact);

    let engines = &p.app.document_state.engines;
    let sheets = engines.values().map(signex_engine::Engine::document);
    let names = Arc::new(signex_net::project_lane_nets(sheets));
    let config = ErcConfig::default().with_project_net_names(names);
    let found = signex_erc::run_with_config(p.root_sheet(), &config);
    let unmatched: Vec<&str> = (found.iter())
        .filter(|v| v.rule == RuleKind::TimingLaneUnmatched)
        .map(|v| v.message.as_str())
        .collect();
    assert!(unmatched.contains(&"Lane MISO of spi-read matches no net"));
    let gnd_found = unmatched.iter().any(|m| m.starts_with("Lane GND "));
    assert!(!gnd_found, "{unmatched:?}");
}
