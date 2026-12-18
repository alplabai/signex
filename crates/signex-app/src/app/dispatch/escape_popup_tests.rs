//! #4039: the editor's own dialogs, cards and menus outside the overlay
//! ladder close on Esc before the editor's tool is left, as before the Esc
//! was split for extension panels. Each test opens one, presses Esc once
//! and checks that exactly it closed and the tool stayed. With an extension
//! panel on screen that answers every Esc, the host's dialog still closes
//! first; the panel takes the next Esc.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use iced::widget::Space;
use iced::{Element, Task, Widget as _};
use signex_engine::pcb::dxf::DxfSource;

use crate::app::state::DxfSketchTarget;
use crate::app::{DxfImportMsg, InputMsg, Message, PcbMsg, Signex, TabInfo, TabKind};
use crate::dock::PanelPosition;
use crate::extension::{
    Extension, ExtensionHost, ExtensionId, ExtensionMsg, ExtensionPoints, ExtensionView,
    ViewContext,
};
use crate::library::editor::footprint::parameters_table::ParametersTableState;
use crate::library::editor::footprint::state::context_menu::{
    FootprintContextMenuState, FootprintContextTarget,
};
use crate::library::editor::footprint::state::sketch_overlay::{CanvasMenu, MenuTarget};
use crate::library::editor::footprint::{EditorMode, PadsTool, SketchTool};
use crate::library::editor::symbol::canvas::SymbolTool;
use crate::library::editor::symbol::state::{SymbolContextMenuState, SymbolContextTarget};

/// A 10 x 10 mm square on OUTLINE.
const FILE: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nLINE\n8\nOUTLINE\n10\n0\n20\n0\n11\n10\n21\n0\n\
0\nLINE\n8\nOUTLINE\n10\n10\n20\n0\n11\n10\n21\n10\n\
0\nLINE\n8\nOUTLINE\n10\n10\n20\n10\n11\n0\n21\n10\n\
0\nLINE\n8\nOUTLINE\n10\n0\n20\n10\n11\n0\n21\n0\n\
0\nENDSEC\n0\nEOF\n";

const PANEL: &str = "ext.answers.panel";

fn esc(app: &mut Signex) {
    let _ = app.update(Message::Input(InputMsg::EscapePressed { window: None }));
}

fn quiet(app: Signex) -> Signex {
    let mut app = app;
    app.ui_state.first_run_tour_open = false;
    assert!(app.escape_overlay_message().is_none(), "fixture: quiet");
    app
}

/// An app whose active tab edits an empty footprint with Place Pad armed.
fn footprint_app(app: Signex) -> (Signex, PathBuf) {
    let mut app = quiet(app);
    let path = std::env::temp_dir().join("esc-popup-4039.snxfpt");
    let file =
        signex_library::FootprintFile::from_footprint(signex_library::Footprint::empty("fp"));
    let mut editor = crate::app::FootprintDocument::new(path.clone(), file);
    editor.gui.state.pads_tool = PadsTool::PlacePad;
    app.document_state
        .footprint_editors
        .insert(path.clone(), editor);
    app.document_state.tabs.push(TabInfo {
        title: "fp".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::FootprintEditor(path.clone()),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    (app, path)
}

/// An app whose active tab edits an empty symbol with Add Pin armed.
fn symbol_app(app: Signex) -> (Signex, PathBuf) {
    let mut app = quiet(app);
    let path = std::env::temp_dir().join("esc-popup-4039.snxsym");
    let mut editor = crate::app::SymbolDocument::new(
        path.clone(),
        signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("T")),
    );
    editor.gui.tool = SymbolTool::AddPin;
    app.document_state
        .symbol_editors
        .insert(path.clone(), editor);
    app.document_state.tabs.push(TabInfo {
        title: "sym".to_string(),
        path: path.clone(),
        project_id: None,
        kind: TabKind::SymbolEditor(path.clone()),
    });
    app.document_state.active_tab = app.document_state.tabs.len() - 1;
    (app, path)
}

fn plain() -> Signex {
    Signex::new().0
}

fn footprint<'a>(app: &'a Signex, path: &PathBuf) -> &'a crate::app::FootprintDocument {
    &app.document_state.footprint_editors[path]
}

fn symbol<'a>(app: &'a Signex, path: &PathBuf) -> &'a crate::app::SymbolDocument {
    &app.document_state.symbol_editors[path]
}

fn open_align(app: &mut Signex, path: &PathBuf) {
    let editor = app.document_state.footprint_editors.get_mut(path).unwrap();
    editor.gui.state.align_modal = Some(Default::default());
}

fn open_move_by(app: &mut Signex, path: &PathBuf) {
    let editor = app.document_state.symbol_editors.get_mut(path).unwrap();
    editor.gui.move_by = Some(Default::default());
}

#[test]
fn esc_closes_the_footprint_import_dxf_card_and_leaves_the_sketch_tool() {
    let (mut app, path) = footprint_app(plain());
    {
        let state = &mut app.document_state.footprint_editors.get_mut(&path).unwrap();
        state.gui.state.mode = EditorMode::Sketch;
        state.gui.state.active_tool = SketchTool::Line;
    }
    let source = DxfSource::read(FILE).expect("the file reads");
    let _ = app.update(Message::Pcb(PcbMsg::DxfImport(DxfImportMsg::SketchRead {
        target: DxfSketchTarget::Footprint(path.clone()),
        path: PathBuf::from("lid.dxf"),
        source: Ok(Arc::new(source)),
    })));
    assert!(
        app.interaction_state
            .footprint_dxf_dialogs
            .contains_key(&path),
        "fixture: the card is open"
    );
    esc(&mut app);
    assert!(
        !app.interaction_state
            .footprint_dxf_dialogs
            .contains_key(&path),
        "the card closed"
    );
    assert_eq!(
        footprint(&app, &path).gui.state.active_tool,
        SketchTool::Line
    );
}

#[test]
fn esc_closes_the_footprint_align_dialog_and_leaves_the_tool() {
    let (mut app, path) = footprint_app(plain());
    open_align(&mut app, &path);
    esc(&mut app);
    let state = &footprint(&app, &path).gui.state;
    assert!(state.align_modal.is_none(), "Align… closed");
    assert_eq!(state.pads_tool, PadsTool::PlacePad, "the tool stays");
}

fn open_footprint_menu(app: &mut Signex, path: &PathBuf) {
    let editor = app.document_state.footprint_editors.get_mut(path).unwrap();
    editor.gui.state.context_menu = Some(FootprintContextMenuState {
        x: 1.0,
        y: 2.0,
        target: FootprintContextTarget::Empty,
        submenu: None,
    });
}

#[test]
fn esc_closes_the_footprint_context_menu_and_leaves_the_tool() {
    let (mut app, path) = footprint_app(plain());
    open_footprint_menu(&mut app, &path);
    esc(&mut app);
    let state = &footprint(&app, &path).gui.state;
    assert!(state.context_menu.is_none(), "the menu closed");
    assert_eq!(state.pads_tool, PadsTool::PlacePad, "the tool stays");
}

#[test]
fn esc_closes_the_symbol_move_by_dialog_and_leaves_the_tool() {
    let (mut app, path) = symbol_app(plain());
    open_move_by(&mut app, &path);
    esc(&mut app);
    let gui = &symbol(&app, &path).gui;
    assert!(gui.move_by.is_none(), "Move Selection By closed");
    assert_eq!(gui.tool, SymbolTool::AddPin, "the tool stays");
}

#[test]
fn esc_closes_the_symbol_context_menu_and_leaves_the_tool() {
    let (mut app, path) = symbol_app(plain());
    let editor = app.document_state.symbol_editors.get_mut(&path).unwrap();
    editor.gui.context_menu = Some(SymbolContextMenuState {
        x: 1.0,
        y: 2.0,
        target: SymbolContextTarget::Empty,
        open_submenu: None,
    });
    esc(&mut app);
    let gui = &symbol(&app, &path).gui;
    assert!(gui.context_menu.is_none(), "the menu closed");
    assert_eq!(gui.tool, SymbolTool::AddPin, "the tool stays");
}

// ── With an extension panel that answers every Esc ─────────────────

#[derive(Debug)]
struct Taken;

pub(in crate::app) type Count = Arc<Mutex<usize>>;

struct Answers {
    owner: ExtensionId,
    taken: Count,
}

impl ExtensionView for Answers {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        Space::new().boxed()
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if message.payload::<Taken>().is_some() {
            *self.taken.lock().expect("taken") += 1;
        }
        Task::none()
    }

    fn escape(&self, _cx: ViewContext<'_>) -> Option<ExtensionMsg> {
        Some(ExtensionMsg::for_view(self.owner.clone(), PANEL, Taken))
    }
}

struct Ext(Count);

impl Extension for Ext {
    fn name(&self) -> &str {
        "answers"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let view = Answers {
            owner: points.owner().clone(),
            taken: Arc::clone(&self.0),
        };
        points
            .panels
            .add(
                PANEL,
                signex_i18n::ids::PANELS_KIND_TODO,
                PanelPosition::Right,
                view,
            )
            .expect("the panel");
    }
}

/// Install the answering panel's extension in `app` and open the panel in
/// front; what counts the answers it receives.
pub(in crate::app) fn add_answering_panel(app: &mut Signex) -> Count {
    let taken = Count::default();
    let host = ExtensionHost::install(vec![Box::new(Ext(Arc::clone(&taken)))]).expect("installs");
    app.install_extensions(host);
    let kind = app.extensions().panel(PANEL).expect("registered");
    let _ = app.update(kind.open_message());
    assert!(
        app.extension_panel_escape().is_some(),
        "fixture: the panel is shown and answers"
    );
    taken
}

/// An app with the answering panel open in front.
fn with_panel() -> (Signex, Count) {
    let (mut app, _boot) = Signex::new();
    app.ui_state.first_run_tour_open = false;
    let taken = add_answering_panel(&mut app);
    (app, taken)
}

/// How many answers the panel received.
pub(in crate::app) fn taken(count: &Count) -> usize {
    *count.lock().expect("taken")
}

#[test]
fn align_closes_before_an_answering_extension_panel() {
    let (app, count) = with_panel();
    let (mut app, path) = footprint_app(app);
    open_align(&mut app, &path);
    esc(&mut app);
    assert!(footprint(&app, &path).gui.state.align_modal.is_none());
    assert_eq!(taken(&count), 0, "the host's dialog took the Esc");

    esc(&mut app);
    assert_eq!(taken(&count), 1, "then the panel");
    assert_eq!(
        footprint(&app, &path).gui.state.pads_tool,
        PadsTool::PlacePad,
        "and the tool stays"
    );
}

#[test]
fn move_by_closes_before_an_answering_extension_panel() {
    let (app, count) = with_panel();
    let (mut app, path) = symbol_app(app);
    open_move_by(&mut app, &path);
    esc(&mut app);
    assert!(symbol(&app, &path).gui.move_by.is_none());
    assert_eq!(taken(&count), 0, "the host's dialog took the Esc");

    esc(&mut app);
    assert_eq!(taken(&count), 1, "then the panel");
    assert_eq!(symbol(&app, &path).gui.tool, SymbolTool::AddPin);
}

#[test]
fn the_footprint_context_menu_closes_before_an_answering_extension_panel() {
    let (app, count) = with_panel();
    let (mut app, path) = footprint_app(app);
    open_footprint_menu(&mut app, &path);
    esc(&mut app);
    let state = &footprint(&app, &path).gui.state;
    assert!(state.context_menu.is_none(), "the menu closed");
    assert_eq!(state.pads_tool, PadsTool::PlacePad, "the tool stays");
    assert_eq!(taken(&count), 0, "the host's menu took the Esc");
}

#[test]
fn the_parameters_tables_row_menu_closes_before_an_answering_extension_panel() {
    let (app, count) = with_panel();
    let (mut app, path) = footprint_app(app);
    {
        let state = &mut app
            .document_state
            .footprint_editors
            .get_mut(&path)
            .unwrap()
            .gui
            .state;
        state.mode = EditorMode::Sketch;
        state.parameters_table = Some(Box::new(ParametersTableState {
            menu: Some("d".to_string()),
            ..ParametersTableState::default()
        }));
    }
    esc(&mut app);
    let table = footprint(&app, &path).gui.state.parameters_table.as_ref();
    assert!(
        table.is_some_and(|table| table.menu.is_none()),
        "the row menu closed and the table stays: {table:?}"
    );
    assert_eq!(taken(&count), 0, "the host's menu took the Esc");
}

#[test]
fn the_sketch_overlays_menu_closes_before_an_answering_extension_panel() {
    let (app, count) = with_panel();
    let (mut app, path) = footprint_app(app);
    {
        let state = &mut app
            .document_state
            .footprint_editors
            .get_mut(&path)
            .unwrap()
            .gui
            .state;
        state.mode = EditorMode::Sketch;
        state.sketch_overlay.menu = Some(CanvasMenu {
            target: MenuTarget::Constraint(signex_sketch::id::ConstraintId::new()),
            x: 10.0,
            y: 10.0,
        });
    }
    esc(&mut app);
    let state = &footprint(&app, &path).gui.state;
    assert!(state.sketch_overlay.menu.is_none(), "the menu closed");
    assert_eq!(taken(&count), 0, "the host's menu took the Esc");
}
