//! The active context (#3085): what an installed extension reads of the
//! active project, the focused document and its selection, and the one
//! message per frame that tells it of a change.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use iced::{Element, Task, Widget as _};
use signex_types::document_id::DocumentId;
use signex_types::pcb::PcbBoard;
use signex_types::schematic::SchematicSheet;
use signex_widgets::text;
use uuid::Uuid;

use super::*;
use crate::app::{DocumentKey, LoadedProject, ProjectId, Signex, UiMsg};
use crate::canvas::CanvasSlot;

const NAME: &str = "watch";
const PANEL: &str = "ext.watch.view";
const PROJECT_ID: u128 = 0x0190_0000_0000_7000_8000_0000_0000_0001;
const OTHER_PROJECT_ID: u128 = 0x0190_0000_0000_7000_8000_0000_0000_0002;
const SHEET_A: u128 = 0x0190_0000_0000_7000_8000_0000_0000_00a0;
const SHEET_B: u128 = 0x0190_0000_0000_7000_8000_0000_0000_00b0;
const WIRE: u128 = 0x0190_0000_0000_7000_8000_0000_0000_0011;
const LABEL: u128 = 0x0190_0000_0000_7000_8000_0000_0000_0012;
const BOARD_A: u128 = 0x0190_0000_0000_7000_8000_0000_0000_00c0;
const BOARD_B: u128 = 0x0190_0000_0000_7000_8000_0000_0000_00d0;
const FOOTPRINT: u128 = 0x0190_0000_0000_7000_8000_0000_0000_0020;

/// The contexts each `ContextChanged` the extension received carried.
type Heard = Arc<Mutex<Vec<ExtensionContext>>>;

struct Watcher {
    heard: Heard,
}

impl Extension for Watcher {
    fn name(&self) -> &str {
        NAME
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let title = MessageId::extension("ext-watch-title").expect("an extension id");
        points
            .panels
            .add(PANEL, title, PanelPosition::Right, SelectionCount)
            .expect("the panel registers");
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if let Some(changed) = message.payload::<ContextChanged>() {
            let mut heard = self.heard.lock().expect("heard");
            heard.push(changed.context().clone());
        }
        Task::none()
    }
}

/// A panel that shows how many objects are selected.
struct SelectionCount;

impl ExtensionView for SelectionCount {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        let count = format!("{} selected", cx.context.selection.len());
        text(signex_i18n::UserText::new(count)).boxed()
    }
}

fn app_with_watcher() -> (Signex, Heard) {
    let heard = Heard::default();
    let watcher = Watcher {
        heard: Arc::clone(&heard),
    };
    let host = ExtensionHost::install(vec![Box::new(watcher)]).expect("installs");
    let (app, _boot) = Signex::new();
    (app.with_extensions(host), heard)
}

fn uid(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn folder() -> PathBuf {
    std::env::temp_dir().join("snx-3085").join("board")
}

fn sheet_path(name: &str) -> PathBuf {
    folder().join(name)
}

/// The project `Board` in [`folder`], made the active one.
fn open_project(app: &mut Signex) -> ProjectId {
    open_project_in(app, PROJECT_ID, "Board", &folder())
}

/// The project `name` with the id `project` in `dir`, made the active one.
fn open_project_in(app: &mut Signex, project: u128, name: &str, dir: &Path) -> ProjectId {
    let data = serde_json::from_value(serde_json::json!({
        "document_id": uid(project).to_string(),
        "name": name,
        "dir": dir.display().to_string(),
        "schematic_root": "a.snxsch",
        "sheets": [
            {"name": "A", "filename": "a.snxsch"},
            {"name": "B", "filename": "b.snxsch"}
        ],
        "pcb_file": null,
    }))
    .expect("project data");
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: dir.join(format!("{}.snxprj", name.to_lowercase())),
        data,
        pending_libraries: std::collections::HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);
    id
}

/// Open the sheet `name` in [`folder`] with the id `sheet` in a tab of its
/// own, in front.
fn open_sheet(app: &mut Signex, name: &str, sheet: u128) {
    open_sheet_at(app, sheet_path(name), sheet);
}

/// Open the sheet at `path` with the id `sheet` as a sheet read from disk
/// is opened (`open_schematic_tab`), in front: the tab's `project_id` is
/// the app's own.
fn open_sheet_at(app: &mut Signex, path: PathBuf, sheet: u128) {
    let name = path
        .file_name()
        .expect("a file")
        .to_string_lossy()
        .into_owned();
    let sheet = SchematicSheet {
        uuid: uid(sheet),
        paper_size: "A4".to_owned(),
        ..Default::default()
    };
    app.open_schematic_tab(path.clone(), name, sheet);
    assert_eq!(
        app.document_state.active_path.as_deref(),
        Some(path.as_path())
    );
}

fn select(app: &mut Signex, items: &[(u128, SelectedKind)]) {
    app.interaction_state.active_canvas_mut().selected = items
        .iter()
        .map(|(id, kind)| SelectedItem::new(uid(*id), *kind))
        .collect();
}

/// Any message, so the update loop reads the context afterwards.
fn settle(app: &mut Signex) {
    let _ = app.update(Message::Ui(UiMsg::Noop));
}

/// The frame tick the subscription sends while a change is owed.
fn frame(app: &mut Signex) {
    let _ = app.update(Message::Ui(UiMsg::ExtensionContextTicked));
}

fn heard(heard: &Heard) -> Vec<ExtensionContext> {
    heard.lock().expect("heard").clone()
}

fn sheet_selection(items: &[(u128, SelectedKind)]) -> Vec<SelectedObject> {
    items
        .iter()
        .map(|(id, kind)| SelectedObject::Sheet(SelectedItem::new(uid(*id), *kind)))
        .collect()
}

fn revision(app: &Signex, path: &Path) -> u64 {
    app.document_state.engines[path].revision()
}

#[test]
fn an_extension_reads_the_project_the_document_and_the_selection_and_hears_each_change() {
    let (mut app, seen) = app_with_watcher();

    open_project(&mut app);
    settle(&mut app);
    assert!(heard(&seen).is_empty(), "a change waits for the frame");
    frame(&mut app);
    let project = ActiveProject {
        id: DocumentId::from_uuid(uid(PROJECT_ID)),
        folder: folder(),
        name: "Board".to_owned(),
    };
    assert_eq!(
        heard(&seen),
        [ExtensionContext {
            project: Some(project.clone()),
            document: None,
            selection: Vec::new(),
        }]
    );

    open_sheet(&mut app, "a.snxsch", SHEET_A);
    settle(&mut app);
    frame(&mut app);
    let path = sheet_path("a.snxsch");
    let document = FocusedDocument {
        id: DocumentId::from_uuid(uid(SHEET_A)),
        kind: DocumentKind::Schematic,
        path: Some(path.clone()),
        revision: Some(revision(&app, &path)),
    };
    let after_open = heard(&seen);
    assert_eq!(after_open.len(), 2);
    assert_eq!(after_open[1].document.as_ref(), Some(&document));
    assert!(after_open[1].selection.is_empty());

    let picked = [(WIRE, SelectedKind::Wire)];
    select(&mut app, &picked);
    settle(&mut app);
    frame(&mut app);
    let after_select = heard(&seen);
    assert_eq!(after_select.len(), 3);
    assert_eq!(
        after_select[2],
        ExtensionContext {
            project: Some(project),
            document: Some(document),
            selection: sheet_selection(&picked),
        }
    );
    assert_eq!(app.extensions().context(), &after_select[2]);

    // Nothing changed: the next frame delivers nothing.
    settle(&mut app);
    frame(&mut app);
    assert_eq!(heard(&seen).len(), 3);

    // A view hook reads the same context while it draws.
    let kind = app.extensions().panel(PANEL).expect("the panel");
    let i18n = signex_i18n::I18n::en_us();
    let now = app.extensions().agent_connections();
    let cx = ViewContext::new(&app.document_view.panel_ctx.tokens, &i18n, now);
    let view = app.extensions().view_panel(kind, cx);
    let texts = crate::layout_probe::lay_out_texts(view, iced::Size::new(400.0, 300.0));
    assert!(
        texts.iter().any(|laid| laid.text == "1 selected"),
        "{:?}",
        texts.iter().map(|laid| &laid.text).collect::<Vec<_>>()
    );
}

#[test]
fn changes_within_one_frame_reach_the_extension_as_one_message() {
    let (mut app, seen) = app_with_watcher();
    open_project(&mut app);
    open_sheet(&mut app, "a.snxsch", SHEET_A);
    settle(&mut app);
    frame(&mut app);
    assert_eq!(heard(&seen).len(), 1);

    select(&mut app, &[(WIRE, SelectedKind::Wire)]);
    settle(&mut app);
    let last = [(WIRE, SelectedKind::Wire), (LABEL, SelectedKind::Label)];
    select(&mut app, &last);
    settle(&mut app);
    frame(&mut app);
    frame(&mut app);

    let all = heard(&seen);
    assert_eq!(all.len(), 2, "one message for the frame");
    assert_eq!(all[1].selection, sheet_selection(&last));
}

#[test]
fn nothing_is_delivered_while_no_project_is_open() {
    let (mut app, seen) = app_with_watcher();
    open_sheet(&mut app, "a.snxsch", SHEET_A);
    select(&mut app, &[(WIRE, SelectedKind::Wire)]);
    settle(&mut app);
    frame(&mut app);
    assert!(heard(&seen).is_empty());
    assert_eq!(app.extensions().context(), &ExtensionContext::default());

    // A project that closes leaves the context empty: one message says so,
    // and then nothing more is delivered.
    let id = open_project(&mut app);
    settle(&mut app);
    frame(&mut app);
    assert_eq!(heard(&seen).len(), 1);
    app.document_state
        .projects
        .retain(|project| project.id != id);
    app.document_state.active_project = None;
    settle(&mut app);
    frame(&mut app);
    assert_eq!(heard(&seen).last(), Some(&ExtensionContext::default()));
    select(&mut app, &[(LABEL, SelectedKind::Label)]);
    settle(&mut app);
    frame(&mut app);
    assert_eq!(heard(&seen).len(), 2);
}

#[test]
fn a_selection_on_a_background_tab_is_not_the_active_selection() {
    let (mut app, seen) = app_with_watcher();
    open_project(&mut app);
    open_sheet(&mut app, "a.snxsch", SHEET_A);
    open_sheet(&mut app, "b.snxsch", SHEET_B);
    let _ = app.step_document_tab(false);
    let picked = [(WIRE, SelectedKind::Wire)];
    select(&mut app, &picked);
    settle(&mut app);
    frame(&mut app);
    let on_a = app.extensions().context().clone();
    assert_eq!(
        on_a.document.and_then(|document| document.path),
        Some(sheet_path("a.snxsch"))
    );
    assert_eq!(on_a.selection, sheet_selection(&picked));

    // b comes to the front: a's selection is not b's.
    let _ = app.step_document_tab(true);
    settle(&mut app);
    frame(&mut app);
    let context = app.extensions().context();
    let focused = context.document.as_ref().expect("a focused document");
    assert_eq!(
        focused.path.as_deref(),
        Some(sheet_path("b.snxsch").as_path())
    );
    assert!(context.selection.is_empty(), "{:?}", context.selection);

    // Sheet a, behind b, shown in a tile pane of its own: a selection there
    // is not the selection of the focused document either.
    let _ = app.step_document_tab(false);
    let _ = app.step_document_tab(true);
    settle(&mut app);
    frame(&mut app);
    let before = heard(&seen);
    let mut pane = CanvasSlot::default();
    pane.selected = vec![SelectedItem::new(uid(WIRE), SelectedKind::Wire)];
    app.interaction_state
        .tile_panes
        .schematic
        .insert(sheet_path("a.snxsch"), pane);
    settle(&mut app);
    frame(&mut app);
    assert_eq!(heard(&seen), before, "nothing changed in front");
    assert!(app.extensions().context().selection.is_empty());
}

/// A sheet opened over a selection on another sheet does not take it: the
/// published context names the new sheet with an empty selection.
#[test]
fn a_sheet_opened_over_a_selection_does_not_take_it() {
    let (mut app, seen) = app_with_watcher();
    open_project(&mut app);
    open_sheet(&mut app, "a.snxsch", SHEET_A);
    let picked = [(WIRE, SelectedKind::Wire)];
    select(&mut app, &picked);
    settle(&mut app);
    frame(&mut app);
    assert_eq!(
        app.extensions().context().selection,
        sheet_selection(&picked),
        "fixture: a's wire is selected"
    );

    open_sheet(&mut app, "b.snxsch", SHEET_B);
    settle(&mut app);
    frame(&mut app);

    let context = app.extensions().context();
    let focused = context.document.as_ref().expect("a focused document");
    assert_eq!(focused.id, DocumentId::from_uuid(uid(SHEET_B)));
    assert!(context.selection.is_empty(), "{:?}", context.selection);
    let published = heard(&seen).pop().expect("the open was published");
    assert!(published.selection.is_empty(), "{:?}", published.selection);
}

#[test]
fn a_loose_sheet_in_front_has_no_context_while_a_project_is_active() {
    let (mut app, seen) = app_with_watcher();
    let project = open_project(&mut app);
    open_sheet(&mut app, "a.snxsch", SHEET_A);
    settle(&mut app);
    frame(&mut app);
    assert_eq!(heard(&seen).len(), 1);

    let loose = std::env::temp_dir()
        .join("snx-3085")
        .join("loose")
        .join("loose.snxsch");
    open_sheet_at(&mut app, loose, SHEET_B);
    select(&mut app, &[(WIRE, SelectedKind::Wire)]);
    settle(&mut app);
    frame(&mut app);
    assert_eq!(
        app.document_state.active_project,
        Some(project),
        "the active project stays while the loose sheet is in front"
    );
    assert_eq!(heard(&seen).len(), 2);
    assert_eq!(heard(&seen).last(), Some(&ExtensionContext::default()));

    select(&mut app, &[(LABEL, SelectedKind::Label)]);
    settle(&mut app);
    frame(&mut app);
    assert_eq!(
        heard(&seen).len(),
        2,
        "a change in a loose sheet sends nothing"
    );
    assert_eq!(app.extensions().context(), &ExtensionContext::default());
}

#[test]
fn a_sheet_in_a_projects_folder_that_it_does_not_list_is_loose() {
    let (mut app, seen) = app_with_watcher();
    let board = open_project(&mut app);
    let other_folder = std::env::temp_dir().join("snx-3085").join("other");
    let other = open_project_in(&mut app, OTHER_PROJECT_ID, "Other", &other_folder);
    open_sheet_at(&mut app, other_folder.join("a.snxsch"), SHEET_A);
    settle(&mut app);
    frame(&mut app);
    assert_eq!(heard(&seen).len(), 1, "Other's sheet is in front");
    let stray = folder().join("stray.snxsch");
    open_sheet_at(&mut app, stray.clone(), SHEET_B);
    select(&mut app, &[(WIRE, SelectedKind::Wire)]);
    settle(&mut app);
    frame(&mut app);

    // The open gives the tab Board by folder, but the #406 rule export,
    // ERC and annotate scope by does not: the sheet is in Board's folder
    // and in neither its sheet list nor its hierarchy.
    let tab = &app.document_state.tabs[app.document_state.active_tab];
    assert_eq!(
        (tab.path.as_path(), tab.project_id),
        (stray.as_path(), Some(board))
    );
    assert_eq!(app.document_state.active_project, Some(other));
    assert!(app.document_state.active_document_project().is_none());
    assert_eq!(app.extensions().context(), &ExtensionContext::default());
    assert_eq!(heard(&seen).len(), 2);
    assert_eq!(heard(&seen).last(), Some(&ExtensionContext::default()));

    // Switching back to it follows the tab's project_id into Board, and
    // the sheet is still loose.
    let _ = app.step_document_tab(false);
    let _ = app.step_document_tab(true);
    settle(&mut app);
    frame(&mut app);
    assert_eq!(app.document_state.active_project, Some(board));
    assert!(app.document_state.active_document_project().is_none());
    assert_eq!(app.extensions().context(), &ExtensionContext::default());
}

#[test]
fn a_library_symbol_outside_every_project_has_the_active_project() {
    let (mut app, seen) = app_with_watcher();
    open_project(&mut app);
    open_sheet(&mut app, "a.snxsch", SHEET_A);
    select(&mut app, &[(WIRE, SelectedKind::Wire)]);
    let symbol = std::env::temp_dir()
        .join("snx-3085")
        .join("library")
        .join("part.snxsym");
    let file = signex_library::SymbolFile::from_symbol(signex_library::Symbol::empty("R"));
    app.open_symbol_editor_tab(symbol.clone(), file);
    settle(&mut app);
    frame(&mut app);

    let tab = &app.document_state.tabs[app.document_state.active_tab];
    assert_eq!(
        (tab.path.as_path(), tab.project_id),
        (symbol.as_path(), None)
    );
    let owner = app
        .document_state
        .active_document_project()
        .map(|project| project.data.document_id);
    let context = app.extensions().context();
    assert_eq!(context.project.as_ref().map(|project| project.id), owner);
    assert_eq!(owner, Some(DocumentId::from_uuid(uid(PROJECT_ID))));
    let document = context.document.as_ref().expect("the symbol in front");
    assert_eq!(document.kind, DocumentKind::Symbol);
    assert_eq!(document.path.as_deref(), Some(symbol.as_path()));
    assert!(context.selection.is_empty(), "{:?}", context.selection);
    assert_eq!(heard(&seen).last(), Some(context));
}

#[test]
fn a_tab_that_holds_no_document_has_the_active_project() {
    let (mut app, seen) = app_with_watcher();
    open_project(&mut app);
    open_sheet(&mut app, "a.snxsch", SHEET_A);
    select(&mut app, &[(WIRE, SelectedKind::Wire)]);
    app.open_gerber_viewer_tab();
    let tab = &app.document_state.tabs[app.document_state.active_tab];
    assert!(tab.kind.is_gerber_viewer());
    settle(&mut app);
    frame(&mut app);

    let project = ActiveProject {
        id: DocumentId::from_uuid(uid(PROJECT_ID)),
        folder: folder(),
        name: "Board".to_owned(),
    };
    let expected = ExtensionContext {
        project: Some(project),
        document: None,
        selection: Vec::new(),
    };
    assert_eq!(app.extensions().context(), &expected);
    assert_eq!(heard(&seen).last(), Some(&expected));
}

/// A board with the footprint `R1` at (10, 10), open in front in a tab of
/// its own.
fn open_board(app: &mut Signex, name: &str, board: u128) -> PathBuf {
    let path = folder().join(name);
    let board: PcbBoard = serde_json::from_value(serde_json::json!({
        "uuid": uid(board),
        "footprints": [{
            "uuid": uid(FOOTPRINT), "reference": "R1",
            "position": {"x": 10.0, "y": 10.0}, "layer": "TopCopper",
            "pads": [{
                "uuid": uid(FOOTPRINT + 1), "number": "1", "pad_type": "smd",
                "shape": "rect", "position": {"x": 1.0, "y": 0.0},
                "size": {"x": 1.0, "y": 0.5}, "drill": null, "layers": ["TopCopper"]
            }]
        }]
    }))
    .expect("a board");
    app.open_pcb_tab(path.clone(), name.to_owned(), board);
    path
}

#[test]
fn a_board_selection_is_the_front_boards_only() {
    let (mut app, seen) = app_with_watcher();
    open_project(&mut app);
    let a = open_board(&mut app, "a.snxpcb", BOARD_A);
    let b = open_board(&mut app, "b.snxpcb", BOARD_B);
    let _ = app.step_document_tab(false);
    let picked = app
        .with_pcb_selection(|sel, board| {
            sel.select_items(board, &[ItemRef::Footprint(uid(FOOTPRINT))])
        })
        .expect("the board is in front");
    assert!(picked.changed);
    settle(&mut app);
    frame(&mut app);
    let context = app.extensions().context().clone();
    let document = context.document.expect("a focused document");
    assert_eq!(document.kind, DocumentKind::Pcb);
    assert_eq!(document.id, DocumentId::from_uuid(uid(BOARD_A)));
    assert_eq!(document.path.as_deref(), Some(a.as_path()));
    assert_eq!(
        context.selection,
        [SelectedObject::Board(ItemRef::Footprint(uid(FOOTPRINT)))]
    );

    // A committed edit moves the board's revision: one message says so.
    let count = heard(&seen).len();
    *app.document_state
        .pcb_revisions
        .entry(a.clone())
        .or_default() += 1;
    settle(&mut app);
    frame(&mut app);
    assert_eq!(heard(&seen).len(), count + 1);
    let revised = heard(&seen).last().cloned().expect("a message");
    assert_eq!(
        revised.document.and_then(|document| document.revision),
        app.document_state.pcb_revisions.get(&a).copied()
    );

    // b comes to the front: a's selection is not b's.
    let _ = app.step_document_tab(true);
    settle(&mut app);
    frame(&mut app);
    let context = app.extensions().context();
    let focused = context.document.as_ref().expect("a focused document");
    assert_eq!(focused.path.as_deref(), Some(b.as_path()));
    assert!(context.selection.is_empty(), "{:?}", context.selection);
}

#[test]
fn with_no_extension_installed_the_context_is_not_read() {
    let (mut app, _boot) = Signex::new();
    open_project(&mut app);
    open_sheet(&mut app, "a.snxsch", SHEET_A);
    settle(&mut app);
    assert_eq!(app.extensions().context(), &ExtensionContext::default());
    assert!(!app.extensions().is_context_owed());
}

#[test]
fn a_held_document_has_the_id_it_is_listed_with() {
    let (mut app, _boot) = Signex::new();
    let project = open_project(&mut app);
    open_sheet(&mut app, "a.snxsch", SHEET_A);
    let board = open_board(&mut app, "a.snxpcb", BOARD_A);
    let entries = app.all_document_entries();
    for key in [
        DocumentKey::Schematic(sheet_path("a.snxsch")),
        DocumentKey::Pcb(board),
        DocumentKey::Project(project),
    ] {
        let listed = entries
            .iter()
            .find(|entry| entry.key.as_ref() == Some(&key))
            .expect("listed");
        assert_eq!(app.held_document_id(&key), listed.id, "{key:?}");
        assert!(listed.id.is_some(), "{key:?}");
    }
    let missing = DocumentKey::Schematic(sheet_path("missing.snxsch"));
    assert_eq!(app.held_document_id(&missing), None);
}
