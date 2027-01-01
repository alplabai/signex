//! The ERC results with `DocumentState::erc` as their one source (#4198): the
//! panel rows, the canvas markers, the harness rows and the stale-result
//! guards after a full run, a live check, a tab switch, an edit, a clear and
//! a project close, each driven through `update`. The ignored probes ask
//! open questions about behaviour a person expects; they are run on their
//! own. The last section covers the rest of #4198's "Done when": no run yet,
//! a run with zero findings, a late result after a project close or switch
//! or a Clear, and the panel against `check_erc`.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use signex_erc::{LocationSpace, RuleKind, Severity, Violation};
use signex_i18n::RenderTranslatable as _;
use signex_types::check::Finding;
use signex_types::format::SnxSchematic;
use signex_types::schematic::{
    ChildSheet, FillType, HarnessConnector, HarnessEntry, HarnessWire, Label, LabelType, Point,
    SchematicSheet, SelectedItem, SelectedKind, SheetPin, Wire,
};
use uuid::Uuid;

use super::LiveErcMsg;
use super::erc_page_frame_tests::run_erc;
use crate::app::command::{CommandArgs, CommandOutcome};
use crate::app::handlers::document_files::restore_commit_tests::collect_messages;
use crate::app::handlers::menu::export::tests::{add_project, app_workspace};
use crate::app::state::{ProjectId, WindowKind};
use crate::app::{
    EditMsg, ErcMsg, Message, ProjectCloseChoice, ProjectMsg, Signex, UiMsg, WindowMsg,
};
use crate::diagnostics::DiagnosticLevel;
use crate::dock::DockMessage;
use crate::keymap::AppCommandId;
use crate::menu_bar::MenuMessage;
use crate::panels::{ErcDiagnosticEntry, ErcWaiverMsg, HarnessPanelMsg, PanelMsg};
use crate::tab_bar::TabMessage;

/// Two open sheets of one project, `a` in view. `a` holds the dangling wires
/// `kept` and `spare`, `b` the dangling wire `other`. Nothing has run.
struct Rig {
    _dir: tempfile::TempDir,
    app: Signex,
    a: PathBuf,
    b: PathBuf,
    kept: Uuid,
    spare: Uuid,
    other: Uuid,
}

fn wire(from: (f64, f64), to: (f64, f64)) -> Wire {
    Wire {
        uuid: Uuid::now_v7(),
        start: Point::new(from.0, from.1),
        end: Point::new(to.0, to.1),
        ..Default::default()
    }
}

fn sheet_of(wires: &[&Wire]) -> SchematicSheet {
    let mut sheet = SchematicSheet {
        uuid: Uuid::now_v7(),
        ..Default::default()
    };
    sheet.wires.extend(wires.iter().map(|w| (*w).clone()));
    sheet
}

fn rig() -> Rig {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().to_string_lossy().into_owned();
    let mut app = app_workspace(&root, &["a.snxsch", "b.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    let kept = wire((0.0, 50.0), (10.0, 50.0));
    let spare = wire((100.0, 0.0), (110.0, 0.0));
    let other = wire((20.0, 80.0), (30.0, 80.0));
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    app.open_schematic_tab(a.clone(), "a".into(), sheet_of(&[&kept, &spare]));
    app.open_schematic_tab(b.clone(), "b".into(), sheet_of(&[&other]));
    let mut rig = Rig {
        _dir: dir,
        app,
        a,
        b,
        kept: kept.uuid,
        spare: spare.uuid,
        other: other.uuid,
    };
    rig.select_tab(rig.a.clone());
    assert_eq!(
        rig.app.document_state.active_path.as_deref(),
        Some(rig.a.as_path()),
        "a is in view"
    );
    rig
}

impl Rig {
    fn select_tab(&mut self, path: PathBuf) {
        let index = (self.app.document_state.tabs.iter())
            .position(|t| t.path == path)
            .expect("the sheet's tab");
        let window_id = self.app.ui_state.main_window_id.expect("main window");
        let msg = TabMessage::Select(index);
        let _ = self.app.update(Message::Tab { window_id, msg });
    }

    /// Select `wire` on the sheet in view and press Delete.
    fn delete_wire(&mut self, wire: Uuid) {
        self.app.interaction_state.active_canvas_mut().selected =
            vec![SelectedItem::new(wire, SelectedKind::Wire)];
        let _ = self.app.update(Message::Edit(EditMsg::DeleteSelected));
    }

    fn undo(&mut self) {
        let _ = self.app.update(Message::Edit(EditMsg::Undo));
    }

    /// Turn the live ERC preference on, as its toggle does. The preference
    /// write it returns is dropped unrun.
    fn live_on(&mut self) {
        if !self.app.ui_state.live_erc.enabled {
            let _write = self
                .app
                .update(Message::Erc(ErcMsg::Live(LiveErcMsg::Toggled)));
        }
        assert!(self.app.ui_state.live_erc.is_active(), "live ERC is on");
    }

    /// The owed wait ends, and the live check it starts lands.
    fn live_check(&mut self) {
        for message in self.live_check_out() {
            let _ = self.app.update(message);
        }
    }

    /// The owed wait ends and the live check it starts goes out: what it
    /// will bring back, not yet landed.
    fn live_check_out(&mut self) -> Vec<Message> {
        let token = (self.app.ui_state.live_erc.pending()).expect("an edit owes a live check");
        let elapsed = LiveErcMsg::DebounceElapsed(token);
        let task = self.app.update(Message::Erc(ErcMsg::Live(elapsed)));
        let messages = collect_messages(task);
        assert!(!messages.is_empty(), "the wait started a check");
        messages
    }

    fn clear(&mut self) {
        let msg = DockMessage::Panel(PanelMsg::ClearErc);
        let _ = self.app.update(Message::Dock(msg));
    }

    /// Undock the tab at `path` and let its window open.
    fn undock(&mut self, path: PathBuf) -> iced::window::Id {
        let index = (self.app.document_state.tabs.iter())
            .position(|t| t.path == path)
            .expect("the sheet's tab");
        let before: HashSet<iced::window::Id> = self.app.ui_state.windows.keys().copied().collect();
        let _ = self
            .app
            .update(Message::Window(WindowMsg::UndockTab(index)));
        let id = *(self.app.ui_state.windows.keys())
            .find(|id| !before.contains(id))
            .expect("an undocked window");
        let opened = WindowMsg::UndockedTabOpened { path, id };
        let _ = self.app.update(Message::Window(opened));
        id
    }

    /// Close the rig's project, as File > Close Project does, with its sheets.
    fn close_the_project(&mut self) {
        let project_id = self.app.document_state.projects[0].id;
        let _ = self.app.update(Message::Menu(MenuMessage::CloseProject));
        let result = self.app.resolve_sheet_refs_blocking();
        let resolved = ProjectMsg::CloseRefsResolved { project_id, result };
        let _ = self.app.update(Message::Project(resolved));
        assert!(
            self.app.document_state.projects.is_empty(),
            "the project closed"
        );
        let open = |p: &PathBuf| (self.app.document_state.tabs.iter()).any(|t| &t.path == p);
        assert!(
            !open(&self.a) && !open(&self.b),
            "its sheets closed with it"
        );
    }

    /// The findings the core holds for the sheet at `path`.
    fn filed(&self, path: &Path) -> &[Violation] {
        (self.app.document_state.erc.violations_by_path.get(path))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// The main ERC panel's rows.
    fn rows(&self) -> &[ErcDiagnosticEntry] {
        &self.app.document_view.panel_ctx.erc_diagnostics
    }

    fn rows_on(&self, path: &Path) -> usize {
        self.rows().iter().filter(|r| r.sheet_path == path).count()
    }

    /// The canvas markers in view, as sorted points.
    fn markers(&self) -> Vec<(f64, f64)> {
        let canvas = self.app.interaction_state.active_canvas();
        sorted(canvas.erc_markers.iter().map(|m| (m.x, m.y)))
    }

    /// The points of the findings filed for `path` that `keep` holds and
    /// that sit in that sheet's own space, sorted.
    fn drawable(&self, path: &Path, keep: impl Fn(&Violation) -> bool) -> Vec<(f64, f64)> {
        let in_sheet = |v: &&Violation| {
            matches!(
                v.location_space,
                LocationSpace::ThisSheet | LocationSpace::Net
            )
        };
        let points = (self.filed(path).iter())
            .filter(in_sheet)
            .filter(|v| keep(v))
            .map(|v| (v.location.x, v.location.y));
        sorted(points)
    }
}

fn sorted(points: impl Iterator<Item = (f64, f64)>) -> Vec<(f64, f64)> {
    let mut points: Vec<(f64, f64)> = points.collect();
    points.sort_by(|p, q| p.partial_cmp(q).expect("finite points"));
    points
}

fn involves(v: &Violation, wire: Uuid) -> bool {
    [v.primary, v.peer].iter().flatten().any(|o| o.uuid == wire)
}

fn row_on(row: &ErcDiagnosticEntry, wire: Uuid) -> bool {
    row.select.is_some_and(|o| o.uuid == wire)
}

#[test]
fn a_full_run_files_both_sheets_lists_both_in_the_panel_and_marks_only_the_sheet_in_view() {
    let mut rig = rig();
    run_erc(&mut rig.app);

    let (a, b) = (&rig.a, &rig.b);
    assert!(rig.filed(a).iter().any(|v| involves(v, rig.kept)));
    assert!(rig.filed(a).iter().any(|v| involves(v, rig.spare)));
    assert!(rig.filed(b).iter().any(|v| involves(v, rig.other)));

    let app = &rig.app;
    assert_eq!(rig.rows(), app.build_erc_diagnostic_entries().as_slice());
    assert_eq!(rig.rows_on(a), rig.filed(a).len(), "every finding of a");
    assert_eq!(rig.rows_on(b), rig.filed(b).len(), "every finding of b");

    assert!(!rig.markers().is_empty());
    assert_eq!(rig.markers(), rig.drawable(a, |_| true), "a's alone");

    let erc = &app.document_state.erc;
    assert!(!erc.running);
    assert_eq!(erc.epoch, app.document_state.sheet_edit_epoch);
    assert!(!app.erc_results_stale());
    let panel = &app.document_view.panel_ctx;
    assert!(panel.erc_ran);
    assert!(!panel.erc_running);
    assert!(!panel.erc_results_stale);
}

#[test]
fn a_run_overtaken_by_a_newer_run_is_dropped_and_only_the_newer_run_lands() {
    let mut rig = rig();
    let first = rig.app.update(Message::Erc(ErcMsg::Run));
    let second = rig.app.update(Message::Erc(ErcMsg::Run));

    for message in collect_messages(first) {
        let _ = rig.app.update(message);
    }
    assert!(rig.app.document_state.erc.running, "the newer run is out");
    assert!(rig.app.document_state.erc.violations_by_path.is_empty());
    assert!(rig.rows().is_empty());
    assert!(rig.markers().is_empty());
    assert!(rig.app.document_view.panel_ctx.erc_running);

    for message in collect_messages(second) {
        let _ = rig.app.update(message);
    }
    assert!(!rig.app.document_state.erc.running);
    assert!(!rig.filed(&rig.a).is_empty());
    assert_eq!(rig.rows_on(&rig.a), rig.filed(&rig.a).len());
    assert_eq!(rig.markers(), rig.drawable(&rig.a, |_| true));
    assert!(!rig.app.document_view.panel_ctx.erc_running);
}

#[test]
fn a_live_check_files_a_restored_wire_on_the_sheet_in_view_and_leaves_the_results_stale() {
    let mut rig = rig();
    rig.delete_wire(rig.spare);
    rig.live_on();
    run_erc(&mut rig.app);
    assert!(
        !rig.filed(&rig.a).iter().any(|v| involves(v, rig.spare)),
        "the run read a without the spare wire"
    );
    let generation = rig.app.document_state.erc.generation;

    rig.undo();
    rig.live_check();

    let a = &rig.a;
    assert!(rig.filed(a).iter().any(|v| involves(v, rig.spare)), "filed");
    assert!(
        rig.filed(a).iter().any(|v| involves(v, rig.kept)),
        "the run's findings outside the edit stay"
    );
    assert!(!rig.filed(&rig.b).is_empty(), "b keeps its findings");

    let app = &rig.app;
    assert_eq!(rig.rows(), app.build_erc_diagnostic_entries().as_slice());
    assert!(rig.rows().iter().any(|r| row_on(r, rig.spare)));
    assert_eq!(rig.rows_on(a), rig.filed(a).len());
    assert_eq!(rig.markers(), rig.drawable(a, |_| true));
    let spare = rig.drawable(a, |v| involves(v, rig.spare));
    assert!(!spare.is_empty(), "the spare wire's findings are drawable");
    let markers = rig.markers();
    assert!(spare.iter().all(|p| markers.contains(p)), "and drawn");

    let erc = &app.document_state.erc;
    assert_eq!(
        erc.generation, generation,
        "a live check takes no run token"
    );
    assert!(!erc.running);
    assert!(app.erc_results_stale(), "the undo is past the run's epoch");
    assert!(app.document_view.panel_ctx.erc_results_stale);
    assert!(app.document_view.panel_ctx.erc_ran);
}

#[test]
fn a_tab_switch_moves_the_markers_to_the_new_sheet_and_keeps_the_rows_and_the_flags() {
    let mut rig = rig();
    run_erc(&mut rig.app);
    let rows = rig.rows().to_vec();
    let filed = rig.app.document_state.erc.violations_by_path.len();

    rig.select_tab(rig.b.clone());
    assert!(!rig.markers().is_empty());
    assert_eq!(rig.markers(), rig.drawable(&rig.b, |_| true), "b's alone");
    assert_eq!(rig.rows(), rows.as_slice(), "the panel lists every sheet");
    assert_eq!(rig.app.document_state.erc.violations_by_path.len(), filed);
    assert!(!rig.app.erc_results_stale(), "a tab switch is no edit");
    assert!(!rig.app.document_view.panel_ctx.erc_results_stale);
    assert!(rig.app.document_view.panel_ctx.erc_ran);

    rig.select_tab(rig.a.clone());
    assert_eq!(rig.markers(), rig.drawable(&rig.a, |_| true), "a's again");
    assert_eq!(rig.rows(), rows.as_slice());
}

#[test]
fn deleting_a_flagged_wire_drops_its_rows_and_markers_keeps_the_cache_and_marks_the_results_stale()
{
    let mut rig = rig();
    run_erc(&mut rig.app);
    let filed = rig.filed(&rig.a).len();
    let rows_on_b = rig.rows_on(&rig.b);
    assert!(rig.rows().iter().any(|r| row_on(r, rig.kept)));

    rig.delete_wire(rig.kept);

    let (a, kept) = (&rig.a, rig.kept);
    assert_eq!(rig.filed(a).len(), filed, "the cache keeps every finding");
    let app = &rig.app;
    assert_eq!(rig.rows(), app.build_erc_diagnostic_entries().as_slice());
    assert!(!rig.rows().iter().any(|r| row_on(r, kept)), "its rows went");
    let left = rig.filed(a).iter().filter(|v| !involves(v, kept)).count();
    assert_eq!(rig.rows_on(a), left);
    assert_eq!(rig.rows_on(&rig.b), rows_on_b, "b's rows stay");
    assert_eq!(rig.markers(), rig.drawable(a, |v| !involves(v, kept)));

    assert!(app.erc_results_stale());
    assert!(app.document_view.panel_ctx.erc_results_stale);
    assert!(!app.document_state.erc.running);
}

#[test]
fn clearing_empties_the_cache_the_rows_and_the_markers_and_resets_the_flags() {
    let mut rig = rig();
    run_erc(&mut rig.app);
    rig.delete_wire(rig.kept);
    assert!(rig.app.erc_results_stale());

    rig.clear();

    let app = &rig.app;
    assert!(app.document_state.erc.violations_by_path.is_empty());
    assert!(rig.rows().is_empty());
    assert!(rig.markers().is_empty());
    assert!(!app.document_state.erc.running);
    assert!(!app.erc_results_stale());
    let panel = &app.document_view.panel_ctx;
    assert!(!panel.erc_ran);
    assert!(!panel.erc_results_stale);
    assert!(!panel.erc_running);
}

#[test]
fn clearing_while_a_run_is_out_refuses_that_runs_result() {
    let mut rig = rig();
    let run = rig.app.update(Message::Erc(ErcMsg::Run));
    assert!(rig.app.document_state.erc.running);

    rig.clear();
    assert!(!rig.app.document_state.erc.running);
    for message in collect_messages(run) {
        let _ = rig.app.update(message);
    }

    assert!(rig.app.document_state.erc.violations_by_path.is_empty());
    assert!(rig.rows().is_empty());
    assert!(rig.markers().is_empty());
    assert!(!rig.app.document_view.panel_ctx.erc_ran);
}

#[test]
#[ignore = "probe: candidate 3 of the ERC map; expected to fail if the disagreement is real"]
fn a_detached_erc_panel_shows_a_live_check_result() {
    let mut rig = rig();
    rig.delete_wire(rig.spare);
    rig.live_on();
    run_erc(&mut rig.app);
    let window = rig.undock(rig.b.clone());
    assert!(
        (rig.app.document_view.window_panel_ctx).contains_key(&window),
        "the window keeps a panel context of its own"
    );

    rig.undo();
    rig.live_check();

    let main = rig.rows();
    assert!(main.iter().any(|r| row_on(r, rig.spare)), "main lists it");
    let detached = &rig.app.panel_ctx_for(window).erc_diagnostics;
    assert_eq!(detached.as_slice(), main, "the window lists what main does");
}

#[test]
#[ignore = "probe: candidate 4 of the ERC map; expected to fail if the disagreement is real"]
fn clearing_erc_results_leaves_no_rule_set_or_waiver_facts_for_the_report() {
    use signex_output::erc_report::ErcReportWaiverStatus;
    let mut rig = rig();
    run_erc(&mut rig.app);
    let kept = rig.kept;
    waive_a_finding_on(&mut rig, kept);
    run_erc(&mut rig.app);

    let erc = &rig.app.document_state.erc;
    assert!(erc.rule_set.is_some(), "the run's rule set");
    assert!(!erc.waived_findings.is_empty(), "the run's waiver fact");
    let report = (rig.app).erc_report_options(signex_output::ErcReportFormat::Text);
    assert!(report.rule_set.is_some());
    assert_eq!(report.waivers.len(), 1, "the waiver is exported");
    assert_eq!(report.waivers[0].status, ErcReportWaiverStatus::Active);
    assert!(report.waivers[0].waived_count > 0, "with the run's count");

    rig.clear();

    let erc = &rig.app.document_state.erc;
    assert!(erc.rule_set.is_none(), "the cleared run's rule set");
    assert!(erc.waived_hidden.is_empty());
    assert!(erc.waived_findings.is_empty());
    assert!(erc.lapsed_waivers.is_empty());
    let report = (rig.app).erc_report_options(signex_output::ErcReportFormat::Text);
    assert!(report.violations.is_none(), "the report says not run");
    assert!(report.rule_set.is_none(), "no header from a cleared run");
    assert_eq!(
        report.waivers.len(),
        1,
        "the project still holds the waiver"
    );
    let waiver = &report.waivers[0];
    assert_ne!(waiver.status, ErcReportWaiverStatus::Active, "no run fact");
    assert_eq!(waiver.waived_count, 0, "it hid nothing since the clear");
}

/// Waive one finding on `object` as the ERC panel does: Waive, a reason, the
/// author, Confirm, each through `update`.
fn waive_a_finding_on(rig: &mut Rig, object: Uuid) {
    let row = (rig.rows().iter())
        .find(|r| row_on(r, object) && r.waiver_key.is_some())
        .cloned()
        .expect("a waivable row on the object");
    let started = ErcWaiverMsg::Started {
        key: row.waiver_key.expect("waivable"),
        message: row.message,
        sheet: row.sheet_path,
    };
    let reason = iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Paste(
        std::sync::Arc::new("checked by hand".into()),
    ));
    let msgs = [
        PanelMsg::ErcWaiver(started),
        PanelMsg::ErcWaiver(ErcWaiverMsg::ReasonActed(reason)),
        PanelMsg::WaiverIdentityResolved(Some("A. Designer".into())),
        PanelMsg::ErcWaiver(ErcWaiverMsg::Confirmed),
    ];
    for msg in msgs {
        let _ = rig.app.update(Message::Dock(DockMessage::Panel(msg)));
    }
    assert!(
        rig.app.ui_state.erc_waive_draft.is_none(),
        "the form closed"
    );
}

#[test]
fn closing_the_project_leaves_no_findings_of_its_sheets() {
    let mut rig = rig();
    run_erc(&mut rig.app);
    assert!(!rig.rows().is_empty());
    rig.close_the_project();

    let cache = &rig.app.document_state.erc.violations_by_path;
    assert!(!cache.contains_key(&rig.a), "a's findings went");
    assert!(!cache.contains_key(&rig.b), "b's findings went");
    assert!(rig.rows().is_empty(), "the panel lists nothing");
    assert!(!rig.app.document_view.panel_ctx.erc_ran);
}

// ---- Q3: an edit in a detached window and the main window's harness rows ----

fn connector(ty: &str, at: Point, names: &[&str]) -> HarnessConnector {
    HarnessConnector {
        uuid: Uuid::now_v7(),
        harness_type: ty.into(),
        position: at,
        width: 10.16,
        entry_pitch: 2.54,
        rotation: 0.0,
        entries: (names.iter())
            .map(|n| HarnessEntry {
                uuid: Uuid::now_v7(),
                name: (*n).into(),
            })
            .collect(),
        locked: false,
    }
}

fn harness_wire(from: Point, to: Point) -> HarnessWire {
    HarnessWire {
        uuid: Uuid::now_v7(),
        start: from,
        end: to,
        locked: false,
    }
}

/// On `sheet`, a connector of `names` at `at` whose harness runs to the
/// typed entry `ty` of the sheet symbol `child` (name, file). Its id.
fn harness_to_child(
    sheet: &mut SchematicSheet,
    ty: &str,
    names: &[&str],
    at: Point,
    child: (&str, &str),
) -> Uuid {
    let c = connector(ty, at, names);
    let symbol_at = Point::new(at.x + 50.0, at.y);
    let to = Point::new(symbol_at.x, symbol_at.y + 10.0);
    sheet.harness.wires.push(harness_wire(c.tip_point(), to));
    let pin = SheetPin {
        uuid: Uuid::now_v7(),
        name: ty.into(),
        direction: String::new(),
        position: to,
        rotation: 0.0,
        auto_generated: false,
        user_moved: false,
        font: Default::default(),
    };
    sheet.harness.entry_types.insert(pin.uuid, ty.into());
    sheet.child_sheets.push(ChildSheet {
        uuid: Uuid::now_v7(),
        name: child.0.into(),
        filename: child.1.into(),
        position: symbol_at,
        size: (20.0, 20.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![pin],
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    });
    let id = c.uuid;
    sheet.harness.connectors.push(c);
    id
}

/// On `sheet`, the port `ty` at `port` on a harness to a connector of `names`.
fn port_to_connector(sheet: &mut SchematicSheet, ty: &str, names: &[&str], port: Point) {
    let c = connector(ty, Point::new(port.x + 25.0, port.y + 5.0), names);
    sheet.harness.wires.push(harness_wire(port, c.tip_point()));
    sheet
        .labels
        .push(Label::new(ty, port, LabelType::Hierarchical));
    sheet.harness.connectors.push(c);
}

/// `a -> b -> c`, `a` and `b` open with `a` in view, `c` only on disk. Each
/// parent's connector has `CS` where its child's port expects another name,
/// so a run finds a far-side entry mismatch on `a` and one on `b`. `b` also
/// holds a loose wire. In the returned rig `kept` is `a`'s connector, `spare`
/// `b`'s loose wire and `other` `b`'s connector.
fn harness_rig() -> Rig {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().to_string_lossy().into_owned();
    let mut app = app_workspace(&root, &["a.snxsch", "b.snxsch", "c.snxsch"]);
    app.ui_state.first_run_tour_open = false;

    let mut c = sheet_of(&[]);
    port_to_connector(&mut c, "I2C_BUS", &["SDA", "CS_X"], Point::new(5.0, 5.0));
    let text = SnxSchematic::new(c).write_string().expect("serialize");
    std::fs::write(dir.path().join("c.snxsch"), text).expect("write c");

    let loose = wire((150.0, 150.0), (160.0, 150.0));
    let mut b = sheet_of(&[&loose]);
    port_to_connector(&mut b, "SPI_BUS", &["SCK", "CS_ADC"], Point::new(5.0, 5.0));
    let b_connector = harness_to_child(
        &mut b,
        "I2C_BUS",
        &["SDA", "CS"],
        Point::new(10.0, 100.0),
        ("c", "c.snxsch"),
    );

    let mut a = sheet_of(&[]);
    let a_connector = harness_to_child(
        &mut a,
        "SPI_BUS",
        &["SCK", "CS"],
        Point::new(10.0, 10.0),
        ("b", "b.snxsch"),
    );

    let (a_path, b_path) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    app.open_schematic_tab(a_path.clone(), "a".into(), a);
    app.open_schematic_tab(b_path.clone(), "b".into(), b);
    let mut rig = Rig {
        _dir: dir,
        app,
        a: a_path,
        b: b_path,
        kept: a_connector,
        spare: loose.uuid,
        other: b_connector,
    };
    rig.select_tab(rig.a.clone());
    rig
}

fn far_mismatch(v: &Violation) -> bool {
    v.builtin_kind() == Some(RuleKind::HarnessEntryMismatch)
        && v.tag.as_deref().is_some_and(|t| t.starts_with("far:"))
}

/// The main window's Harness panel, built again for its selection.
fn rebuild_main_harness_panel(app: &mut Signex) {
    let msg = PanelMsg::Harness(HarnessPanelMsg::DefinitionsClosed);
    let _ = app.update(Message::Dock(DockMessage::Panel(msg)));
}

/// #4198 (Hakan, 2026-12-22): each view is filled from its own sheet. The
/// main Harness panel follows the main sheet `a`; the detached window's
/// canvas follows `b`, which the edit changed.
#[test]
fn the_main_windows_harness_rows_stay_on_its_sheet_after_an_edit_in_a_detached_window() {
    let mut rig = harness_rig();
    let (connector_a, loose_b) = (rig.kept, rig.spare);
    run_erc(&mut rig.app);
    assert!(rig.filed(&rig.a).iter().any(far_mismatch), "a's mismatch");
    assert!(rig.filed(&rig.b).iter().any(far_mismatch), "b's mismatch");

    // The main window's Harness panel shows a's connector and its rows.
    rig.app.interaction_state.canvas.selected = vec![SelectedItem::new(
        connector_a,
        SelectedKind::HarnessConnector,
    )];
    rig.app.update_selection_info();
    rebuild_main_harness_panel(&mut rig.app);
    let panel = &rig.app.document_view.panel_ctx.harness;
    assert_eq!(panel.connector.as_ref().map(|c| c.uuid), Some(connector_a));
    let rows_of_a = panel.mismatches.clone();
    assert!(!rows_of_a.is_empty(), "a's rows, from a's findings");

    let window = rig.undock(rig.b.clone());
    let a_revision = rig.app.document_state.engines[&rig.a].revision();
    let slot = (rig.app.interaction_state.canvases.get_mut(&window)).expect("b's canvas");
    slot.selected = vec![SelectedItem::new(loose_b, SelectedKind::Wire)];
    let msg = MenuMessage::command("delete_selection");
    let _ = rig
        .app
        .update(Message::Ui(UiMsg::MenuInWindow { window, msg }));

    let app = &rig.app;
    let shows_b = matches!(
        app.ui_state.windows.get(&window),
        Some(WindowKind::UndockedTab { path, .. }) if path == &rig.b
    );
    assert!(shows_b, "b is detached");
    let b_wires = &app.document_state.engines[&rig.b].document().wires;
    assert!(b_wires.iter().all(|w| w.uuid != loose_b), "the edit hit b");
    assert_eq!(
        app.document_state.engines[&rig.a].revision(),
        a_revision,
        "and left a alone"
    );
    let main_tab = app.document_state.tabs.get(app.document_state.active_tab);
    assert_eq!(main_tab.map(|t| &t.path), Some(&rig.a), "a is main's tab");
    assert_eq!(app.document_state.active_path.as_ref(), Some(&rig.a));

    rebuild_main_harness_panel(&mut rig.app);
    let panel = &rig.app.document_view.panel_ctx.harness;
    assert_eq!(panel.connector.as_ref().map(|c| c.uuid), Some(connector_a));
    assert_eq!(
        panel.mismatches, rows_of_a,
        "a's rows come from a's findings"
    );

    let in_window = &rig.app.interaction_state.canvases[&window].erc_markers;
    let in_window = sorted(in_window.iter().map(|m| (m.x, m.y)));
    assert!(!in_window.is_empty());
    assert_eq!(in_window, rig.drawable(&rig.b, |v| !involves(v, loose_b)));
    assert_eq!(rig.markers(), rig.drawable(&rig.a, |_| true), "main: a's");
}

/// #4198: a drag in the detached `b` runs on the window's canvas without
/// moving the main window off its tab `a` (`CanvasEventInWindow`). The
/// markers the edit refills are `b`'s; main keeps `a`'s.
#[test]
fn a_drag_in_a_detached_window_refills_its_markers_from_its_own_sheet() {
    let mut rig = rig();
    let other = rig.other;
    let window = rig.undock(rig.b.clone());
    run_erc(&mut rig.app);
    let of_a = rig.drawable(&rig.a, |_| true);
    let of_b = rig.drawable(&rig.b, |_| true);
    assert_ne!(of_a, of_b, "the fixture: a and b are marked apart");
    assert!(!of_a.is_empty(), "a's markers");
    assert!(!of_b.is_empty(), "b's markers");
    assert_eq!(window_markers(&rig, window), of_b, "b's in b's window");

    let b_revision = rig.app.document_state.engines[&rig.b].revision();
    let slot = (rig.app.interaction_state.canvases.get_mut(&window)).expect("b's canvas");
    slot.selected = vec![SelectedItem::new(other, SelectedKind::Wire)];
    let event = crate::canvas::CanvasEvent::MoveSelected {
        dx: 10.0,
        dy: 0.0,
        connections: Default::default(),
    };
    let window_id = window;
    let _ = rig
        .app
        .update(Message::CanvasEventInWindow { window_id, event });

    let app = &rig.app;
    let b_now = app.document_state.engines[&rig.b].revision();
    assert_ne!(b_now, b_revision, "the drag moved b");
    let main_tab = app.document_state.tabs.get(app.document_state.active_tab);
    assert_eq!(main_tab.map(|t| &t.path), Some(&rig.a), "a is main's tab");
    assert_eq!(app.document_state.active_path.as_ref(), Some(&rig.a));
    assert_eq!(window_markers(&rig, window), of_b, "b's, after the drag");
    assert_eq!(rig.markers(), of_a, "main: a's");
}

// ---- #4198 "Done when": no run, zero findings, late results, parity ----

/// Select `connector` on the main canvas, as a click does, and build the
/// main window's Harness panel for it.
fn select_connector(app: &mut Signex, connector: Uuid) {
    app.interaction_state.canvas.selected =
        vec![SelectedItem::new(connector, SelectedKind::HarnessConnector)];
    app.update_selection_info();
    rebuild_main_harness_panel(app);
    let panel = &app.document_view.panel_ctx.harness;
    assert_eq!(panel.connector.as_ref().map(|c| c.uuid), Some(connector));
}

/// Whether the main window's Harness panel lists no far-side mismatch.
fn no_harness_rows(app: &Signex) -> bool {
    app.document_view.panel_ctx.harness.mismatches.is_empty()
}

#[test]
fn before_any_run_no_surface_shows_a_finding_and_nothing_says_a_run_happened() {
    let mut rig = harness_rig();
    let app = &rig.app;
    assert!(app.document_state.erc.violations_by_path.is_empty());
    assert!(app.document_state.erc.rule_set.is_none());
    assert!(rig.rows().is_empty(), "no panel row");
    assert!(rig.markers().is_empty(), "no canvas marker");
    assert!(app.ui_state.validation_panels.erc_checked.is_none());
    assert!(!app.erc_results_stale());
    let panel = &app.document_view.panel_ctx;
    assert!(!panel.erc_ran, "the panel says no run");
    assert!(!panel.erc_running);
    assert!(!panel.erc_results_stale);

    let connector_a = rig.kept;
    select_connector(&mut rig.app, connector_a);
    assert!(no_harness_rows(&rig.app), "no harness row");
}

#[test]
fn a_run_that_finds_nothing_clears_every_surface_and_still_counts_as_a_run() {
    let mut rig = harness_rig();
    let connector_a = rig.kept;
    run_erc(&mut rig.app);
    select_connector(&mut rig.app, connector_a);
    assert!(!no_harness_rows(&rig.app), "the first run's harness rows");
    assert!(!rig.rows().is_empty());
    assert!(!rig.markers().is_empty());

    // The project stores no rules, so this machine's are the ones a run
    // uses: every rule off.
    let project = rig.app.document_state.active_document_project();
    assert!(project.is_some_and(|p| p.data.rules.is_none()));
    let severity = &mut rig.app.document_state.machine_rules.severity;
    for kind in RuleKind::ALL {
        severity.insert(kind, Severity::Off);
    }
    run_erc(&mut rig.app);

    let erc = &rig.app.document_state.erc;
    assert!(!erc.running);
    assert!(
        erc.violations_by_path.values().all(Vec::is_empty),
        "the fixture: with every rule off the run finds nothing"
    );
    assert!(
        erc.violations_by_path.contains_key(&rig.a),
        "the run filed a, with no finding"
    );
    assert!(erc.rule_set.is_some(), "the run's rule set");
    assert!(rig.rows().is_empty(), "no panel row");
    assert!(rig.markers().is_empty(), "no canvas marker");
    let app = &rig.app;
    assert!(!app.erc_results_stale());
    assert!(app.ui_state.validation_panels.erc_checked.is_some());
    let panel = &app.document_view.panel_ctx;
    assert!(panel.erc_ran, "a run with zero findings is a run");
    assert!(!panel.erc_running);
    assert!(!panel.erc_results_stale);

    select_connector(&mut rig.app, connector_a);
    assert!(no_harness_rows(&rig.app), "no harness row");
}

/// What every surface shows after a late result for a project no longer in
/// view: nothing filed, no row, no marker, no run.
fn assert_nothing_landed(rig: &Rig) {
    let cache = &rig.app.document_state.erc.violations_by_path;
    assert!(cache.is_empty(), "the late result was refused");
    assert!(rig.rows().is_empty(), "no panel row");
    assert!(rig.markers().is_empty(), "no canvas marker");
    assert!(!rig.app.document_view.panel_ctx.erc_ran);
}

#[test]
fn a_run_out_when_its_project_closes_lands_nowhere() {
    let mut rig = rig();
    let run = rig.app.update(Message::Erc(ErcMsg::Run));
    assert!(rig.app.document_state.erc.running);

    rig.close_the_project();
    for message in collect_messages(run) {
        let _ = rig.app.update(message);
    }

    assert_nothing_landed(&rig);
}

#[test]
fn a_run_out_when_another_project_comes_into_view_lands_nowhere() {
    let mut rig = rig();
    let run = rig.app.update(Message::Erc(ErcMsg::Run));
    assert!(rig.app.document_state.erc.running);

    let elsewhere = tempfile::tempdir().expect("tempdir");
    bring_another_project_into_view(&mut rig, elsewhere.path());

    for message in collect_messages(run) {
        let _ = rig.app.update(message);
    }

    assert_nothing_landed(&rig);
}

/// A second project in `dir` comes into view with its sheet `x`, a dangling
/// wire.
fn bring_another_project_into_view(rig: &mut Rig, dir: &Path) {
    add_project(&mut rig.app, &dir.to_string_lossy(), &["x.snxsch"]);
    let other = rig.app.document_state.projects[1].id;
    let x = dir.join("x.snxsch");
    let loose = wire((0.0, 0.0), (10.0, 0.0));
    (rig.app).open_schematic_tab(x.clone(), "x".into(), sheet_of(&[&loose]));
    rig.select_tab(x);
    let in_view = rig.app.document_state.active_document_project();
    assert_eq!(in_view.map(|p| p.id), Some(other), "the other project");
}

#[test]
fn a_failed_run_dropped_after_a_project_switch_keeps_its_error_in_messages() {
    // Messages reads the logger's ring; each test process installs its own.
    let _ = crate::diagnostics::init_logging();
    let mut rig = rig();
    let run = rig.app.update(Message::Erc(ErcMsg::Run));
    let elsewhere = tempfile::tempdir().expect("tempdir");
    bring_another_project_into_view(&mut rig, elsewhere.path());
    // The run's own error, unique so that no other test's line matches it.
    let why = format!("ERC worker failed: probe {}", Uuid::now_v7());
    // The run's result is applied in `update`, on this thread.
    let caught = crate::test_scope::OwnLines::begin();

    for message in collect_messages(run) {
        let message = match message {
            Message::Erc(ErcMsg::RunFinished { generation, .. }) => {
                let result = std::sync::Arc::new(Err(why.clone()));
                Message::Erc(ErcMsg::RunFinished { generation, result })
            }
            other => other,
        };
        let _ = rig.app.update(message);
    }

    assert!(!rig.app.document_state.erc.running);
    assert_nothing_landed(&rig);
    let said = caught.lines();
    let lines: Vec<(DiagnosticLevel, &str)> = (said.iter())
        .filter(|e| e.message.contains(why.as_str()))
        .map(|e| (e.level, e.message.as_str()))
        .collect();
    let line = format!("{} {why}", super::erc_run::ERC_RUN_DROPPED_NOTE);
    assert_eq!(
        lines,
        [(DiagnosticLevel::Warning, line.as_str())],
        "one Messages line: the drop, then the run's own error"
    );
}

#[test]
fn a_run_out_while_another_sheet_of_its_project_comes_into_view_still_lands() {
    let mut rig = rig();
    let run = rig.app.update(Message::Erc(ErcMsg::Run));
    rig.select_tab(rig.b.clone());

    for message in collect_messages(run) {
        let _ = rig.app.update(message);
    }

    assert!(!rig.filed(&rig.a).is_empty(), "a filed");
    assert!(!rig.filed(&rig.b).is_empty(), "b filed");
    assert_eq!(
        rig.rows(),
        rig.app.build_erc_diagnostic_entries().as_slice()
    );
    assert_eq!(rig.markers(), rig.drawable(&rig.b, |_| true), "b's");
    assert!(rig.app.document_view.panel_ctx.erc_ran);
}

#[test]
fn clearing_while_a_live_check_is_out_refuses_its_result() {
    let mut rig = rig();
    rig.delete_wire(rig.spare);
    rig.live_on();
    run_erc(&mut rig.app);
    rig.undo();
    let check = rig.live_check_out();

    rig.clear();
    for message in check {
        let _ = rig.app.update(message);
    }

    let cache = &rig.app.document_state.erc.violations_by_path;
    assert!(cache.is_empty(), "the late check filed nothing");
    assert!(rig.rows().is_empty(), "no panel row");
    assert!(rig.markers().is_empty(), "no canvas marker");
    assert!(!rig.app.document_view.panel_ctx.erc_ran);
}

#[test]
fn a_live_check_out_when_its_project_closes_lands_nowhere() {
    let mut rig = rig();
    rig.live_on();
    // A check of every open sheet is owed, as after a template change: no
    // edit, so the project closes without a save prompt.
    rig.app.ui_state.live_erc.recheck_every_sheet();
    let check = rig.live_check_out();

    rig.close_the_project();
    let live = &rig.app.ui_state.live_erc;
    assert!(!live.is_running(), "the close dropped the check out");
    assert!(
        live.pending().is_some(),
        "and owes the open sheets a new one"
    );
    for message in check {
        let _ = rig.app.update(message);
    }

    assert_nothing_landed(&rig);
}

/// Close the project `project_id`, as its row in the project tree does.
fn close_project_of(rig: &mut Rig, project_id: ProjectId) {
    let _ = rig.app.close_project_by_id(project_id, true);
    let result = rig.app.resolve_sheet_refs_blocking();
    let resolved = ProjectMsg::CloseRefsResolved { project_id, result };
    let _ = rig.app.update(Message::Project(resolved));
    let ds = &rig.app.document_state;
    assert!(ds.project_by_id(project_id).is_none(), "the project closed");
}

/// A second project in `dir` whose sheet `b1`, a dangling wire, is open
/// beside the rig's; `a` stays in view. Its id and `b1`'s path.
fn open_a_second_project(rig: &mut Rig, dir: &Path) -> (ProjectId, PathBuf) {
    open_a_project_with(rig, dir, "b1")
}

/// Open a project in `dir` with one open sheet `<name>.snxsch` holding a
/// dangling wire, then bring `a` back into view. Its id and the sheet.
fn open_a_project_with(rig: &mut Rig, dir: &Path, name: &str) -> (ProjectId, PathBuf) {
    let file = format!("{name}.snxsch");
    add_project(&mut rig.app, &dir.to_string_lossy(), &[file.as_str()]);
    let id = (rig.app.document_state.projects.last())
        .expect("the project opened")
        .id;
    let sheet = dir.join(&file);
    let loose = wire((0.0, 0.0), (10.0, 0.0));
    (rig.app).open_schematic_tab(sheet.clone(), name.into(), sheet_of(&[&loose]));
    rig.select_tab(rig.a.clone());
    (id, sheet)
}

/// Every rule off for this machine, so a run finds nothing.
fn turn_every_rule_off(app: &mut Signex) {
    let severity = &mut app.document_state.machine_rules.severity;
    for kind in RuleKind::ALL {
        severity.insert(kind, Severity::Off);
    }
}

/// Whether the ERC report is refused because ERC was not run.
fn report_is_refused(app: &mut Signex) -> bool {
    app.document_view.error_notice = None;
    let _picker = app.update(Message::Menu(MenuMessage::ExportErcReport));
    let notice = app.document_view.error_notice.take();
    notice.is_some_and(|n| n.detail.render_en_us().contains("has not been run"))
}

/// #4387: P's clean run is no result for Q, in the panel or the report, and
/// it is still P's when P comes back into view.
#[test]
fn a_clean_run_of_one_project_is_no_result_for_another() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    turn_every_rule_off(&mut rig.app);
    run_erc(&mut rig.app);
    assert!(rig.rows().is_empty(), "the fixture: P is clean");
    assert!(rig.app.document_view.panel_ctx.erc_ran, "P was run");
    assert!(!report_is_refused(&mut rig.app));

    rig.select_tab(b1);
    let in_view = rig.app.document_state.active_document_project();
    assert_eq!(in_view.map(|p| p.id), Some(other), "Q is in view");
    assert!(!rig.app.document_view.panel_ctx.erc_ran, "Q was not run");
    assert!(report_is_refused(&mut rig.app), "Q has no report");

    rig.select_tab(rig.a.clone());
    assert!(rig.app.document_view.panel_ctx.erc_ran, "P's run is kept");
    assert!(!report_is_refused(&mut rig.app));
}

/// #4387: an undocked window answers for the project of its own sheet, not
/// for the main window's.
#[test]
fn a_window_of_another_project_does_not_take_the_main_windows_clean_run() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (_, b1) = open_a_second_project(&mut rig, elsewhere.path());
    let of_q = rig.undock(b1);
    let of_p = rig.undock(rig.b.clone());
    rig.select_tab(rig.a.clone());
    turn_every_rule_off(&mut rig.app);
    run_erc(&mut rig.app);

    assert!(rig.app.document_view.panel_ctx.erc_ran, "P was run");
    assert!(rig.app.panel_ctx_for(of_p).erc_ran, "a window of P");
    assert!(!rig.app.panel_ctx_for(of_q).erc_ran, "a window of Q");
}

/// #4387: what a live check of P filed, now empty, is no result for Q.
#[test]
fn a_live_check_of_one_project_is_no_result_for_another() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (_, b1) = open_a_second_project(&mut rig, elsewhere.path());
    let a = rig.a.clone();
    rig.app.document_state.file_erc_sheet(a, Vec::new());
    rig.select_tab(b1);

    assert!(!rig.app.document_view.panel_ctx.erc_ran);
    assert!(report_is_refused(&mut rig.app));
}

/// #4387: a board of Q opened in front of P's sheet, with no tab switch, is
/// Q's: P's clean run is no result for it, and Run ERC runs Q.
#[test]
fn a_board_just_opened_does_not_take_another_projects_clean_run() {
    open_a_board_of_q_after_a_clean_run_of_p("q.snxpcb", |app, path, board| {
        app.open_pcb_tab(path, "q".into(), board);
    });
}

/// #4387: the same for a board Q lists in a subfolder.
#[test]
fn a_board_listed_in_a_subfolder_does_not_take_another_projects_clean_run() {
    open_a_board_of_q_after_a_clean_run_of_p("boards/q.snxpcb", |app, path, board| {
        app.open_pcb_tab(path, "q".into(), board);
    });
}

/// #4387: the same for a board closed with unsaved edits and opened again.
#[test]
fn a_parked_board_opened_again_does_not_take_another_projects_clean_run() {
    open_a_board_of_q_after_a_clean_run_of_p("q.snxpcb", |app, path, board| {
        let engine = app.document_state.new_board_engine(&path, board);
        app.document_state.park_pcb_board(path.clone(), engine);
        assert!(app.attach_parked_pcb_tab(path, "q".into()), "it was parked");
    });
}

fn open_a_board_of_q_after_a_clean_run_of_p(
    file: &str,
    open: impl FnOnce(&mut Signex, PathBuf, signex_types::pcb::PcbBoard),
) {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, _) = open_a_second_project(&mut rig, elsewhere.path());
    rig.app.document_state.projects[1].data.pcb_file = Some(file.to_string());
    turn_every_rule_off(&mut rig.app);
    run_erc(&mut rig.app);
    assert!(rig.app.document_view.panel_ctx.erc_ran, "P was run");

    let board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    let path = elsewhere.path().join(file);
    open(&mut rig.app, path, board);
    assert!(!rig.app.document_view.panel_ctx.erc_ran, "Q was not run");
    assert!(report_is_refused(&mut rig.app), "Q has no report");

    run_erc(&mut rig.app);
    assert_eq!(rig.app.document_state.erc.kept_project, Some(other));
    assert!(rig.app.document_view.panel_ctx.erc_ran, "Q was run");
}

/// #4387: with P's board in front and Q the active project, the report of P's
/// run has P's name and waivers. The menu row needs a sheet in view, so a
/// person meets this only when the view moves while the save dialog is open.
#[test]
fn the_report_of_a_board_in_front_is_of_the_boards_project() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, _) = open_a_second_project(&mut rig, elsewhere.path());
    let mut rules = signex_types::project::ProjectRules::default();
    rules.erc_net_waivers.insert(
        "builtin::dangling_wire".into(),
        std::iter::once("OF_P".to_string()).collect(),
    );
    let docs = &mut rig.app.document_state;
    docs.projects[0].data.pcb_file = Some("p.snxpcb".into());
    docs.projects[0].data.rules = Some(rules);
    let path = docs.projects[0].dir().join("p.snxpcb");
    let board = signex_types::project::SetupProfile::Standard
        .pcb(2)
        .new_board();
    rig.app.open_pcb_tab(path, "p".into(), board);
    turn_every_rule_off(&mut rig.app);
    run_erc(&mut rig.app);

    // What File > Open does for a project already loaded.
    rig.app.document_state.active_project = Some(other);

    assert!(!report_is_refused(&mut rig.app), "P was run");
    let name = (rig.app.erc_report_save_target()).file_name("erc-report", "-erc-report", "html");
    assert_eq!(name, "ProjectA-erc-report.html");
    let report = (rig.app).erc_report_options(signex_output::ErcReportFormat::Text);
    assert!(report.violations.is_some(), "P's rows");
    assert_eq!(report.waivers.len(), 1, "P's waiver");
}

/// #4387: a window on a symbol in P's folder, which the project does not
/// list, answers for P as its tab in the main window does.
#[test]
fn a_window_on_a_symbol_of_the_project_keeps_its_run() {
    let mut rig = rig();
    turn_every_rule_off(&mut rig.app);
    run_erc(&mut rig.app);
    let docs = &mut rig.app.document_state;
    let path = docs.projects[0].dir().join("part.snxsym");
    docs.tabs.push(crate::app::TabInfo {
        title: "part".into(),
        path: path.clone(),
        project_id: Some(docs.projects[0].id),
        kind: crate::app::TabKind::SymbolEditor(path.clone()),
    });

    // What `run_in_window` sets for a window on the symbol.
    docs.active_path = Some(path);

    assert!(docs.erc_was_run_here());
}

/// #4387: a run reads the loose open sheets too, so it counts for them; a
/// loose sheet opened after it was not read.
#[test]
fn a_run_counts_for_the_loose_sheets_it_read_and_no_others() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let read = elsewhere.path().join("read.snxsch");
    let later = elsewhere.path().join("later.snxsch");
    (rig.app).open_schematic_tab(read.clone(), "read".into(), sheet_of(&[]));
    rig.select_tab(rig.a.clone());
    turn_every_rule_off(&mut rig.app);
    run_erc(&mut rig.app);
    (rig.app).open_schematic_tab(later.clone(), "later".into(), sheet_of(&[]));

    rig.select_tab(later);
    let in_view = rig.app.document_state.active_document_project();
    assert!(in_view.is_none(), "the fixture: a loose sheet");
    assert!(!rig.app.document_view.panel_ctx.erc_ran, "never read");
    rig.select_tab(read);
    assert!(rig.app.document_view.panel_ctx.erc_ran, "the run read it");
}

#[test]
fn a_run_out_when_another_open_project_closes_files_none_of_its_sheets() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    run_erc(&mut rig.app);
    assert!(!rig.filed(&b1).is_empty(), "the fixture: a run files b1");

    let run = rig.app.update(Message::Erc(ErcMsg::Run));
    close_project_of(&mut rig, other);
    for message in collect_messages(run) {
        let _ = rig.app.update(message);
    }

    assert!(!rig.app.document_state.erc.running);
    assert!(
        !rig.filed(&rig.a).is_empty(),
        "the run of a's project landed"
    );
    let cache = &rig.app.document_state.erc.violations_by_path;
    assert!(!cache.contains_key(&b1), "b1 was not filed again");
    assert!(!rig.app.document_state.erc.page_frames.contains_key(&b1));
    assert!(
        rig.rows().iter().all(|r| r.sheet_path != b1),
        "no row of b1"
    );
}

#[test]
fn closing_the_project_of_the_newest_run_drops_its_rule_set_waiver_facts_and_counts() {
    let mut rig = rig();
    run_erc(&mut rig.app);
    assert!(rig.app.document_state.erc.rule_set.is_some());
    assert!(rig.app.ui_state.validation_panels.erc_checked.is_some());

    rig.close_the_project();

    let erc = &rig.app.document_state.erc;
    assert!(erc.rule_set.is_none(), "no header from the closed project");
    assert!(erc.waived_hidden.is_empty());
    assert!(erc.waived_findings.is_empty());
    assert!(erc.lapsed_waivers.is_empty());
    let checked = &rig.app.ui_state.validation_panels.erc_checked;
    assert!(checked.is_none(), "no clean banner with its counts");
}

/// What the newest kept run says about `sheets`, whole: their findings, the
/// rule set, the waiver facts and the checked counts.
#[derive(Debug, PartialEq)]
struct RunFacts {
    findings: Vec<Vec<Finding>>,
    rule_set: Option<signex_output::ErcReportRuleSet>,
    waived_hidden: std::collections::BTreeMap<(String, String), usize>,
    /// The waived findings as their debug text: they compare only so.
    waived_findings: String,
    lapsed_waivers: std::collections::BTreeSet<(String, Vec<String>)>,
    checked: Option<crate::panels::ErcChecked>,
}

fn run_facts(app: &Signex, sheets: &[&Path]) -> RunFacts {
    let erc = &app.document_state.erc;
    let findings_on = |path: &Path| -> Vec<Finding> {
        let sheet = path.display().to_string();
        let filed = erc.violations_by_path.get(path).expect("filed");
        (filed.iter())
            .map(|v| signex_erc::check::finding(v, &sheet))
            .collect()
    };
    RunFacts {
        findings: sheets.iter().map(|p| findings_on(p)).collect(),
        rule_set: erc.rule_set.clone(),
        waived_hidden: erc.waived_hidden.clone(),
        waived_findings: format!("{:?}", erc.waived_findings),
        lapsed_waivers: erc.lapsed_waivers.clone(),
        checked: app.ui_state.validation_panels.erc_checked,
    }
}

#[test]
fn closing_another_project_leaves_the_newest_runs_findings_rule_set_waiver_facts_and_counts() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    run_erc(&mut rig.app);
    let kept = rig.kept;
    waive_a_finding_on(&mut rig, kept);
    run_erc(&mut rig.app);
    let (a, b) = (rig.a.clone(), rig.b.clone());
    let before = run_facts(&rig.app, &[&a, &b]);
    assert!(before.findings.iter().all(|f| !f.is_empty()), "the fixture");
    assert!(before.rule_set.is_some(), "the fixture: a rule set");
    assert_ne!(before.waived_findings, "[]", "the fixture: a waiver fact");
    assert!(before.checked.is_some(), "the fixture: checked counts");
    assert!(!rig.filed(&b1).is_empty(), "the fixture: b1 filed");

    close_project_of(&mut rig, other);

    assert!(rig.filed(&b1).is_empty(), "b1's findings went");
    assert_eq!(
        run_facts(&rig.app, &[&a, &b]),
        before,
        "the open project's run is untouched"
    );
}

/// Close the project `project_id` as [`close_project_of`] does, answering
/// Discard All when it asks about unsaved work (a waiver or an edit).
fn close_project_discarding(rig: &mut Rig, project_id: ProjectId) {
    let _ = rig.app.close_project_by_id(project_id, true);
    let result = rig.app.resolve_sheet_refs_blocking();
    let resolved = ProjectMsg::CloseRefsResolved { project_id, result };
    let _ = rig.app.update(Message::Project(resolved));
    if rig.app.ui_state.project_close_confirm.is_some() {
        let discard = ProjectMsg::CloseConfirm(ProjectCloseChoice::DiscardAll);
        let _ = rig.app.update(Message::Project(discard));
    }
    let ds = &rig.app.document_state;
    assert!(ds.project_by_id(project_id).is_none(), "the project closed");
}

/// #4363 (Hakan): Run ERC on `a`'s project P, a finding waived, Run ERC
/// again, with the second project Q open. P's id, Q's id, `b1` and P's
/// kept facts.
fn a_kept_run_with_a_waiver(
    rig: &mut Rig,
    dir: &Path,
) -> (ProjectId, ProjectId, PathBuf, RunFacts) {
    let own = rig.app.document_state.projects[0].id;
    let (other, b1) = open_a_second_project(rig, dir);
    run_erc(&mut rig.app);
    let kept = rig.kept;
    waive_a_finding_on(rig, kept);
    run_erc(&mut rig.app);
    let (a, b) = (rig.a.clone(), rig.b.clone());
    let before = run_facts(&rig.app, &[&a, &b]);
    assert!(before.rule_set.is_some(), "the fixture: a rule set");
    assert_ne!(before.waived_findings, "[]", "the fixture: a waiver fact");
    assert!(before.checked.is_some(), "the fixture: checked counts");
    (own, other, b1, before)
}

/// [`a_kept_run_with_a_waiver`], then Run ERC with Q in view, dropped by
/// bringing P back before it lands.
fn kept_run_then_a_dropped_run_of_another_project(
    rig: &mut Rig,
    dir: &Path,
) -> (ProjectId, ProjectId, PathBuf, RunFacts) {
    let (own, other, b1, before) = a_kept_run_with_a_waiver(rig, dir);
    let (a, b) = (rig.a.clone(), rig.b.clone());
    rig.select_tab(b1.clone());
    let run = rig.app.update(Message::Erc(ErcMsg::Run));
    let erc = &rig.app.document_state.erc;
    assert_eq!(erc.run_project, Some(other), "the fixture: a run of Q");
    rig.select_tab(a.clone());
    for message in collect_messages(run) {
        let _ = rig.app.update(message);
    }
    assert!(!rig.app.document_state.erc.running);
    assert_eq!(
        run_facts(&rig.app, &[&a, &b]),
        before,
        "the fixture: Q's run was dropped"
    );
    (own, other, b1, before)
}

#[test]
fn closing_another_project_after_its_run_was_dropped_keeps_the_kept_runs_facts() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (_own, other, b1, before) =
        kept_run_then_a_dropped_run_of_another_project(&mut rig, elsewhere.path());

    close_project_of(&mut rig, other);

    assert!(rig.filed(&b1).is_empty(), "b1's findings went");
    let (a, b) = (rig.a.clone(), rig.b.clone());
    assert_eq!(
        run_facts(&rig.app, &[&a, &b]),
        before,
        "P's findings, rule set, waiver facts and checked counts stay"
    );
}

#[test]
fn closing_the_kept_runs_project_after_another_projects_run_was_dropped_drops_its_facts() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (own, _other, _b1, _before) =
        kept_run_then_a_dropped_run_of_another_project(&mut rig, elsewhere.path());

    close_project_discarding(&mut rig, own);

    let erc = &rig.app.document_state.erc;
    assert!(!erc.violations_by_path.contains_key(&rig.a), "a's went");
    assert!(!erc.violations_by_path.contains_key(&rig.b), "b's went");
    assert!(erc.rule_set.is_none(), "no header from the closed project");
    assert!(erc.waived_hidden.is_empty());
    assert!(erc.waived_findings.is_empty());
    assert!(erc.lapsed_waivers.is_empty());
    let checked = &rig.app.ui_state.validation_panels.erc_checked;
    assert!(checked.is_none(), "no clean banner with its counts");
}

/// #4363 review: a newer run of Q that fails while Q is in view keeps
/// nothing, so the kept results stay P's and closing Q leaves them.
#[test]
fn closing_another_project_after_its_run_failed_keeps_the_kept_runs_facts() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (own, other, b1, before) = a_kept_run_with_a_waiver(&mut rig, elsewhere.path());
    rig.select_tab(b1);
    let run = rig.app.update(Message::Erc(ErcMsg::Run));
    for message in collect_messages(run) {
        let message = match message {
            Message::Erc(ErcMsg::RunFinished { generation, .. }) => {
                let result = std::sync::Arc::new(Err("ERC worker failed: probe".to_owned()));
                Message::Erc(ErcMsg::RunFinished { generation, result })
            }
            unchanged => unchanged,
        };
        let _ = rig.app.update(message);
    }
    let erc = &rig.app.document_state.erc;
    assert!(!erc.running, "the run ended");
    assert_eq!(erc.run_project, Some(other), "the fixture: a run of Q");
    assert_eq!(erc.kept_project, Some(own), "a failed run keeps nothing");

    close_project_of(&mut rig, other);

    let (a, b) = (rig.a.clone(), rig.b.clone());
    assert_eq!(
        run_facts(&rig.app, &[&a, &b]),
        before,
        "P's findings, rule set, waiver facts and checked counts stay"
    );
}

/// #4363 review: a Run ERC over the live check out leaves no note of the
/// edit, so after the edit's project closes a template change's recheck
/// runs on the sheets still open, each by its own project (#4370).
#[test]
fn a_recheck_after_a_run_erc_and_the_edits_project_closing_checks_the_open_sheets() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    rig.live_on();
    let _ = draw_loose_wire(&mut rig, 300.0);
    let _stale = rig.live_check_out();
    run_erc(&mut rig.app);
    assert!(rig.app.ui_state.live_erc.edited_in().is_empty(), "no note");
    let own = rig.app.document_state.projects[0].id;
    close_project_discarding(&mut rig, own);
    rig.select_tab(b1.clone());
    let in_view = rig.app.document_state.active_document_project();
    assert_eq!(in_view.map(|p| p.id), Some(other), "Q is in view");

    rig.app.ui_state.live_erc.recheck_every_sheet();
    assert!(rig.app.ui_state.live_erc.edited_in().is_empty());
    rig.live_check();

    assert!(!rig.filed(&b1).is_empty(), "Q's sheet keeps its findings");
}

/// #4363 review: an edit of P, then one of Q before the wait ends, then Q
/// closes: P's edit is still owed its check, of the sheets left open.
#[test]
fn an_older_edit_is_still_checked_when_the_newer_edits_project_closes() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    rig.live_on();
    let drawn = draw_loose_wire(&mut rig, 300.0);
    rig.select_tab(b1);
    let _ = draw_loose_wire(&mut rig, 400.0);
    rig.select_tab(rig.a.clone());
    let live = &rig.app.ui_state.live_erc;
    let noted: Vec<_> = (live.edited_in().iter()).map(|e| e.project).collect();
    let own = rig.app.document_state.projects[0].id;
    assert_eq!(noted, [Some(own), Some(other)], "edits in P, then Q");

    close_project_discarding(&mut rig, other);
    rig.live_check();

    let filed = rig.filed(&rig.a);
    assert!(filed.iter().any(|v| finds(v, &drawn)), "P's edit checked");
}

/// #4363 (Hakan): an edit of P owed a check when Q comes into view is
/// checked with P's waivers. A spare-wire finding is waived; the wire is
/// deleted, checked, restored by Undo, and a loose wire is drawn; then Q
/// comes into view and the owed check runs.
#[test]
fn the_owed_live_check_after_a_switch_keeps_the_edits_projects_waiver() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    run_erc(&mut rig.app);
    let spare = rig.spare;
    waive_a_finding_on(&mut rig, spare);
    run_erc(&mut rig.app);
    let waived: Vec<Violation> = (rig.app.document_state.erc.waived_findings.iter())
        .filter(|w| w.path == rig.a && involves(&w.violation, spare))
        .map(|w| w.violation.clone())
        .collect();
    assert!(!waived.is_empty(), "the fixture: a spare finding is waived");
    let is_waived = |v: &Violation| {
        involves(v, spare)
            && waived.iter().any(|w| {
                w.rule_id == v.rule_id
                    && signex_net::pt_key(&w.location) == signex_net::pt_key(&v.location)
            })
    };
    assert!(!rig.filed(&rig.a).iter().any(&is_waived), "the fixture");

    rig.live_on();
    rig.delete_wire(spare);
    rig.live_check();
    rig.undo();
    let drawn = draw_loose_wire(&mut rig, 300.0);
    rig.select_tab(b1);
    let in_view = rig.app.document_state.active_document_project();
    assert_eq!(in_view.map(|p| p.id), Some(other), "Q is in view");
    rig.live_check();

    let filed = rig.filed(&rig.a);
    assert!(filed.iter().any(|v| finds(v, &drawn)), "the check landed");
    assert!(
        !filed.iter().any(&is_waived),
        "the waived finding stays waived"
    );
}

/// #4363 (Hakan): with `dangling_wire` off in Q, an edit of P owed a check
/// when Q comes into view still gets P's dangling-wire findings.
#[test]
fn the_owed_live_check_after_a_switch_judges_by_the_edits_projects_rules() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    dangling_wire_off_in(&mut rig, other);
    rig.live_on();
    let drawn = draw_loose_wire(&mut rig, 300.0);
    // The maintainer's steps: the switch comes while the check is out.
    let _stale = rig.live_check_out();
    rig.select_tab(b1);
    let in_view = rig.app.document_state.active_document_project();
    assert_eq!(in_view.map(|p| p.id), Some(other), "Q is in view");
    rig.live_check();

    let dangling = |v: &Violation| v.rule == RuleKind::DanglingWire && finds(v, &drawn);
    assert!(
        rig.filed(&rig.a).iter().any(dangling),
        "P's dangling findings of the new wire are reported"
    );
}

/// #4363: the check owed to an edit of Q, after P came back into view, is
/// dropped unrun when Q closes before its wait ends.
#[test]
fn the_owed_live_check_is_dropped_when_the_edits_project_closes() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    rig.live_on();
    rig.select_tab(b1);
    let _ = draw_loose_wire(&mut rig, 300.0);
    rig.select_tab(rig.a.clone());
    let live = &rig.app.ui_state.live_erc;
    let noted: Vec<_> = (live.edited_in().iter()).map(|e| e.project).collect();
    assert_eq!(noted, [Some(other)], "the edit was made in Q");

    close_project_discarding(&mut rig, other);
    let token = (rig.app.ui_state.live_erc.pending()).expect("a wait is owed");
    let elapsed = Message::Erc(ErcMsg::Live(LiveErcMsg::DebounceElapsed(token)));
    let started = collect_messages(rig.app.update(elapsed));

    assert!(started.is_empty(), "no check of a closed project starts");
    let live = &rig.app.ui_state.live_erc;
    assert!(!live.is_running());
    assert!(live.pending().is_none(), "nothing is owed");
    assert!(live.edited_in().is_empty(), "the owed check was dropped");
}

/// Turn the `dangling_wire` rule off in the open project `id`'s rules.
fn dangling_wire_off_in(rig: &mut Rig, id: ProjectId) {
    let project = (rig.app.document_state.project_by_id_mut(id)).expect("the project is open");
    let severity = [("dangling_wire".to_owned(), "off".to_owned())];
    project.data.rules = Some(signex_types::project::ProjectRules {
        erc: signex_types::project::ErcRules {
            severity: severity.into_iter().collect(),
            ..Default::default()
        },
        ..Default::default()
    });
}

/// Whether the core holds a dangling-wire finding of `wire` on `path`.
fn dangling_on(rig: &Rig, path: &Path, wire: &Wire) -> bool {
    (rig.filed(path).iter()).any(|v| v.rule == RuleKind::DanglingWire && finds(v, wire))
}

/// #4370: an edit in an undocked window of P's sheet `b`, with Q in the
/// main window, is judged by P's rules: Q turns `dangling_wire` off, yet
/// the new wire's dangling findings are filed on `b`.
#[test]
fn an_edit_in_an_undocked_window_of_p_with_q_in_view_is_judged_by_ps_rules() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    dangling_wire_off_in(&mut rig, other);
    rig.live_on();
    let window = rig.undock(rig.b.clone());
    rig.select_tab(b1);
    let in_view = rig.app.document_state.active_document_project();
    assert_eq!(in_view.map(|p| p.id), Some(other), "Q is in view");

    let drawn = wire((300.0, 200.0), (310.0, 200.0));
    let command = signex_engine::Command::PlaceWireSegment {
        wire: drawn.clone(),
    };
    let _ = rig.app.run_in_window(window, false, |app| {
        assert!(app.apply_engine_command(command, true, true), "drawn");
        iced::Task::none()
    });
    let _ = rig.app.update(Message::Ui(UiMsg::Noop));
    let b = rig.b.clone();
    let own = rig.app.document_state.projects[0].id;
    let live = &rig.app.ui_state.live_erc;
    let noted: Vec<_> = (live.edited_in().iter()).map(|e| e.project).collect();
    assert_eq!(noted, [Some(own)], "the edit is P's");
    rig.live_check();

    assert!(dangling_on(&rig, &b, &drawn), "judged by P's rules");
}

/// #4370: a whole-sheet recheck with sheets of P and Q open files each by
/// its own project's rules: P turns `dangling_wire` off, so `a` gets none,
/// while Q's `b1` gets its dangling findings with P in view.
#[test]
fn a_recheck_with_two_projects_open_files_each_by_its_own_rules() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (_other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    let own = rig.app.document_state.projects[0].id;
    dangling_wire_off_in(&mut rig, own);
    rig.live_on();
    let in_view = rig.app.document_state.active_document_project();
    assert_eq!(in_view.map(|p| p.id), Some(own), "P is in view");

    rig.app.ui_state.live_erc.recheck_every_sheet();
    rig.live_check();

    let dangling = |v: &Violation| v.rule == RuleKind::DanglingWire;
    assert!(rig.filed(&b1).iter().any(dangling), "Q's rules on b1");
    assert!(!rig.filed(&rig.a).iter().any(dangling), "P's rules on a");
    assert!(!rig.filed(&rig.b).iter().any(dangling), "P's rules on b");
}

/// #4370, the #4363 fallback: an edit of P, then one of R before the wait
/// ends, Q brought into view, R closed. The check owed to P's edit reads
/// P's rules, not those of Q in view (Q turns `dangling_wire` off).
#[test]
fn the_check_owed_after_the_newer_edits_project_closes_reads_the_older_edits_rules() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let third = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    let (r, r1) = open_a_project_with(&mut rig, third.path(), "r1");
    dangling_wire_off_in(&mut rig, other);
    rig.live_on();
    let drawn = draw_loose_wire(&mut rig, 300.0);
    rig.select_tab(r1);
    let _ = draw_loose_wire(&mut rig, 400.0);
    rig.select_tab(b1);
    let in_view = rig.app.document_state.active_document_project();
    assert_eq!(in_view.map(|p| p.id), Some(other), "Q is in view");

    close_project_discarding(&mut rig, r);
    rig.live_check();

    let a = rig.a.clone();
    assert!(dangling_on(&rig, &a, &drawn), "P's edit, by P's rules");
}

/// #4370 review: an edit of P on net GND leaves a GND finding cached on a
/// closed page of Q alone: the live check ran on P only, so the changed
/// net names reach P's pages, not Q's.
#[test]
fn an_edit_on_a_net_leaves_that_nets_findings_on_another_projects_closed_page() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let dir = elsewhere.path();
    add_project(
        &mut rig.app,
        &dir.to_string_lossy(),
        &["b1.snxsch", "q2.snxsch"],
    );
    let b1 = dir.join("b1.snxsch");
    let loose = wire((0.0, 0.0), (10.0, 0.0));
    (rig.app).open_schematic_tab(b1, "b1".into(), sheet_of(&[&loose]));
    rig.select_tab(rig.a.clone());
    run_erc(&mut rig.app);
    let mut on_gnd = (rig.filed(&rig.a).first().cloned()).expect("a finding to copy");
    on_gnd.net = Some(signex_erc::NetFinding {
        name: "GND".into(),
        pins: Vec::new(),
    });
    let q2 = dir.join("q2.snxsch");
    let cached = vec![on_gnd];
    (rig.app.document_state.erc.violations_by_path).insert(q2.clone(), cached.clone());
    rig.live_on();

    let drawn = draw_loose_wire(&mut rig, 300.0);
    let label = Label::new("GND", drawn.start, LabelType::Net);
    let command = signex_engine::Command::PlaceLabel { label };
    assert!(
        rig.app.apply_engine_command(command, true, true),
        "labelled"
    );
    let _ = rig.app.update(Message::Ui(UiMsg::Noop));
    rig.live_check();

    let kept: Vec<(&str, Option<&str>)> = (rig.filed(&q2).iter())
        .map(|v| (v.message.as_str(), v.net.as_ref().map(|n| n.name.as_str())))
        .collect();
    assert_eq!(
        kept,
        [(cached[0].message.as_str(), Some("GND"))],
        "Q's GND finding stays"
    );
}

/// #4370 re-review: a closed child of P's root that is not a declared page
/// is assembled by P's check, so a stale finding cached there on a net the
/// edit changed is rechecked: the fresh run finds none, so it goes.
#[test]
fn a_stale_finding_on_an_undeclared_closed_child_is_rechecked() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().to_string_lossy().into_owned();
    let mut app = app_workspace(&root, &["a.snxsch", "b.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    let child = dir.path().join("child.snxsch");
    let text = SnxSchematic::new(sheet_of(&[])).write_string();
    std::fs::write(&child, text.expect("serialize")).expect("write child");
    let kept = wire((0.0, 50.0), (10.0, 50.0));
    let spare = wire((100.0, 0.0), (110.0, 0.0));
    let other = wire((20.0, 80.0), (30.0, 80.0));
    let mut a_sheet = sheet_of(&[&kept, &spare]);
    a_sheet.child_sheets.push(ChildSheet {
        uuid: Uuid::now_v7(),
        name: "child".into(),
        filename: "child.snxsch".into(),
        position: Point::new(200.0, 200.0),
        size: (20.0, 20.0),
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
    });
    let (a, b) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    app.open_schematic_tab(a.clone(), "a".into(), a_sheet);
    app.open_schematic_tab(b.clone(), "b".into(), sheet_of(&[&other]));
    let mut rig = Rig {
        _dir: dir,
        app,
        a,
        b,
        kept: kept.uuid,
        spare: spare.uuid,
        other: other.uuid,
    };
    rig.select_tab(rig.a.clone());
    run_erc(&mut rig.app);
    let mut stale = (rig.filed(&rig.a).first().cloned()).expect("a finding to copy");
    stale.net = Some(signex_erc::NetFinding {
        name: "GND".into(),
        pins: Vec::new(),
    });
    (rig.app.document_state.erc.violations_by_path).insert(child.clone(), vec![stale]);
    rig.live_on();

    let drawn = draw_loose_wire(&mut rig, 300.0);
    let label = Label::new("GND", drawn.start, LabelType::Net);
    let command = signex_engine::Command::PlaceLabel { label };
    assert!(
        rig.app.apply_engine_command(command, true, true),
        "labelled"
    );
    let _ = rig.app.update(Message::Ui(UiMsg::Noop));
    rig.live_check();

    let on_gnd = |v: &Violation| v.net.as_ref().is_some_and(|n| n.name == "GND");
    assert!(
        !rig.filed(&child).iter().any(on_gnd),
        "the stale GND finding on the closed child was rechecked"
    );
}

/// Select the main ERC panel's row of `wire` on `a`, as a click on it does.
/// Its index.
fn select_row_of(rig: &mut Rig, wire: Uuid) -> usize {
    let row = (rig.rows().iter())
        .find(|r| row_on(r, wire) && r.locatable)
        .cloned()
        .expect("a row of the wire");
    let msg = PanelMsg::FocusErcViolation(row.global_index);
    let _ = rig.app.update(Message::Dock(DockMessage::Panel(msg)));
    let focus = rig.app.ui_state.erc_focus_global_index;
    assert_eq!(focus, Some(row.global_index), "the row is selected");
    row.global_index
}

#[test]
fn closing_a_project_whose_sheets_had_findings_deselects_the_selected_erc_row() {
    let mut rig = rig();
    run_erc(&mut rig.app);
    let kept = rig.kept;
    select_row_of(&mut rig, kept);
    assert!(!rig.filed(&rig.a).is_empty(), "the fixture: a has findings");

    rig.close_the_project();

    assert!(rig.rows().is_empty(), "the panel lists nothing");
    let focus = rig.app.ui_state.erc_focus_global_index;
    assert_eq!(focus, None, "no row stays selected");
}

#[test]
fn closing_a_project_none_of_whose_sheets_a_run_filed_keeps_the_selected_erc_row() {
    let mut rig = rig();
    run_erc(&mut rig.app);
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    let cache = &rig.app.document_state.erc.violations_by_path;
    assert!(!cache.contains_key(&b1), "the fixture: no run filed b1");
    let kept = rig.kept;
    let selected = select_row_of(&mut rig, kept);
    let rows = rig.rows().to_vec();

    close_project_of(&mut rig, other);

    assert_eq!(rig.rows(), rows.as_slice(), "the same rows");
    let focus = rig.app.ui_state.erc_focus_global_index;
    assert_eq!(focus, Some(selected), "the row stays selected");
}

#[test]
fn a_dropped_run_says_so_in_messages_and_stops_running() {
    // Messages reads the logger's ring; each test process installs its own.
    let _ = crate::diagnostics::init_logging();
    let mut rig = rig();
    let run = rig.app.update(Message::Erc(ErcMsg::Run));
    assert!(rig.app.document_view.panel_ctx.erc_running);
    let mark = crate::diagnostics::newest_entry_id();

    rig.close_the_project();
    for message in collect_messages(run) {
        let _ = rig.app.update(message);
    }

    assert!(!rig.app.document_state.erc.running);
    let panel = &rig.app.document_view.panel_ctx;
    assert!(!panel.erc_running, "Running… cleared");
    let said = crate::diagnostics::entries_since(mark).entries;
    let note = super::erc_run::ERC_RUN_DROPPED_NOTE;
    assert!(
        said.iter().any(|e| e.message == note),
        "Messages says the results were dropped"
    );
}

#[test]
fn after_a_clear_and_after_a_late_result_a_selected_connector_lists_no_mismatch() {
    let mut rig = harness_rig();
    let connector_a = rig.kept;
    run_erc(&mut rig.app);
    select_connector(&mut rig.app, connector_a);
    assert!(!no_harness_rows(&rig.app), "a's rows from the run");

    rig.clear();
    select_connector(&mut rig.app, connector_a);
    assert!(no_harness_rows(&rig.app), "none after Clear");

    run_erc(&mut rig.app);
    select_connector(&mut rig.app, connector_a);
    assert!(!no_harness_rows(&rig.app), "a new run's rows");
    let run = rig.app.update(Message::Erc(ErcMsg::Run));
    rig.clear();
    for message in collect_messages(run) {
        let _ = rig.app.update(message);
    }
    select_connector(&mut rig.app, connector_a);
    assert!(no_harness_rows(&rig.app), "the late result brought none");
    assert!(rig.app.document_state.erc.violations_by_path.is_empty());
    assert!(rig.rows().is_empty());
    assert!(rig.markers().is_empty());
}

#[test]
fn clearing_empties_the_harness_rows_of_the_connector_already_selected() {
    let mut rig = harness_rig();
    let connector_a = rig.kept;
    run_erc(&mut rig.app);
    select_connector(&mut rig.app, connector_a);
    assert!(!no_harness_rows(&rig.app), "a's rows from the run");

    rig.clear();

    assert!(no_harness_rows(&rig.app), "the panel in view lists none");
}

/// A finding as both sides can name it: rule id, sheet file, message.
type FindingKey = (String, String, String);

fn panel_keys(rows: &[ErcDiagnosticEntry]) -> Vec<FindingKey> {
    let mut keys: Vec<FindingKey> = (rows.iter())
        .map(|r| {
            let sheet = r.sheet_path.display().to_string();
            (r.rule_id.clone(), sheet, r.message.clone())
        })
        .collect();
    keys.sort();
    keys
}

/// What `check_erc document=<sheet>` answers, run to its end.
fn check_erc_report(app: &mut Signex, sheet: &Path) -> serde_json::Value {
    let id = AppCommandId::new("check_erc").expect("a catalog id");
    let document = format!("document={}", sheet.display());
    let args = CommandArgs::parse_operands(&id, &[document.as_str()]).expect("operands parse");
    let outcome = match app.run_query(&id, &args).expect("a query") {
        (CommandOutcome::Deferred { ticket }, task) => app.settle_deferred(ticket, task).0,
        (outcome, _) => outcome,
    };
    match outcome {
        CommandOutcome::Answered(report) => report,
        other => panic!("not answered: {other:?}"),
    }
}

/// The report's findings `findings`, as keys.
fn report_keys<'a>(findings: impl Iterator<Item = &'a serde_json::Value>) -> Vec<FindingKey> {
    let text = |f: &serde_json::Value, field: &str| {
        let value = f[field].as_str();
        value
            .unwrap_or_else(|| panic!("{field} missing: {f}"))
            .to_string()
    };
    let mut keys: Vec<FindingKey> = findings
        .map(|f| (text(f, "rule"), text(f, "sheet"), text(f, "message")))
        .collect();
    keys.sort();
    keys
}

/// What `check_erc document=<sheet>` answers, run to its end, as keys.
fn check_erc_keys(app: &mut Signex, sheet: &Path) -> Vec<FindingKey> {
    let report = check_erc_report(app, sheet);
    let findings = report["findings"].as_array().expect("findings");
    report_keys(findings.iter())
}

/// A finding of the core result as [`FindingKey`].
fn core_key(path: &Path, v: &Violation) -> FindingKey {
    let sheet = path.display().to_string();
    (v.rule_id.to_string(), sheet, v.message.clone())
}

/// Run ERC, then `check_erc` on `a` for the same sheets and rules: the
/// panel lists what the check answers.
fn assert_panel_matches_check_erc(mut rig: Rig) {
    run_erc(&mut rig.app);
    let shown = panel_keys(rig.rows());
    assert!(!shown.is_empty(), "the run found something");
    let a = rig.a.clone();
    let checked = check_erc_keys(&mut rig.app, &a);
    assert_eq!(shown, checked, "the panel and check_erc agree");
}

#[test]
fn the_panel_after_a_run_lists_what_check_erc_answers_for_two_open_sheets() {
    assert_panel_matches_check_erc(rig());
}

#[test]
fn the_panel_after_a_run_lists_what_check_erc_answers_with_a_closed_child() {
    assert_panel_matches_check_erc(harness_rig());
}

/// #4198 (Hakan, 2026-12-22): Run ERC and `check_erc` compared at the same
/// root, sheet set, revisions, rules and waivers, on the core result before
/// any presentation filter, with one finding waived. `check_erc` leaves the
/// ERC state alone (#2199).
#[test]
fn run_erc_and_check_erc_find_and_waive_the_same_at_the_same_scope() {
    let mut rig = rig();
    run_erc(&mut rig.app);
    let kept = rig.kept;
    waive_a_finding_on(&mut rig, kept);
    run_erc(&mut rig.app);

    let erc = &rig.app.document_state.erc;
    assert_eq!(
        erc.epoch, rig.app.document_state.sheet_edit_epoch,
        "the run read the sheets as they are"
    );
    let covered = &erc.covered_sheets;
    assert!(
        covered.contains(&rig.a) && covered.contains(&rig.b),
        "both sheets"
    );
    let mut found: Vec<FindingKey> = (erc.violations_by_path.iter())
        .flat_map(|(path, list)| list.iter().map(move |v| core_key(path, v)))
        .collect();
    found.sort();
    let mut waived: Vec<FindingKey> = (erc.waived_findings.iter())
        .map(|w| core_key(&w.path, &w.violation))
        .collect();
    waived.sort();
    assert!(!found.is_empty(), "the fixture: the run found something");
    assert!(!waived.is_empty(), "the fixture: a finding is waived");
    let before = (erc.generation, erc.result_revision, found.clone());

    let a = rig.a.clone();
    let report = check_erc_report(&mut rig.app, &a);
    let checked = report_keys(report["findings"].as_array().expect("findings").iter());
    let waived_list = report["waived"].as_array().expect("waived");
    let checked_waived = report_keys(waived_list.iter().map(|w| &w["finding"]));
    assert_eq!(checked, found, "the same findings");
    assert_eq!(checked_waived, waived, "the same waived findings");

    let erc = &rig.app.document_state.erc;
    let mut after: Vec<FindingKey> = (erc.violations_by_path.iter())
        .flat_map(|(path, list)| list.iter().map(move |v| core_key(path, v)))
        .collect();
    after.sort();
    assert_eq!(
        (erc.generation, erc.result_revision, after),
        before,
        "check_erc wrote no ERC state"
    );
}

/// #4198 (Hakan, 2026-12-22): today's difference, kept as current behaviour
/// until a decision of its own. Run ERC also checks a loose sheet open in a
/// tab, and records it among the sheets it covered; `check_erc` of a project
/// sheet checks the project only. On the project's sheets they agree.
#[test]
fn a_loose_sheet_open_is_checked_by_run_erc_and_not_by_check_erc() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let loose = elsewhere.path().join("loose.snxsch");
    let free = wire((40.0, 40.0), (50.0, 40.0));
    (rig.app).open_schematic_tab(loose.clone(), "loose".into(), sheet_of(&[&free]));
    let in_project = rig.app.document_state.document_project(&loose).is_some();
    assert!(!in_project, "the loose sheet is in no project");
    rig.select_tab(rig.a.clone());
    run_erc(&mut rig.app);

    let covered = &rig.app.document_state.erc.covered_sheets;
    assert!(covered.contains(&rig.a) && covered.contains(&rig.b));
    assert!(
        covered.contains(&loose),
        "Run ERC covered the loose sheet too"
    );
    assert!(rig.rows_on(&loose) > 0, "the panel lists its findings");

    let a = rig.a.clone();
    let checked = check_erc_keys(&mut rig.app, &a);
    let loose_name = loose.display().to_string();
    assert!(
        checked.iter().all(|(_, sheet, _)| sheet != &loose_name),
        "check_erc does not check it"
    );
    let on_project: Vec<FindingKey> = (panel_keys(rig.rows()).into_iter())
        .filter(|(_, sheet, _)| sheet != &loose_name)
        .collect();
    assert_eq!(on_project, checked, "on the project's sheets they agree");
}

/// `a -> b`, both open with `b` in view, in a project that declares no root
/// sheet. `a` has the Port `VBUS` on the wire to `b`'s entry `P`; `b` has the
/// local label `VBUS` on the wire of its port `P`, so the net has several
/// names. Rooted at either sheet, `b` is walked once, as `a`'s child: both
/// are listed pages and `a` reaches `b` (see the test below). `a` also holds
/// the dangling wire `spare`.
fn rootless_rig() -> Rig {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().to_string_lossy().into_owned();
    let mut app = app_workspace(&root, &["a.snxsch", "b.snxsch"]);
    app.ui_state.first_run_tour_open = false;
    app.document_state.projects[0].data.schematic_root = None;

    let to_b = wire((0.0, 0.0), (20.0, 0.0));
    let free = wire((0.0, 50.0), (10.0, 50.0));
    let mut a = sheet_of(&[&to_b, &free]);
    a.labels
        .push(Label::new("VBUS", Point::new(0.0, 0.0), LabelType::Global));
    let pin = SheetPin {
        uuid: Uuid::now_v7(),
        name: "P".into(),
        direction: String::new(),
        position: Point::new(20.0, 0.0),
        rotation: 0.0,
        auto_generated: false,
        user_moved: false,
        font: Default::default(),
    };
    a.child_sheets.push(ChildSheet {
        uuid: Uuid::now_v7(),
        name: "b".into(),
        filename: "b.snxsch".into(),
        position: Point::new(20.0, -10.0),
        size: (20.0, 20.0),
        stroke_width: 0.0,
        fill: FillType::None,
        stroke_color: None,
        fill_color: None,
        fields_autoplaced: false,
        pins: vec![pin],
        instances: Vec::new(),
        library_sheet: None,
        name_font: Default::default(),
        filename_font: Default::default(),
    });

    let port = wire((0.0, 0.0), (10.0, 0.0));
    let mut b = sheet_of(&[&port]);
    b.labels.push(Label::new(
        "P",
        Point::new(0.0, 0.0),
        LabelType::Hierarchical,
    ));
    b.labels
        .push(Label::new("VBUS", Point::new(10.0, 0.0), LabelType::Net));

    let (a_path, b_path) = (dir.path().join("a.snxsch"), dir.path().join("b.snxsch"));
    app.open_schematic_tab(a_path.clone(), "a".into(), a);
    app.open_schematic_tab(b_path.clone(), "b".into(), b);
    let mut rig = Rig {
        _dir: dir,
        app,
        a: a_path,
        b: b_path,
        kept: to_b.uuid,
        spare: free.uuid,
        other: port.uuid,
    };
    rig.select_tab(rig.b.clone());
    rig
}

/// Every finding of the core result, whole, in `check_erc`'s shape.
fn core_findings(app: &Signex) -> Vec<Finding> {
    let erc = &app.document_state.erc;
    let mut found: Vec<Finding> = (erc.violations_by_path.iter())
        .flat_map(|(path, list)| {
            let sheet = path.display().to_string();
            list.iter()
                .map(move |v| signex_erc::check::finding(v, &sheet))
        })
        .collect();
    found.sort_by(|x, y| (&x.sheet, &x.key).cmp(&(&y.sheet, &y.key)));
    found
}

/// Every finding `check_erc document=<sheet>` answers, whole.
fn check_erc_findings(app: &mut Signex, sheet: &Path) -> Vec<Finding> {
    let report = check_erc_report(app, sheet);
    let findings = report["findings"].as_array().expect("findings");
    let mut found: Vec<Finding> = (findings.iter())
        .map(|f| serde_json::from_value(f.clone()).expect("a finding"))
        .collect();
    found.sort_by(|x, y| (&x.sheet, &x.key).cmp(&(&y.sheet, &y.key)));
    found
}

/// The roots each side takes in the rootless project: Run ERC's, from the
/// sheet in view, and `check_erc`'s for the named `sheet`.
fn roots(rig: &Rig, sheet: &Path) -> (Option<PathBuf>, PathBuf) {
    let ds = &rig.app.document_state;
    assert!(ds.projects[0].data.schematic_root.is_none(), "no root");
    let run = crate::app::project_sheets::resolve_netlist_root(ds);
    let check = crate::app::project_sheets::resolve_netlist_root_for(ds, sheet);
    (run, check)
}

/// #4198: with no declared root sheet, Run ERC starts at the sheet in view
/// (`resolve_netlist_root` falls back to the active document) and
/// `check_erc` at the sheet it names (`resolve_netlist_root_for`), and both
/// find the same. Every listed page is a root too (signex-net
/// `project/assemble/mod.rs`, `project_roots`), and `order_roots`
/// (`project/root_order.rs`) walks a page that reaches another first, so the
/// other is walked once, as its child, whichever sheet is the root.
#[test]
fn with_no_declared_root_run_erc_and_check_erc_start_at_different_sheets_and_find_the_same() {
    let mut rig = rootless_rig();
    let (a, b) = (rig.a.clone(), rig.b.clone());
    let in_view = rig.app.document_state.active_path.clone();
    assert_eq!(in_view.as_deref(), Some(b.as_path()), "b in view");
    let (run_root, check_root) = roots(&rig, &a);
    assert_eq!(run_root.as_deref(), Some(b.as_path()), "Run ERC: b");
    assert_eq!(check_root, a, "check_erc document=a: a");

    run_erc(&mut rig.app);
    let run = core_findings(&rig.app);
    let shown = panel_keys(rig.rows());
    let checked_at_a = check_erc_findings(&mut rig.app, &a);
    let checked_at_b = check_erc_findings(&mut rig.app, &b);
    assert_eq!(
        run, checked_at_b,
        "Run ERC gives what a check rooted at b gives"
    );
    assert_eq!(
        run, checked_at_a,
        "Run ERC from b and check_erc at a find the same"
    );
    let several_names = (run.iter()).any(|f| {
        f.rule == "builtin::net_has_multiple_names"
            && f.message.contains("'VBUS' (global) on sheet a.snxsch")
            && f.message.contains("'P' (hierarchical) on sheet b")
    });
    assert!(
        several_names,
        "the shared result names a's VBUS and b's P on one net: b was walked under a"
    );
    let mut core: Vec<FindingKey> = (run.iter())
        .map(|f| (f.rule.clone(), f.sheet.clone(), f.message.clone()))
        .collect();
    core.sort();
    assert_eq!(shown, core, "the panel lists the run's findings");

    rig.select_tab(a.clone());
    run_erc(&mut rig.app);
    assert_eq!(
        check_erc_findings(&mut rig.app, &a),
        core_findings(&rig.app),
        "check_erc document=a gives what a run rooted at a gives"
    );
    assert_eq!(
        check_erc_findings(&mut rig.app, &a),
        checked_at_a,
        "unchanged"
    );
}

/// #4198: with no declared root sheet and the named sheet in view, both
/// sides start at that sheet and give exactly the same findings.
#[test]
fn with_no_declared_root_and_the_named_sheet_in_view_run_erc_and_check_erc_agree() {
    let mut rig = rootless_rig();
    let a = rig.a.clone();
    rig.select_tab(a.clone());
    let in_view = rig.app.document_state.active_path.clone();
    assert_eq!(in_view.as_deref(), Some(a.as_path()), "a in view");
    let (run_root, check_root) = roots(&rig, &a);
    assert_eq!(run_root.as_deref(), Some(a.as_path()), "Run ERC: a");
    assert_eq!(check_root, a, "check_erc document=a: a");

    run_erc(&mut rig.app);
    let run = core_findings(&rig.app);
    assert!(!run.is_empty(), "the fixture: the run found something");
    assert_eq!(
        check_erc_findings(&mut rig.app, &a),
        run,
        "the same findings"
    );
    assert_panel_matches_check_erc(rig);
}

// ---- Hakan's answer on #4198: each view from its own sheet, keyed copies ----

/// The markers of the detached `window`'s canvas, as sorted points.
fn window_markers(rig: &Rig, window: iced::window::Id) -> Vec<(f64, f64)> {
    let canvas = &rig.app.interaction_state.canvases[&window];
    sorted(canvas.erc_markers.iter().map(|m| (m.x, m.y)))
}

#[test]
fn a_run_fills_a_detached_windows_canvas_from_its_own_sheet_and_clear_empties_it() {
    let mut rig = rig();
    let window = rig.undock(rig.b.clone());
    run_erc(&mut rig.app);

    let b_markers = window_markers(&rig, window);
    assert!(!b_markers.is_empty(), "b's markers in b's window");
    assert_eq!(b_markers, rig.drawable(&rig.b, |_| true));
    assert_eq!(rig.markers(), rig.drawable(&rig.a, |_| true), "main: a's");

    rig.clear();
    assert!(window_markers(&rig, window).is_empty(), "none left in b's");
    assert!(rig.markers().is_empty(), "nor in main");
}

/// `b` undocked after the run, so its window starts with no marker, and an
/// edit in main leaves it so: the live check that lands fills it from `b`.
#[test]
fn a_live_check_landing_fills_a_detached_windows_canvas_from_its_own_sheet() {
    let mut rig = rig();
    run_erc(&mut rig.app);
    let window = rig.undock(rig.b.clone());
    rig.live_on();
    assert!(
        window_markers(&rig, window).is_empty(),
        "the fixture: no marker in b's window before the check"
    );
    let edit = draw_loose_wire(&mut rig, 300.0);
    assert!(window_markers(&rig, window).is_empty(), "the edit left it");

    rig.live_check();

    let filed = rig.filed(&rig.a);
    assert!(filed.iter().any(|v| finds(v, &edit)), "the check landed");
    let of_b = rig.drawable(&rig.b, |_| true);
    assert!(!of_b.is_empty(), "b's markers");
    assert_eq!(window_markers(&rig, window), of_b, "b's in b's window");
    assert_eq!(rig.markers(), rig.drawable(&rig.a, |_| true), "main: a's");
}

#[test]
fn closing_its_project_empties_a_detached_windows_canvas() {
    let mut rig = rig();
    let window = rig.undock(rig.b.clone());
    run_erc(&mut rig.app);
    let of_b = rig.drawable(&rig.b, |_| true);
    assert!(!of_b.is_empty(), "b's markers");
    assert_eq!(window_markers(&rig, window), of_b, "b's in b's window");

    rig.close_the_project();

    // The window's own close is a task this test does not run, so its
    // canvas is still there to read.
    assert!(window_markers(&rig, window).is_empty(), "none left in b's");
    assert_eq!(window_markers(&rig, window), rig.drawable(&rig.b, |_| true));
    assert!(rig.markers().is_empty(), "nor in main");
}

/// Hakan's view case with plain findings: after an edit in the detached
/// `b`, a row of the main sheet `a` still shows its finding in main, which
/// stays on `a`; `b`'s canvas follows the edit. It pins the panel row and
/// the navigation; `b`'s window opens after the run, so its markers are
/// checked by
/// `a_delete_in_a_detached_window_drops_its_marker_there_and_main_keeps_its_sheets`.
#[test]
fn after_an_edit_in_a_detached_window_a_row_of_the_main_sheet_still_shows_its_finding() {
    let mut rig = rig();
    run_erc(&mut rig.app);
    let (kept, other) = (rig.kept, rig.other);
    let window = rig.undock(rig.b.clone());
    let slot = (rig.app.interaction_state.canvases.get_mut(&window)).expect("b's canvas");
    slot.selected = vec![SelectedItem::new(other, SelectedKind::Wire)];
    let msg = MenuMessage::command("delete_selection");
    let _ = rig
        .app
        .update(Message::Ui(UiMsg::MenuInWindow { window, msg }));
    let b_wires = &rig.app.document_state.engines[&rig.b].document().wires;
    assert!(b_wires.iter().all(|w| w.uuid != other), "the edit hit b");

    let entries = rig.app.build_erc_diagnostic_entries();
    assert!(entries.iter().all(|r| !row_on(r, other)), "b's row went");
    let row = (entries.iter())
        .find(|r| row_on(r, kept) && r.locatable)
        .cloned()
        .expect("a's row of kept");
    let msg = PanelMsg::FocusErcViolation(row.global_index);
    let _ = rig.app.update(Message::Dock(DockMessage::Panel(msg)));

    let app = &rig.app;
    assert_eq!(
        app.active_tab_path().as_ref(),
        Some(&rig.a),
        "main stays on a"
    );
    assert_eq!(app.document_state.active_path.as_ref(), Some(&rig.a));
    assert_eq!(app.ui_state.erc_focus_global_index, Some(row.global_index));
    let selected = &app.interaction_state.active_canvas().selected;
    assert!(selected.iter().any(|s| s.uuid == kept), "kept is selected");
    assert_eq!(rig.markers(), rig.drawable(&rig.a, |_| true), "main: a's");
    let in_b = rig.drawable(&rig.b, |v| !involves(v, other));
    assert_eq!(window_markers(&rig, window), in_b, "b's, after the edit");
}

/// The same case with `b` detached before the run, so its window starts
/// with `b`'s marker: the edit there drops the deleted wire's marker from
/// that window, and main keeps `a`'s.
#[test]
fn a_delete_in_a_detached_window_drops_its_marker_there_and_main_keeps_its_sheets() {
    let mut rig = rig();
    let (kept, other) = (rig.kept, rig.other);
    let window = rig.undock(rig.b.clone());
    run_erc(&mut rig.app);
    let before = window_markers(&rig, window);
    assert!(!before.is_empty(), "b's marker of other in b's window");
    assert_eq!(before, rig.drawable(&rig.b, |_| true));

    let slot = (rig.app.interaction_state.canvases.get_mut(&window)).expect("b's canvas");
    slot.selected = vec![SelectedItem::new(other, SelectedKind::Wire)];
    let msg = MenuMessage::command("delete_selection");
    let _ = rig
        .app
        .update(Message::Ui(UiMsg::MenuInWindow { window, msg }));
    let b_wires = &rig.app.document_state.engines[&rig.b].document().wires;
    assert!(b_wires.iter().all(|w| w.uuid != other), "the edit hit b");
    let in_b = rig.drawable(&rig.b, |v| !involves(v, other));
    assert!(in_b.is_empty(), "the fixture: b's findings are all other's");
    assert_eq!(window_markers(&rig, window), in_b, "other's marker went");

    let entries = rig.app.build_erc_diagnostic_entries();
    assert!(entries.iter().all(|r| !row_on(r, other)), "b's row went");
    let row = (entries.iter())
        .find(|r| row_on(r, kept) && r.locatable)
        .cloned()
        .expect("a's row of kept");
    let msg = PanelMsg::FocusErcViolation(row.global_index);
    let _ = rig.app.update(Message::Dock(DockMessage::Panel(msg)));

    let app = &rig.app;
    assert_eq!(
        app.active_tab_path().as_ref(),
        Some(&rig.a),
        "main stays on a"
    );
    assert_eq!(app.document_state.active_path.as_ref(), Some(&rig.a));
    assert_eq!(app.ui_state.erc_focus_global_index, Some(row.global_index));
    let selected = &app.interaction_state.active_canvas().selected;
    assert!(selected.iter().any(|s| s.uuid == kept), "kept is selected");
    assert_eq!(rig.markers(), rig.drawable(&rig.a, |_| true), "main: a's");
    assert_eq!(window_markers(&rig, window), in_b, "b's, after the edit");
}

#[test]
fn a_run_that_lands_lists_the_mismatches_of_the_connector_already_selected() {
    let mut rig = harness_rig();
    let connector_a = rig.kept;
    select_connector(&mut rig.app, connector_a);
    assert!(no_harness_rows(&rig.app), "no run yet");

    run_erc(&mut rig.app);

    assert!(!no_harness_rows(&rig.app), "the run's rows, no new pick");
}

#[test]
fn clearing_empties_the_harness_rows_of_a_detached_windows_panel() {
    let mut rig = harness_rig();
    let connector_b = rig.other;
    run_erc(&mut rig.app);
    rig.app
        .document_view
        .dock
        .show_panel(crate::panels::PanelKind::Erc);
    let window = rig.undock(rig.b.clone());
    let slot = (rig.app.interaction_state.canvases.get_mut(&window)).expect("b's canvas");
    slot.selected = vec![SelectedItem::new(
        connector_b,
        SelectedKind::HarnessConnector,
    )];
    drop(rig.app.run_in_window(window, false, |app| {
        app.update_selection_info();
        iced::Task::none()
    }));
    let rows = |app: &Signex| app.panel_ctx_for(window).harness.mismatches.clone();
    assert!(!rows(&rig.app).is_empty(), "b's rows in b's window");

    rig.clear();

    assert!(rows(&rig.app).is_empty(), "none left after Clear");
}

/// Draw a wire with both ends free on the sheet in view, as a person's edit,
/// and run `update`'s tail after it.
fn draw_loose_wire(rig: &mut Rig, x: f64) -> Wire {
    let new = wire((x, 200.0), (x + 10.0, 200.0));
    let command = signex_engine::Command::PlaceWireSegment { wire: new.clone() };
    assert!(rig.app.apply_engine_command(command, true, true), "drawn");
    let _ = rig.app.update(Message::Ui(UiMsg::Noop));
    new
}

/// Whether `v` is a finding on the wire `w`.
fn finds(v: &Violation, w: &Wire) -> bool {
    let at = signex_net::pt_key(&v.location);
    involves(v, w.uuid)
        || [w.start, w.end]
            .iter()
            .any(|end| signex_net::pt_key(end) == at)
}

/// With live ERC on: one edit's check out and a later edit's wait owed, then
/// Clear. The old wait starts no check and the old check lands nowhere; an
/// edit after the Clear is checked, and only it.
fn clear_with_a_live_check_out_and_a_wait_owed(mut rig: Rig) {
    let first = draw_loose_wire(&mut rig, 300.0);
    let check = rig.live_check_out();
    let second = draw_loose_wire(&mut rig, 400.0);
    let owed = (rig.app.ui_state.live_erc.pending()).expect("the second edit's wait");

    rig.clear();
    let live = &rig.app.ui_state.live_erc;
    assert!(live.pending().is_none(), "Clear dropped the wait");
    assert!(!live.is_running(), "and the check out");
    let elapsed = Message::Erc(ErcMsg::Live(LiveErcMsg::DebounceElapsed(owed)));
    let started = collect_messages(rig.app.update(elapsed));
    assert!(started.is_empty(), "the old wait starts no check");
    for message in check {
        let _ = rig.app.update(message);
    }
    assert_nothing_landed(&rig);
    assert!(
        rig.app
            .document_view
            .panel_ctx
            .harness
            .mismatches
            .is_empty()
    );

    let third = draw_loose_wire(&mut rig, 500.0);
    rig.live_check();
    let filed = rig.filed(&rig.a);
    assert!(
        filed.iter().any(|v| finds(v, &third)),
        "the new edit's check"
    );
    assert!(
        !filed.iter().any(|v| finds(v, &first) || finds(v, &second)),
        "no finding of an edit made before the Clear"
    );
    assert!(!rig.markers().is_empty(), "drawn in view");
}

#[test]
fn clearing_with_no_run_drops_a_live_wait_and_check_and_a_later_edit_is_checked() {
    let mut rig = rig();
    rig.live_on();
    assert!(rig.app.document_state.erc.violations_by_path.is_empty());
    clear_with_a_live_check_out_and_a_wait_owed(rig);
}

#[test]
fn clearing_after_an_empty_run_drops_a_live_wait_and_check_and_a_later_edit_is_checked() {
    let mut rig = rig();
    let severity = &mut rig.app.document_state.machine_rules.severity;
    let saved = severity.clone();
    for kind in RuleKind::ALL {
        severity.insert(kind, Severity::Off);
    }
    run_erc(&mut rig.app);
    let erc = &rig.app.document_state.erc;
    assert!(
        erc.violations_by_path.values().all(Vec::is_empty),
        "the fixture: with every rule off the run finds nothing"
    );
    assert!(rig.app.document_view.panel_ctx.erc_ran, "and is a run");
    rig.app.document_state.machine_rules.severity = saved;
    rig.live_on();
    clear_with_a_live_check_out_and_a_wait_owed(rig);
}

#[test]
fn clearing_after_a_live_update_drops_a_live_wait_and_check_and_a_later_edit_is_checked() {
    let mut rig = rig();
    run_erc(&mut rig.app);
    rig.live_on();
    let landed = draw_loose_wire(&mut rig, 600.0);
    rig.live_check();
    let filed = rig.filed(&rig.a);
    assert!(
        filed.iter().any(|v| finds(v, &landed)),
        "a live update landed"
    );
    clear_with_a_live_check_out_and_a_wait_owed(rig);
}

#[test]
fn another_project_coming_into_view_drops_a_live_wait_and_check_and_owes_a_new_one() {
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    rig.live_on();
    let first = draw_loose_wire(&mut rig, 300.0);
    let check = rig.live_check_out();
    let second = draw_loose_wire(&mut rig, 400.0);
    let owed = (rig.app.ui_state.live_erc.pending()).expect("the second edit's wait");

    rig.select_tab(b1);
    let in_view = rig.app.document_state.active_document_project();
    assert_eq!(in_view.map(|p| p.id), Some(other), "the other project");
    let live = &rig.app.ui_state.live_erc;
    assert!(!live.is_running(), "the check out was dropped");
    let renewed = live.pending().expect("the edits are still owed a check");
    assert_ne!(renewed, owed, "under a new wait");
    let elapsed = Message::Erc(ErcMsg::Live(LiveErcMsg::DebounceElapsed(owed)));
    let started = collect_messages(rig.app.update(elapsed));
    assert!(started.is_empty(), "the old wait starts no check");
    for message in check {
        let _ = rig.app.update(message);
    }
    assert!(rig.filed(&rig.a).is_empty(), "the old check lands nowhere");

    // The new wait's check is of both edits made before the switch.
    rig.live_check();
    let filed = rig.filed(&rig.a);
    assert!(filed.iter().any(|v| finds(v, &first)), "the first edit's");
    assert!(filed.iter().any(|v| finds(v, &second)), "the second edit's");
}

/// Run ERC on project A, another project's sheet into view, then A's again:
/// A's markers, ERC panel rows and Harness rows are what they were.
#[test]
fn switching_to_another_project_and_back_shows_the_same_erc_results() {
    let mut rig = harness_rig();
    let connector_a = rig.kept;
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    run_erc(&mut rig.app);
    select_connector(&mut rig.app, connector_a);
    let markers = rig.markers();
    let rows = rig.rows().to_vec();
    let harness = rig.app.document_view.panel_ctx.harness.mismatches.clone();
    assert!(!markers.is_empty() && !rows.is_empty() && !harness.is_empty());

    rig.select_tab(b1);
    let in_view = rig.app.document_state.active_document_project();
    assert_eq!(in_view.map(|p| p.id), Some(other), "the other project");
    rig.select_tab(rig.a.clone());
    select_connector(&mut rig.app, connector_a);

    assert_eq!(rig.markers(), markers, "a's markers");
    assert_eq!(rig.rows(), rows.as_slice(), "the ERC panel rows");
    let after = &rig.app.document_view.panel_ctx.harness.mismatches;
    assert_eq!(after, &harness, "the Harness rows");
}

/// #4225's views: `b` in its own window, a run's findings on the core, the
/// ERC panel, both canvases and the Harness rows of `a`'s connector, then
/// live ERC on. Returns `b`'s window.
fn all_views_filled(rig: &mut Rig) -> iced::window::Id {
    let window = rig.undock(rig.b.clone());
    run_erc(&mut rig.app);
    select_connector(&mut rig.app, rig.kept);
    assert!(!rig.filed(&rig.a).is_empty(), "the core holds a's findings");
    assert!(!rig.rows().is_empty(), "the ERC panel lists them");
    assert!(!rig.markers().is_empty(), "a's canvas marks them");
    assert!(
        !window_markers(rig, window).is_empty(),
        "so does b's window"
    );
    assert!(!no_harness_rows(&rig.app), "the Harness panel lists rows");
    rig.live_on();
    window
}

/// The core results, the ERC panel, the main and the undocked canvas and
/// the Harness rows all empty, with `a`'s connector selected.
fn assert_all_views_clear(rig: &mut Rig, window: iced::window::Id) {
    select_connector(&mut rig.app, rig.kept);
    let erc = &rig.app.document_state.erc;
    assert!(erc.violations_by_path.is_empty(), "no finding in the core");
    assert!(rig.rows().is_empty(), "no ERC panel row");
    assert!(rig.markers().is_empty(), "no marker on the main canvas");
    assert!(window_markers(rig, window).is_empty(), "none in b's window");
    assert!(no_harness_rows(&rig.app), "no Harness row");
}

/// Whether the live check `check` brings back a finding of `w` on `path`.
fn check_finds(check: &[Message], path: &Path, w: &Wire) -> bool {
    check.iter().any(|message| match message {
        Message::Erc(ErcMsg::Live(LiveErcMsg::Finished { result, .. })) => match &**result {
            Ok(outcome) => {
                (outcome.by_path.get(path)).is_some_and(|found| found.iter().any(|v| finds(v, w)))
            }
            Err(_) => false,
        },
        _ => false,
    })
}

/// #4225, a live check in flight: Clear through the app, then its result,
/// which holds a finding of the edit, lands on no view.
#[test]
fn clearing_refuses_a_live_check_in_flight_whose_result_holds_a_finding() {
    let mut rig = harness_rig();
    let window = all_views_filled(&mut rig);
    let edit = draw_loose_wire(&mut rig, 300.0);
    let check = rig.live_check_out();
    assert!(check_finds(&check, &rig.a, &edit), "a known finding");

    rig.clear();
    assert_all_views_clear(&mut rig, window);
    for message in check {
        let _ = rig.app.update(message);
    }

    assert_all_views_clear(&mut rig, window);
    assert!(!rig.app.ui_state.live_erc.is_running());
}

/// #4225, a debounce timer waiting: Clear through the app, then the old
/// timer starts no check and every view stays clear.
#[test]
fn clearing_makes_a_waiting_live_timer_start_no_check() {
    let mut rig = harness_rig();
    let window = all_views_filled(&mut rig);
    let _edit = draw_loose_wire(&mut rig, 300.0);
    let owed = (rig.app.ui_state.live_erc.pending()).expect("the edit's wait");

    rig.clear();
    assert_all_views_clear(&mut rig, window);
    let elapsed = Message::Erc(ErcMsg::Live(LiveErcMsg::DebounceElapsed(owed)));
    let started = collect_messages(rig.app.update(elapsed));

    assert!(started.is_empty(), "the old timer starts no check");
    let live = &rig.app.ui_state.live_erc;
    assert!(!live.is_running() && live.pending().is_none(), "none owed");
    assert_all_views_clear(&mut rig, window);
}

/// #4225, an edit after Clear: it is owed a fresh check, and the check from
/// before the Clear, arriving after that edit, neither replaces nor merges
/// into the fresh result, whether it comes before or after it.
#[test]
fn a_live_check_from_before_clear_arriving_after_a_new_edit_leaves_the_fresh_result() {
    let mut rig = rig();
    rig.live_on();
    let before = draw_loose_wire(&mut rig, 300.0);
    let old = rig.live_check_out();
    assert!(check_finds(&old, &rig.a, &before), "a known finding");

    rig.clear();
    let after = draw_loose_wire(&mut rig, 500.0);
    assert!(
        rig.app.ui_state.live_erc.pending().is_some(),
        "a fresh wait"
    );
    let fresh = rig.live_check_out();
    for message in old.clone() {
        let _ = rig.app.update(message);
    }
    assert!(rig.filed(&rig.a).is_empty(), "the old check lands nowhere");
    assert!(
        rig.app.ui_state.live_erc.is_running(),
        "the fresh one is out"
    );
    for message in fresh {
        let _ = rig.app.update(message);
    }
    let filed = rig.filed(&rig.a);
    assert!(filed.iter().any(|v| finds(v, &after)), "the fresh finding");
    assert!(!filed.iter().any(|v| finds(v, &before)), "none from before");
    let as_text = |rig: &Rig| -> Vec<String> {
        (rig.filed(&rig.a).iter())
            .map(|v| format!("{v:?}"))
            .collect()
    };
    let fresh_result = as_text(&rig);
    let markers = rig.markers();
    let revision = rig.app.document_state.erc.result_revision;

    for message in old {
        let _ = rig.app.update(message);
    }

    assert_eq!(as_text(&rig), fresh_result, "the fresh result");
    assert_eq!(rig.app.document_state.erc.result_revision, revision);
    assert_eq!(rig.markers(), markers, "the fresh markers");
}

/// #4363 (Hakan): the run of P also filed Q's open tab `b1` clean; closing P
/// must not leave that as a clean run of Q, which was never checked.
#[test]
fn closing_the_kept_runs_project_leaves_no_clean_run_for_another_project() {
    let mut rig = rig();
    let own = rig.app.document_state.projects[0].id;
    let elsewhere = tempfile::tempdir().expect("tempdir");
    add_project(
        &mut rig.app,
        &elsewhere.path().to_string_lossy(),
        &["b1.snxsch", "c1.snxsch"],
    );
    let b1 = elsewhere.path().join("b1.snxsch");
    (rig.app).open_schematic_tab(b1.clone(), "b1".into(), sheet_of(&[]));
    rig.select_tab(rig.a.clone());
    run_erc(&mut rig.app);
    assert!(!rig.filed(&rig.a).is_empty(), "the fixture: P has findings");
    let filed = &rig.app.document_state.erc.violations_by_path;
    assert!(
        filed.get(&b1).is_some_and(Vec::is_empty),
        "the fixture: b1 is filed clean"
    );

    close_project_discarding(&mut rig, own);

    assert!(!rig.app.document_view.panel_ctx.erc_ran, "Q was never run");
    let report = rig
        .app
        .erc_report_options(signex_output::ErcReportFormat::Text);
    assert!(report.violations.is_none(), "the report says not run");
}

/// #4363 (review): closing the kept run's project leaves no row selected in
/// the emptied cache.
#[test]
fn closing_the_kept_runs_project_leaves_no_row_selected() {
    let mut rig = rig();
    let own = rig.app.document_state.projects[0].id;
    let elsewhere = tempfile::tempdir().expect("tempdir");
    add_project(
        &mut rig.app,
        &elsewhere.path().to_string_lossy(),
        &["b1.snxsch"],
    );
    let b1 = elsewhere.path().join("b1.snxsch");
    (rig.app).open_schematic_tab(b1, "b1".into(), sheet_of(&[]));
    rig.select_tab(rig.a.clone());
    run_erc(&mut rig.app);
    let kept = rig.kept;
    select_row_of(&mut rig, kept);

    close_project_discarding(&mut rig, own);

    assert!(rig.app.document_state.erc.violations_by_path.is_empty());
    assert_eq!(rig.app.ui_state.erc_focus_global_index, None);
}

/// #4363 (Hakan): a net waiver picked in an undocked window of Q, with P in
/// the main window, runs ERC for Q; nobody switched projects, so it lands.
#[test]
fn a_net_waiver_picked_in_another_projects_window_lands_its_run() {
    use crate::app::schematic_layout::{LayoutRulesMsg, PanelLayoutMsg, RowMenuTarget};
    let mut rig = rig();
    let elsewhere = tempfile::tempdir().expect("tempdir");
    let (other, b1) = open_a_second_project(&mut rig, elsewhere.path());
    rig.select_tab(b1.clone());
    run_erc(&mut rig.app);
    let window = rig.undock(b1.clone());
    rig.select_tab(rig.a.clone());

    let open = Message::Dock(DockMessage::Panel(PanelMsg::Layout(
        PanelLayoutMsg::RuleOpened(LayoutRulesMsg::RowMenuOpened(RowMenuTarget::ErcFinding(0))),
    )));
    let open = rig.app.scope_dock_message(window, open);
    let _ = rig.app.update(open);
    let waive = Message::Dock(DockMessage::Panel(PanelMsg::ErcNetWaiverSet {
        rule_id: "builtin::dangling_wire".into(),
        net: "N".into(),
        waive: true,
    }));
    let picked = LayoutRulesMsg::RowMenuPicked(Box::new(waive));
    let task = rig.app.update(Message::Erc(ErcMsg::Layout(picked)));
    assert_eq!(rig.app.document_state.erc.run_project, Some(other));
    for message in collect_messages(task) {
        let _ = rig.app.update(message);
    }

    assert!(!rig.app.document_state.erc.running, "the run came back");
    assert!(!rig.app.erc_results_stale(), "the re-run of Q landed");
}
