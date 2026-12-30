//! #3575 item 4, review finding S4: a binding counts as missing only while
//! the nets of every sheet of the project are known. While a closed sheet
//! is not read yet the binding stays bound, a bind is accepted, and the
//! query and Properties say the net was not checked; once it is read
//! (#3626) its nets count. Two sheets on disk: `top` holds the diagram,
//! its lane CS bound to SPI_CS, a net only `child` names. Rules:
//! `docs/architecture/snxsch-timing-diagram.md`, "Lanes and nets".

use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use signex_net::LaneHow;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{
    LaneBinding, Point, SchDrawing, SchTimingDiagram, SchematicSheet, SelectedItem, SelectedKind,
};
use uuid::Uuid;

use super::tests_lanes::{answered, run};
use crate::app::command::CommandOutcome;
use crate::app::handlers::menu::export::tests::{app_workspace, sheet_with_net};
use crate::app::{Message, Signex};
use crate::panels::LaneRowView;
use crate::task_driver::TaskDriver;

const CS: &str = r#"{ signal: [
  { name: "CS", wave: "1.0." },
  { name: "SEL", wave: "1.0." }
], head: { text: "chip-select" } }"#;

pub(super) fn diagram_id() -> Uuid {
    Uuid::from_u128(0x3575_0004)
}

pub(super) fn binding(lane: u32, lane_name: &str, net: &str) -> LaneBinding {
    LaneBinding {
        lane,
        lane_name: lane_name.into(),
        net: net.into(),
        unknown: Default::default(),
    }
}

pub(super) struct Scope {
    pub(super) app: Signex,
    pub(super) top: PathBuf,
    pub(super) child: PathBuf,
    _dir: tempfile::TempDir,
}

pub(super) fn write(dir: &Path, name: &str, sheet: SchematicSheet) -> PathBuf {
    let path = dir.join(name);
    let text = SnxSchematic::new(sheet).write_string().expect("encode");
    std::fs::write(&path, text).expect("write sheet");
    path
}

pub(super) fn settle(app: &mut Signex, task: iced::Task<Message>) {
    TaskDriver::new()
        .settle(app, task)
        .expect("the tasks settle");
}

/// The project open with both sheets, `top` in view; lane CS (0) bound to
/// SPI_CS, plus `more` bindings.
pub(super) fn scope_with(more: Vec<LaneBinding>) -> Scope {
    let _ = crate::diagnostics::init_logging();
    let dir = tempfile::tempdir().expect("tempdir");
    let mut diagram = SchTimingDiagram::new(
        diagram_id(),
        Point::new(100.0, 100.0),
        CS.to_string(),
        [0.0, 0.0],
    );
    diagram.bindings.push(binding(0, "CS", "SPI_CS"));
    diagram.bindings.extend(more);
    let mut top = sheet_with_net("R1", "SCK", &["child.snxsch"]);
    top.drawings.push(SchDrawing::TimingDiagram(diagram));
    let top = write(dir.path(), "top.snxsch", top);
    let child = write(
        dir.path(),
        "child.snxsch",
        sheet_with_net("R2", "SPI_CS", &[]),
    );
    let mut app = app_workspace(
        &dir.path().to_string_lossy(),
        &["top.snxsch", "child.snxsch"],
    );
    for path in [&child, &top] {
        assert!(app.open_or_focus_sheet_path(path.clone()), "open {path:?}");
    }
    settle(&mut app, iced::Task::none());
    Scope {
        app,
        top,
        child,
        _dir: dir,
    }
}

impl Scope {
    /// Close `child`'s tab, as the person's close does, and let the update
    /// after it read the closed sheet's nets (#3626).
    pub(super) fn close_child(&mut self) {
        let task = self.close_child_unread();
        settle(&mut self.app, task);
        self.read_scope();
    }

    /// Close `child`'s tab and run nothing after it: no update ran, so its
    /// nets are not read yet. The close's own task is returned unrun.
    pub(super) fn close_child_unread(&mut self) -> iced::Task<Message> {
        let tabs = &self.app.document_state.tabs;
        let index = tabs.iter().position(|tab| tab.path == self.child);
        let task = (self.app).close_tab_parking_dirty(index.expect("child's tab"));
        let engines = &self.app.document_state.engines;
        assert!(!engines.contains_key(&self.child), "child is closed");
        assert!(engines.contains_key(&self.top), "top stays open");
        task
    }

    /// One update, and every task it starts run to the end.
    pub(super) fn read_scope(&mut self) {
        let task = self.app.update(Message::noop());
        settle(&mut self.app, task);
    }

    pub(super) fn query(&mut self) -> Value {
        let document = format!("document={}", self.top.display());
        answered(run(&mut self.app, "query_timing_diagrams", &[&document]))
    }

    /// The query's lane named `name`.
    pub(super) fn lane(&mut self, name: &str) -> Value {
        let answer = self.query();
        let lanes = answer["diagrams"][0]["lanes"].as_array().expect("lanes");
        lanes
            .iter()
            .find(|l| l["name"] == name)
            .cloned()
            .expect("lane")
    }

    /// Properties ▸ Lanes and nets: the row of lane `lane`.
    pub(super) fn row(&mut self, lane: u32) -> LaneRowView {
        let app = &mut self.app;
        app.interaction_state.active_canvas_mut().selected =
            vec![SelectedItem::new(diagram_id(), SelectedKind::Drawing)];
        app.update_selection_info();
        app.refresh_panel_ctx();
        let view = app.document_view.panel_ctx.annotation.timing_lanes.clone();
        let view = view.expect("Lanes and nets");
        let row = view.rows.iter().find(|r| r.link.lane == lane);
        row.cloned().expect("a row")
    }

    /// The canvas cross-probe's link of lane `lane`.
    pub(super) fn probe(&self, lane: u32) -> signex_net::LaneLink {
        let engine = self.app.document_state.engines.get(&self.top);
        let sheet = engine.expect("top").document();
        let diagram = sheet.timing_diagrams().next().expect("diagram");
        let (_, links) = self.app.timing_lane_links(&self.top, diagram);
        links.into_iter().find(|l| l.lane == lane).expect("a link")
    }

    pub(super) fn bind(&mut self, lane: &str, net: &str) -> CommandOutcome {
        let document = format!("document={}", self.top.display());
        let id = format!("id={}", diagram_id());
        let operands = [document.as_str(), id.as_str(), lane, net];
        run(&mut self.app, "bind_timing_lane", &operands)
    }

    pub(super) fn bindings(&self) -> Vec<(u32, String, String)> {
        let engine = self.app.document_state.engines.get(&self.top);
        let sheet = engine.expect("top").document();
        let diagram = sheet.timing_diagrams().next().expect("diagram");
        (diagram.bindings.iter())
            .map(|b| (b.lane, b.lane_name.clone(), b.net.clone()))
            .collect()
    }
}

pub(super) fn how_and_net(lane: &Value) -> (String, Value) {
    (
        lane["how"].as_str().expect("how").to_string(),
        lane["net"].clone(),
    )
}

/// Closing a child sheet never flips a binding: CS stays bound to SPI_CS
/// in the query, Properties and the cross-probe. Until the closed sheet is
/// read the query says the net was not checked, with one project sheet
/// closed; once it is read (#3626) SPI_CS is checked against it.
#[test]
fn closing_a_child_sheet_never_flips_a_binding() {
    let mut s = scope_with(Vec::new());
    let cs = s.lane("CS");
    assert_eq!(how_and_net(&cs), ("bound".into(), json!("SPI_CS")));
    assert!(cs["not_checked"].is_null(), "checked: every sheet is open");
    assert_eq!(s.row(0).link.how, LaneHow::Bound);

    let close = s.close_child_unread();
    let cs = s.lane("CS");
    assert_eq!(
        how_and_net(&cs),
        ("bound".into(), json!("SPI_CS")),
        "the query keeps it bound"
    );
    let said = cs["not_checked"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase();
    assert!(said.contains("not checked"), "the query says so: {cs}");
    assert!(said.contains("1 project sheet"), "names the count: {cs}");
    assert_eq!(s.query()["closed_project_sheets"], 1);

    let row = s.row(0);
    assert_eq!(row.link.how, LaneHow::Bound, "Properties keeps it bound");
    assert_eq!(row.link.net.as_deref(), Some("SPI_CS"));
    assert_eq!(row.link.missing_net, None);
    let probe = s.probe(0);
    assert_eq!(probe.how, LaneHow::Bound, "the cross-probe keeps it bound");
    assert!(probe.is_on("SPI_CS"));

    settle(&mut s.app, close);
    s.read_scope();
    let cs = s.lane("CS");
    assert_eq!(how_and_net(&cs), ("bound".into(), json!("SPI_CS")));
    assert!(cs["not_checked"].is_null(), "checked: {cs}");
    assert_eq!(s.query()["closed_project_sheets"], 0);
    let row = s.row(0);
    assert_eq!(row.link.how, LaneHow::Bound, "Properties keeps it bound");
    assert!(!row.link.unchecked, "and checked");
    let probe = s.probe(0);
    assert_eq!(probe.how, LaneHow::Bound, "the cross-probe keeps it bound");
    assert!(probe.is_on("SPI_CS"));
}

/// The reason a net was not checked stands in the lane it is about, in
/// English, and in no other; every key of a lane and of the answer is there.
#[test]
fn the_query_writes_the_reason_into_the_lane_that_was_not_checked() {
    use signex_i18n::RenderTranslatable as _;
    let mut s = scope_with(Vec::new());
    let _close = s.close_child_unread();
    let why = signex_i18n::Translatable::new(signex_i18n::ids::TIMING_LANES_NOT_CHECKED)
        .arg("count", 1_usize)
        .render_en_us();
    let mut answer = s.query();
    let mut diagram = answer["diagrams"][0].take();
    assert_eq!(
        diagram["lanes"].take(),
        json!([
            {
                "index": 0,
                "name": "CS",
                "net": "SPI_CS",
                "how": "bound",
                "candidates": [],
                "stale_as": null,
                "not_checked": why,
            },
            {
                "index": 1,
                "name": "SEL",
                "net": null,
                "how": "none",
                "candidates": [],
                "stale_as": null,
                "not_checked": null,
            },
        ])
    );
    // The frame is `tests_frame`'s matter.
    assert!(diagram["size_mm"].take().is_array());
    assert_eq!(
        diagram,
        json!({
            "id": diagram_id().to_string(),
            "name": "chip-select",
            "kind": "signal",
            "position": [100.0, 100.0],
            "rotation": 0,
            "scale_percent": 100,
            "size_mm": null,
            "locked": false,
            "error": null,
            "warnings": [],
            "lanes": null,
            "bindings": [{ "lane": 0, "lane_name": "CS", "net": "SPI_CS" }],
        })
    );
    assert_eq!(
        answer,
        json!({
            "document": s.top.display().to_string(),
            "closed_project_sheets": 1,
            "diagrams": [null],
        })
    );
}

/// `bind_timing_lane` to a net only a closed sheet names is accepted: it
/// is a net of the design (#3626 reads the closed sheet).
#[test]
fn bind_timing_lane_accepts_a_net_only_a_closed_sheet_names() {
    let mut s = scope_with(Vec::new());
    s.close_child();
    let outcome = s.bind("lane=1", "net=SPI_CS");
    assert!(
        matches!(outcome, CommandOutcome::Answered(_)),
        "accepted: {outcome:?}"
    );
    assert!(s.bindings().contains(&(1, "SEL".into(), "SPI_CS".into())));
    assert_eq!(
        how_and_net(&s.lane("SEL")),
        ("bound".into(), json!("SPI_CS"))
    );
}

/// With every project sheet open the scope is the whole design: a binding
/// to a net no sheet names is unmatched, checked, and a bind to it is
/// refused (#3575 item 4, decision K1, kept).
#[test]
fn with_every_sheet_open_a_missing_net_is_unmatched_and_refused() {
    use signex_i18n::RenderTranslatable as _;
    let mut s = scope_with(vec![binding(1, "SEL", "GONE")]);
    let sel = s.lane("SEL");
    assert_eq!(how_and_net(&sel), ("none".into(), Value::Null));
    assert!(sel["not_checked"].is_null(), "checked: every sheet is open");
    let row = s.row(1);
    assert_eq!(row.link.how, LaneHow::None);
    assert_eq!(row.link.missing_net.as_deref(), Some("GONE"));
    assert_eq!(
        how_and_net(&s.lane("CS")),
        ("bound".into(), json!("SPI_CS"))
    );

    let before = s.bindings();
    let refused = s.bind("lane=0", "net=NOPE");
    let CommandOutcome::Disabled { reason } = &refused else {
        panic!("not refused: {refused:?}");
    };
    let reason = reason.render_en_us();
    assert!(reason.contains("is not a net of this design"), "{reason}");
    assert_eq!(s.bindings(), before, "nothing was bound");
}

/// Properties says why a bound net was not checked, with the count of
/// closed project sheets not read yet, and says nothing while every sheet
/// is open or once the closed one is read (#3626).
#[test]
fn properties_says_a_binding_was_not_checked_while_a_sheet_is_closed() {
    use signex_i18n::RenderTranslatable as _;
    let mut s = scope_with(Vec::new());
    let said = |s: &mut Scope| {
        let row = s.row(0);
        let ctx = &s.app.document_view.panel_ctx.annotation;
        let view = ctx.timing_lanes.as_ref().expect("Lanes and nets");
        (
            view.closed_sheets,
            view.not_checked(&row).map(|t| t.render_en_us()),
        )
    };
    assert_eq!(said(&mut s), (0, None), "checked: every sheet is open");

    let close = s.close_child_unread();
    let (closed, line) = said(&mut s);
    assert_eq!(closed, 1);
    let line = line.expect("Properties says so");
    let line = line.replace(['\u{2068}', '\u{2069}'], "");
    assert_eq!(line, "Not checked: 1 project sheet is closed");

    settle(&mut s.app, close);
    s.read_scope();
    assert_eq!(said(&mut s), (0, None), "checked on the read child");
}
