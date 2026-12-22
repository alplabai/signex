//! #4039: a title bar item reads which page the main window shows through
//! `ViewContext::page`: Home while the Start screen is up, Editor once a
//! tab or a project takes its place, Home again when it comes back. A
//! panel and a Start-screen section read the default, Editor.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use iced::widget::Space;
use iced::{Element, Widget as _};
use signex_types::schematic::SchematicSheet;

use crate::app::{ContextMenuMsg, LoadedProject, Message, Signex, TabContextAction};
use crate::dock::PanelPosition;
use crate::extension::points::StartScreenSlot;
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, ExtensionView, Page, TitleBarView,
    ViewContext,
};

const ITEM: &str = "ext.paged.mode";
const PANEL: &str = "ext.paged.panel";
const SECTION: &str = "ext.paged.section";
const SURFACE: &str = "ext.paged.surface";
const TITLE: signex_i18n::MessageId = signex_i18n::ids::PANELS_KIND_TODO;

type Seen = Arc<Mutex<Vec<Page>>>;

/// A view that records the page its view context reads.
struct Watch(Seen);

impl Watch {
    fn record(&self, cx: ViewContext<'_>) -> Element<'static, ExtensionMsg> {
        self.0.lock().expect("seen").push(cx.page);
        Space::new().boxed()
    }
}

impl ExtensionView for Watch {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        self.record(cx)
    }
}

impl TitleBarView for Watch {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        self.record(cx)
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        self.record(cx)
    }
}

/// What the item, the panel and the section read.
#[derive(Default)]
struct Reads {
    item: Seen,
    panel: Seen,
    section: Seen,
    surface: Seen,
}

/// A title bar item, a panel and a Home section.
struct Paged(Arc<Reads>);

impl Extension for Paged {
    fn name(&self) -> &str {
        "paged"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let watch = |seen: &Seen| Watch(Arc::clone(seen));
        points
            .title_bar
            .add(ITEM, TITLE, watch(&self.0.item))
            .expect("the item");
        points
            .panels
            .add(PANEL, TITLE, PanelPosition::Right, watch(&self.0.panel))
            .expect("the panel");
        points
            .start_screen
            .add(
                SECTION,
                TITLE,
                StartScreenSlot::HomeEnd,
                watch(&self.0.section),
            )
            .expect("the section");
        points
            .full_window
            .add(SURFACE, TITLE, watch(&self.0.surface))
            .expect("the surface");
    }
}

fn app() -> (Signex, Arc<Reads>) {
    let reads = Arc::new(Reads::default());
    let host = ExtensionHost::install(vec![Box::new(Paged(Arc::clone(&reads)))]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    (app, reads)
}

fn settle(app: &mut Signex) {
    let _ = app.update(Message::noop());
}

fn last(seen: &Seen) -> Page {
    seen.lock()
        .expect("seen")
        .pop()
        .expect("the view was drawn")
}

fn cx(app: &Signex) -> ViewContext<'_> {
    ViewContext::new(
        &app.document_view.panel_ctx.tokens,
        app.ui_state.i18n.as_ref(),
        app.extensions.agent_connections(),
    )
}

/// What the item's control and its popover read, which must agree.
fn item_page(app: &Signex, reads: &Reads) -> Page {
    let item = app.extensions.title_bar_items()[0];
    assert_eq!(item.key, ITEM);
    drop(item.control(app.title_bar_view_context()));
    let control = last(&reads.item);
    drop(item.popover(app.title_bar_view_context()));
    assert_eq!(
        last(&reads.item),
        control,
        "the popover reads as the control"
    );
    control
}

/// What the panel and the Home section read when drawn now.
fn other_views_page(app: &Signex, reads: &Reads) -> (Page, Page) {
    let kind = app.extensions().panel(PANEL).expect("registered");
    drop(app.extensions().view_panel(kind, cx(app)));
    drop(
        app.extensions()
            .view_start_screen_slot(StartScreenSlot::HomeEnd, cx(app)),
    );
    (last(&reads.panel), last(&reads.section))
}

fn open_sheet(app: &mut Signex) {
    let path = std::env::temp_dir().join("snx-4039-page").join("a.snxsch");
    let sheet = SchematicSheet {
        paper_size: "A4".to_owned(),
        ..Default::default()
    };
    app.open_schematic_tab(path, "a.snxsch".to_owned(), sheet);
    settle(app);
}

fn close_all_tabs(app: &mut Signex) {
    let _ = app.update(Message::ContextMenu(ContextMenuMsg::TabAction(
        TabContextAction::CloseAll,
    )));
    assert!(
        app.document_state.tabs.is_empty(),
        "fixture: every tab closed"
    );
}

/// A project made the active one, with no tab open.
fn open_project(app: &mut Signex) {
    let dir: PathBuf = std::env::temp_dir().join("snx-4039-page").join("board");
    let document_id = uuid::Uuid::from_u128(0x0190_0000_0000_7000_8000_0000_0000_4039);
    let data = serde_json::from_value(serde_json::json!({
        "document_id": document_id.to_string(),
        "name": "Board",
        "dir": dir.display().to_string(),
        "schematic_root": "a.snxsch",
        "sheets": [{"name": "A", "filename": "a.snxsch"}],
        "pcb_file": null,
    }))
    .expect("project data");
    let id = app.document_state.mint_project_id();
    app.document_state.projects.push(LoadedProject {
        id,
        path: dir.join("board.snxprj"),
        data,
        pending_libraries: std::collections::HashMap::new(),
        case_fold: Default::default(),
        case_probed: false,
        case_decided: false,
    });
    app.document_state.active_project = Some(id);
    settle(app);
}

fn close_project(app: &mut Signex) {
    app.document_state.projects.clear();
    app.document_state.active_project = None;
    settle(app);
}

#[test]
fn the_page_is_editor_by_default() {
    let i18n = signex_i18n::I18n::en_us();
    let tokens = signex_types::theme::theme_tokens(signex_types::theme::ThemeId::GraphiteLight);
    let off = crate::extension::AgentConnections::default();
    assert_eq!(ViewContext::new(&tokens, &i18n, off).page, Page::Editor);
    assert_eq!(Page::default(), Page::Editor);
}

#[test]
fn an_item_reads_home_while_the_start_screen_is_up_and_editor_after_it_closes() {
    let (mut app, reads) = app();
    // From the first frame, before any update.
    assert!(
        app.start_screen_shown(),
        "fixture: boot shows the Start screen"
    );
    assert_eq!(item_page(&app, &reads), Page::Home, "at boot");
    settle(&mut app);
    assert_eq!(item_page(&app, &reads), Page::Home, "after an update");
    assert_eq!(
        other_views_page(&app, &reads),
        (Page::Editor, Page::Editor),
        "a panel and a Home section keep the default"
    );

    open_sheet(&mut app);
    assert!(!app.start_screen_shown(), "fixture: a tab is open");
    assert_eq!(
        item_page(&app, &reads),
        Page::Editor,
        "a tab took its place"
    );

    close_all_tabs(&mut app);
    assert!(
        app.start_screen_shown(),
        "fixture: the Start screen is back"
    );
    assert_eq!(item_page(&app, &reads), Page::Home, "Home opened again");
    assert_eq!(
        other_views_page(&app, &reads),
        (Page::Editor, Page::Editor),
        "a panel and a Home section keep the default"
    );
}

/// With a project active and no tab open the main window shows the
/// project's hint, not the Start screen: no open document is not Home.
#[test]
fn a_project_with_no_tab_open_reads_editor_and_home_returns_when_it_closes() {
    let (mut app, reads) = app();
    settle(&mut app);
    assert_eq!(item_page(&app, &reads), Page::Home, "fixture: Home");

    open_project(&mut app);
    assert!(app.document_state.tabs.is_empty(), "fixture: no tab open");
    assert!(
        !app.start_screen_shown(),
        "fixture: the project's hint shows"
    );
    assert_eq!(item_page(&app, &reads), Page::Editor, "a project, no tab");

    open_sheet(&mut app);
    assert_eq!(item_page(&app, &reads), Page::Editor, "a project and a tab");
    close_all_tabs(&mut app);
    assert_eq!(item_page(&app, &reads), Page::Editor, "the project stays");

    close_project(&mut app);
    assert!(
        app.start_screen_shown(),
        "fixture: the Start screen is back"
    );
    assert_eq!(item_page(&app, &reads), Page::Home, "Home opened again");
}

/// A full-window surface entered from the Start screen covers Home: the
/// page under it still reads Home, and `cx.surface` says it is covered.
#[test]
fn a_surface_over_the_start_screen_leaves_the_page_home() {
    let (mut app, reads) = app();
    settle(&mut app);
    let kind = app
        .extensions()
        .full_window_surface(SURFACE)
        .expect("registered");
    let _ = app.update(kind.enter_message());
    assert!(app.full_window_surface().is_some(), "fixture: surface up");
    assert_eq!(item_page(&app, &reads), Page::Home, "the page under it");
    // What the items read as `cx.surface` (`shown_owner_tests`).
    assert_eq!(app.extensions.shown.surface, Some(SURFACE));
}

/// Probe: no project, and the only tab undocked into a window of its own.
/// The tab stays main's active tab while no docked tab is left, and
/// `view_center` goes on drawing its sheet in main, not the Start screen:
/// the page reads Editor.
#[test]
fn the_only_tab_undocked_leaves_the_page_editor() {
    use crate::app::WindowMsg;
    let (mut app, reads) = app();
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    open_sheet(&mut app);
    let path = app.active_tab_path().expect("fixture: a tab in front");
    let before: Vec<iced::window::Id> = app.ui_state.windows.keys().copied().collect();
    let tab = app.document_state.active_tab;
    let _ = app.update(Message::Window(WindowMsg::UndockTab(tab)));
    let window = app
        .ui_state
        .windows
        .keys()
        .copied()
        .find(|id| !before.contains(id))
        .expect("the tab's window");
    let _ = app.update(Message::Window(WindowMsg::UndockedTabOpened {
        path: path.clone(),
        id: window,
    }));
    assert!(
        app.document_state.projects.is_empty(),
        "fixture: no project"
    );
    assert!(
        app.docked_tab_indices().is_empty(),
        "fixture: no docked tab left"
    );
    assert!(!app.start_screen_shown(), "main shows no Start screen");
    assert!(app.window_shows_sheet(main), "main still draws the sheet");
    assert_eq!(item_page(&app, &reads), Page::Editor);
}
