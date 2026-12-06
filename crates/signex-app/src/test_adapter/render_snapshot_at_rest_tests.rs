//! Epic #2326 decision D10: at rest, the main canvas's render snapshot is the
//! engine's document. Run ERC and Live ERC both pair the active tab's path
//! with `active_render_snapshot()` (`erc_run_inputs`), and that snapshot wins
//! over the engine's copy, so every settled state checks both the equality
//! and that ERC finds the same on either. A state that is not at rest, or a
//! pairing that differs today, is pinned by a test whose name ends `_today`.

mod erc_input_parity;

use std::path::{Path, PathBuf};

use signex_types::schematic::{
    FillType, Label, LabelType, Point, SchDrawing, SchematicSheet, SelectedItem, SelectedKind, Wire,
};

use super::{Origin, Outcome, TestAdapter};
use crate::app::{Message, Signex, TabKind, WindowMsg};
use crate::canvas::CanvasEvent;

/// The rectangle the Properties test types into.
const RECT: u128 = 0x2EC7;

/// A sheet with a wire, a lone global label (an ERC finding) and a
/// rectangle; `extra` more labels tell revisions apart.
fn sheet(extra: usize) -> SchematicSheet {
    let mut labels = vec![Label::new(
        "LONE",
        Point::new(50.8, 50.8),
        LabelType::Global,
    )];
    labels.extend((0..extra).map(|i| {
        let at = Point::new(60.96, 60.96 + 10.16 * i as f64);
        Label::new(format!("EXTRA{i}"), at, LabelType::Global)
    }));
    SchematicSheet {
        uuid: uuid::Uuid::now_v7(),
        paper_size: "A4".into(),
        wires: vec![Wire {
            uuid: uuid::Uuid::now_v7(),
            start: Point::new(10.16, 10.16),
            end: Point::new(30.48, 10.16),
            stroke_width: 0.0,
            color: None,
            locked: false,
            unknown_columns: Default::default(),
        }],
        labels,
        drawings: vec![SchDrawing::Rect {
            uuid: uuid::Uuid::from_u128(RECT),
            start: Point::new(100.0, 100.0),
            end: Point::new(120.0, 110.0),
            width: 0.2,
            fill: FillType::None,
            stroke_color: None,
            locked: false,
        }],
        ..Default::default()
    }
}

fn sheet_text(extra: usize) -> String {
    signex_types::format::SnxSchematic::new(sheet(extra))
        .write_string()
        .expect("encode the sheet")
}

fn board_text() -> String {
    let board = signex_types::pcb::PcbBoard {
        sketch: None,
        stackup: None,
        rooms: Vec::new(),
        options: Default::default(),
        unknown: Default::default(),
        uuid: uuid::Uuid::now_v7(),
        version: 1,
        generator: "signex-test".into(),
        thickness: 1.6,
        outline: vec![],
        layers: vec![],
        setup: None,
        nets: vec![],
        footprints: vec![],
        segments: vec![],
        vias: vec![],
        zones: vec![],
        graphics: vec![],
        texts: vec![],
        free: Default::default(),
    };
    signex_types::format::SnxPcb::new(board)
        .write_string()
        .expect("encode the board")
}

fn project_data(dir: &Path) -> signex_types::project::ProjectData {
    let entry = |name: &str| signex_types::project::SheetEntry {
        name: name.into(),
        filename: name.into(),
        symbols_count: 0,
        wires_count: 0,
        labels_count: 0,
        unknown: Default::default(),
    };
    signex_types::project::ProjectData {
        document_id: None,
        description: None,
        name: "P".into(),
        dir: dir.to_string_lossy().into_owned(),
        schematic_root: Some("a.snxsch".into()),
        pcb_file: Some("board.snxpcb".into()),
        sheets: vec![entry("a.snxsch"), entry("b.snxsch")],
        variant_definitions: Vec::new(),
        active_variant: None,
        variant_settings: Default::default(),
        libraries: Vec::new(),
        enable_git: false,
        net_classes: Vec::new(),
        rules: None,
        annotation: None,
        schematic_defaults: Default::default(),
        project_defaults: Default::default(),
        agent_journal: Default::default(),
        schematic_design: Default::default(),
        fab_outputs: None,
        router_tool_diameter: None,
        bom_alternates: Vec::new(),
        requirements: Default::default(),
        parameters: Default::default(),
        lib_symbols: Default::default(),
        extensions: Default::default(),
        unknown: Default::default(),
    }
}

/// An open project with the board, `b` and `a` opened from the tree in that
/// order, so `a` is the active tab.
struct Fixture {
    adapter: TestAdapter,
    a: PathBuf,
    b: PathBuf,
    board: PathBuf,
}

fn fixture() -> Fixture {
    fixture_with(sheet(0))
}

/// [`fixture`] with `a` (the project root) written as `a_sheet`.
fn fixture_with(a_sheet: SchematicSheet) -> Fixture {
    let adapter = TestAdapter::new();
    let dir = adapter.root().join("P");
    std::fs::create_dir_all(&dir).expect("the project folder");
    let (a, b, board) = (
        dir.join("a.snxsch"),
        dir.join("b.snxsch"),
        dir.join("board.snxpcb"),
    );
    let a_text = signex_types::format::SnxSchematic::new(a_sheet)
        .write_string()
        .expect("encode a");
    std::fs::write(&a, a_text).expect("write a");
    std::fs::write(&b, sheet_text(0)).expect("write b");
    std::fs::write(&board, board_text()).expect("write the board");
    let project = dir.join("P.snxprj");
    signex_types::project::write_project(&project, &project_data(&dir)).expect("write the project");
    let mut fx = Fixture {
        adapter,
        a,
        b,
        board,
    };
    let open = format!("path={}", project.display());
    fx.run("open_document", &[&open], Origin::Person);
    for path in [fx.board.clone(), fx.b.clone(), fx.a.clone()] {
        let read = fx.adapter.open_from_tree(&path).expect("the tree opens it");
        fx.adapter.deliver(read).expect("the read finishes");
    }
    fx
}

impl Fixture {
    fn app(&self) -> &Signex {
        &self.adapter.app
    }

    fn run(&mut self, id: &str, args: &[&str], origin: Origin) {
        let (outcome, pending) = self.adapter.execute(id, args, origin);
        assert_eq!(outcome, Outcome::Ran, "{id} {args:?} runs");
        self.adapter.deliver(pending).expect("its work finishes");
    }

    fn send(&mut self, message: Message) {
        self.adapter
            .driver
            .send(&mut self.adapter.app, message)
            .expect("the message settles");
    }

    fn place_text(&mut self, path: &Path, origin: Origin) {
        let document = format!("document={}", path.display());
        let args = ["at=20.32,20.32", "text=d10", document.as_str()];
        self.run("place_text", &args, origin);
    }

    fn labels(&self, path: &Path) -> usize {
        self.app().document_state.engines[path]
            .document()
            .labels
            .len()
    }

    fn notes(&self, path: &Path) -> usize {
        self.app().document_state.engines[path]
            .document()
            .text_notes
            .len()
    }
}

fn same(left: &SchematicSheet, right: &SchematicSheet) -> bool {
    serde_json::to_value(left).expect("encode") == serde_json::to_value(right).expect("encode")
}

/// The sheet's findings, order-free.
fn findings(sheet: &SchematicSheet) -> Vec<String> {
    let mut found: Vec<String> = signex_erc::run(sheet)
        .iter()
        .map(|v| format!("{v:?}"))
        .collect();
    found.sort();
    found
}

/// The pair `erc_run_inputs` builds: the active tab's path and the main
/// canvas's render snapshot.
fn erc_pair(app: &Signex) -> (&Path, Option<&SchematicSheet>) {
    let ds = &app.document_state;
    let tab = &ds.tabs[ds.active_tab];
    (&tab.path, app.active_render_snapshot())
}

/// D10 at rest: the snapshot ERC reads is the engine's document of the path
/// it is filed under, and ERC finds the same on both.
fn assert_at_rest(app: &Signex, state: &str) {
    let (path, snapshot) = erc_pair(app);
    let snapshot = snapshot.unwrap_or_else(|| panic!("{state}: no render snapshot"));
    let engine = (app.document_state.engines.get(path))
        .unwrap_or_else(|| panic!("{state}: no engine for {}", path.display()));
    let document = engine.document();
    assert!(
        same(snapshot, document),
        "{state}: the render snapshot is not the engine document"
    );
    assert_eq!(
        findings(snapshot),
        findings(document),
        "{state}: ERC differs between the render snapshot and the engine"
    );
}

#[test]
fn render_snapshot_at_rest_after_a_fresh_open() {
    let fx = fixture();
    assert_eq!(erc_pair(fx.app()).0, fx.a.as_path(), "a is active");
    let document = fx.app().document_state.engines[&fx.a].document();
    assert!(!findings(document).is_empty(), "the fixture has a finding");
    assert_at_rest(fx.app(), "fresh open");
}

#[test]
fn render_snapshot_at_rest_after_an_edit_its_undo_and_its_redo() {
    let mut fx = fixture();
    let document = format!("document={}", fx.a.display());
    fx.place_text(&fx.a.clone(), Origin::Person);
    assert_eq!(fx.notes(&fx.a), 1, "the edit landed");
    assert_at_rest(fx.app(), "after an edit");
    fx.run("undo", &[&document], Origin::Person);
    assert_eq!(fx.notes(&fx.a), 0, "the undo landed");
    assert_at_rest(fx.app(), "after undo");
    fx.run("redo", &[&document], Origin::Person);
    assert_eq!(fx.notes(&fx.a), 1, "the redo landed");
    assert_at_rest(fx.app(), "after redo");
}

#[test]
fn render_snapshot_at_rest_after_an_agent_edit_list_settles() {
    let mut fx = fixture();
    let document = format!("document={}", fx.a.display());
    let read = (fx.adapter.query("read_document", &[&document])).expect("read_document");
    let revision = format!("expect_revision={}", read["revision"]);
    let edits = r#"edits=[{"id":"place_text","args":{"at":[20.32,20.32],"text":"d10"}},{"id":"place_junction","args":{"at":[20.32,10.16]}}]"#;
    fx.run("apply_edits", &[&document, &revision, edits], Origin::Agent);
    assert_eq!(fx.notes(&fx.a), 1, "the edit list landed");
    assert!(
        fx.app().document_state.agent_edits.target.is_none(),
        "the run ended"
    );
    assert_at_rest(fx.app(), "after an agent edit list");
}

#[test]
fn render_snapshot_at_rest_after_a_reload_from_disk() {
    let mut fx = fixture();
    let a = fx.a.clone();
    fx.place_text(&a, Origin::Person);
    std::fs::write(&a, sheet_text(2)).expect("change the file under the open sheet");
    // The save finds the drift itself and puts up the card.
    fx.run(
        "save_document",
        &[&format!("document={}", a.display())],
        Origin::Person,
    );
    assert!(
        fx.app().document_view.error_notice.is_some(),
        "the card is up"
    );
    fx.send(Message::Overlay(
        crate::app::OverlayMsg::DiskConflictReloadChosen,
    ));
    assert_eq!(fx.labels(&a), 3, "the file was reloaded");
    assert_at_rest(fx.app(), "after reload from disk");
}

#[test]
fn render_snapshot_at_rest_after_a_history_restore() {
    signex_library::git_identity::test_identity::install();
    let mut fx = fixture();
    let a = fx.a.clone();
    std::fs::write(&a, sheet_text(1)).expect("the version to restore");
    let repo = signex_library::adapters::local_git_project::LocalGitProjectAdapter::open_or_init(
        a.parent().expect("the project folder").to_path_buf(),
    )
    .expect("a repository");
    let sha = repo
        .commit_path(Path::new("a.snxsch"), "the version to restore")
        .expect("commit")
        .expect("a commit is made")
        .to_string();
    std::fs::write(&a, sheet_text(0)).expect("the file as open");
    let restore = fx.adapter.restore(&a, &sha).expect("the restore starts");
    fx.adapter.deliver(restore).expect("the restore finishes");
    assert_eq!(fx.labels(&a), 2, "the restored version is open");
    assert_at_rest(fx.app(), "after History restore");
}

#[test]
fn render_snapshot_at_rest_after_a_tab_switch() {
    let mut fx = fixture();
    fx.place_text(&fx.a.clone(), Origin::Person);
    let b = fx.b.clone();
    fx.adapter.activate(&b).expect("b has a tab");
    assert_eq!(erc_pair(fx.app()).0, b.as_path(), "b is active");
    assert_at_rest(fx.app(), "after a switch to b");
    let a = fx.a.clone();
    fx.adapter.activate(&a).expect("a has a tab");
    assert_eq!(fx.notes(&a), 1);
    assert_at_rest(fx.app(), "after a switch back to a");
}

/// With the board active the main canvas holds no sheet, so the zip in
/// `erc_run_inputs` pairs nothing: ERC reads every sheet from its engine and
/// files nothing under the board's path.
#[test]
fn render_snapshot_with_a_pcb_tab_active_is_none_and_erc_files_nothing_under_the_board() {
    let mut fx = fixture();
    let board = fx.board.clone();
    fx.adapter.activate(&board).expect("the board has a tab");
    let app = &fx.adapter.app;
    let ds = &app.document_state;
    assert!(matches!(ds.tabs[ds.active_tab].kind, TabKind::Pcb));
    let (path, snapshot) = erc_pair(app);
    assert_eq!(path, board.as_path());
    assert!(
        !ds.engines.contains_key(&board),
        "a board has no sheet engine"
    );
    assert!(snapshot.is_none(), "the main canvas holds no sheet");
    fx.adapter.app.run_erc_blocking();
    let filed = &fx.adapter.app.document_state.erc.violations_by_path;
    assert!(
        !filed.contains_key(&board),
        "nothing is filed under the board"
    );
    let a = filed
        .get(&fx.a)
        .expect("a is still checked from its engine");
    assert!(!a.is_empty(), "a's finding is filed under a");
}

impl Fixture {
    /// Undock the tab showing `path` and focus its window; the window's id.
    fn undock(&mut self, path: &Path) -> iced::window::Id {
        let index = (self.app().document_state.tabs.iter())
            .position(|tab| tab.path == path)
            .expect("the sheet's tab");
        self.send(Message::Window(WindowMsg::UndockTab(index)));
        let window = (self.app().interaction_state.canvases.keys().next().copied())
            .expect("the undocked window has a canvas");
        self.send(Message::Window(WindowMsg::WindowFocused(window)));
        window
    }

    /// Move the wire of the sheet in `window` 10.16 mm right, from its canvas.
    fn move_wire_in(&mut self, window: iced::window::Id) {
        for event in [
            CanvasEvent::Clicked {
                world_x: 20.32,
                world_y: 10.16,
            },
            CanvasEvent::MoveSelected {
                dx: 10.16,
                dy: 0.0,
                connections: crate::canvas::MoveConnections::Preference,
            },
        ] {
            self.send(Message::CanvasEventInWindow {
                window_id: window,
                event,
            });
        }
    }

    /// Undo or redo typed in `window` (the history-step route, #1546).
    fn step_in(&mut self, window: iced::window::Id, id: &str) {
        let command = crate::keymap::AppCommandId::new(id).expect("an id");
        let args = crate::app::command::CommandArgs::none();
        let app = &mut self.adapter.app;
        let (outcome, task) = app.dispatch_command_reporting(&command, args, Some(window));
        assert!(
            matches!(outcome, crate::app::command::CommandOutcome::Ran),
            "{id} runs in the window"
        );
        (self.adapter.driver.settle(app, task)).expect("its work finishes");
    }

    fn wire_start_x(&self, path: &Path) -> f64 {
        self.app().document_state.engines[path].document().wires[0]
            .start
            .x
    }

    /// The canvas of `window` draws its sheet as the engine holds it.
    fn assert_window_level(&self, window: iced::window::Id, path: &Path, state: &str) {
        let app = self.app();
        let own = (app.interaction_state.canvases[&window].active_snapshot())
            .unwrap_or_else(|| panic!("{state}: the undocked canvas draws no sheet"));
        assert!(
            same(own, app.document_state.engines[path].document()),
            "{state}: the undocked canvas is not level with its engine"
        );
    }
}

/// An edit, undo and redo made in the focused undocked window of b swap b
/// into the main slots while they run; main's tab (a) comes back and its
/// snapshot stays a's engine document.
#[test]
fn render_snapshot_at_rest_after_edits_in_a_focused_detached_sheet_window() {
    let mut fx = fixture();
    let (a, b) = (fx.a.clone(), fx.b.clone());
    let window = fx.undock(&b);
    assert_eq!(erc_pair(fx.app()).0, a.as_path(), "main shows a");
    for (step, start_x) in [("edit", 20.32), ("undo", 10.16), ("redo", 20.32)] {
        match step {
            "edit" => fx.move_wire_in(window),
            id => fx.step_in(window, id),
        }
        assert_eq!(fx.wire_start_x(&b), start_x, "{step} reached b");
        assert_eq!(fx.wire_start_x(&a), 10.16, "{step} left a alone");
        assert_eq!(erc_pair(fx.app()).0, a.as_path(), "{step}: main is on a");
        assert_at_rest(fx.app(), &format!("after {step} in b's window"));
        fx.assert_window_level(window, &b, step);
    }
}

/// The only docked tab undocked: main keeps showing the sheet the window
/// edits, so the main canvas is refreshed after each in-window step.
#[test]
fn render_snapshot_at_rest_when_main_shows_the_sheet_its_detached_window_edits() {
    let mut fx = fixture();
    let a = fx.a.clone();
    for path in [fx.board.clone(), fx.b.clone()] {
        fx.adapter.activate(&path).expect("a tab");
        fx.run("close_active_document", &[], Origin::Person);
    }
    assert_eq!(fx.app().document_state.tabs.len(), 1, "only a is left");
    let window = fx.undock(&a);
    assert_eq!(erc_pair(fx.app()).0, a.as_path(), "main still shows a");
    for (step, start_x) in [("edit", 20.32), ("undo", 10.16), ("redo", 20.32)] {
        match step {
            "edit" => fx.move_wire_in(window),
            id => fx.step_in(window, id),
        }
        assert_eq!(fx.wire_start_x(&a), start_x, "{step} reached a");
        assert_at_rest(fx.app(), &format!("after {step} in a's window"));
        fx.assert_window_level(window, &a, step);
    }
}

/// Mid-drag the dragged item is drawn as a preview over the canvas; the
/// snapshot and the engine both still hold it where it was.
#[test]
fn render_snapshot_mid_drag_still_equals_the_engine_today() {
    let mut fx = fixture();
    fx.send(Message::CanvasEvent(CanvasEvent::Clicked {
        world_x: 20.32,
        world_y: 10.16,
    }));
    assert!(
        !fx.app()
            .interaction_state
            .active_canvas()
            .selected
            .is_empty()
    );
    for x in [22.86_f32, 25.4] {
        fx.send(Message::CanvasEvent(CanvasEvent::CursorAt {
            x,
            y: 15.24,
            zoom_pct: 100.0,
        }));
        fx.send(Message::Ui(crate::app::UiMsg::DragMove(x, 15.24)));
    }
    let app = fx.app();
    let (_, snapshot) = erc_pair(app);
    let snapshot = snapshot.expect("a snapshot");
    for sheet in [snapshot, app.document_state.engines[&fx.a].document()] {
        let wire = &sheet.wires[0];
        assert_eq!((wire.start.x, wire.start.y), (10.16, 10.16), "not moved");
        assert_eq!((wire.end.x, wire.end.y), (30.48, 10.16), "not moved");
    }
    assert_at_rest(app, "mid-drag");
}

/// A typed, uncommitted value in Properties is previewed in the engine
/// itself (`Engine::preview_drawing`), so the snapshot follows it.
#[test]
fn render_snapshot_during_a_live_drawing_edit_still_equals_the_engine_today() {
    let mut fx = fixture();
    // A click on the rectangle's left edge selects it.
    fx.send(Message::CanvasEvent(CanvasEvent::Clicked {
        world_x: 100.0,
        world_y: 105.0,
    }));
    assert_eq!(
        fx.app().interaction_state.active_canvas().selected,
        vec![SelectedItem::new(
            uuid::Uuid::from_u128(RECT),
            SelectedKind::Drawing
        )],
        "the click selected the rectangle"
    );
    fx.send(Message::Dock(crate::dock::DockMessage::Panel(
        crate::panels::PanelMsg::DrawingFieldTyping(
            crate::panels::DrawingFieldId::RectWidth,
            "45".into(),
        ),
    )));
    let app = fx.app();
    assert!(app.document_view.live_drawing_edit.is_some(), "a live edit");
    let SchDrawing::Rect { start, end, .. } =
        &app.document_state.engines[&fx.a].document().drawings[0]
    else {
        panic!("the rectangle")
    };
    assert_eq!(
        (end.x - start.x).abs(),
        45.0,
        "the preview is in the engine"
    );
    assert_at_rest(app, "during a live drawing edit");
}
