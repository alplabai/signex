//! #4179: every kind of view an extension draws, or is asked through, reads
//! agent connections as the host last read them. With the setting on and
//! the listener up, each reads on and listening, never the default a site
//! that forgot to hand the values in would give.

use std::sync::{Arc, Mutex};

use iced::widget::Space;
use iced::{Element, Size, Widget as _};
use signex_i18n::MessageId;

use crate::app::agent::AgentMsg;
use crate::app::handlers::menu::export::tests::app_workspace;
use crate::app::{Message, NewProjectMsg, ProjectMsg, ProjectSection, ProjectTabMsg, Signex};
use crate::dock::PanelPosition;
use crate::extension::points::StartScreenSlot;
use crate::extension::{
    AgentConnections, Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, ExtensionView,
    ProjectDataView, StatusReadout, TitleBarView, ViewContext,
};
use crate::layout_probe::lay_out_texts;
use crate::panels::PanelKind;
use crate::task_driver::TaskDriver;

const NAME: &str = "viewreads";
const PANEL: &str = "ext.viewreads.panel";
const SURFACE: &str = "ext.viewreads.surface";
const TOP_ROW: &str = "ext.viewreads.top";
const END_SECTION: &str = "ext.viewreads.end";
const ITEM: &str = "ext.viewreads.item";
const STEP: &str = "ext.viewreads.step";
const OPTIONS: &str = "ext.viewreads.options";
const TITLE: MessageId = signex_i18n::ids::PANELS_KIND_TODO;
const WINDOW: Size = Size::new(1440.0, 900.0);

/// The kind of view a read came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Panel,
    Surface,
    StatusReadout,
    Escape,
    StartTopRow,
    StartEndSection,
    TitleBarItem,
    TitleBarPopover,
    NewProjectStep,
    ProjectOptionsSection,
}

/// What each view read, in order.
type Reads = Arc<Mutex<Vec<(Kind, AgentConnections)>>>;

/// A view that records the agent connections its view context reads.
struct Watch {
    kind: Kind,
    reads: Reads,
}

impl Watch {
    fn note(&self, kind: Kind, cx: ViewContext<'_>) {
        let now = cx.agent_connections();
        self.reads.lock().expect("reads").push((kind, now));
    }
}

impl ExtensionView for Watch {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        self.note(self.kind, cx);
        Space::new().boxed()
    }

    fn status_readout(&self, cx: ViewContext<'_>) -> Option<StatusReadout> {
        self.note(Kind::StatusReadout, cx);
        None
    }

    fn escape(&self, cx: ViewContext<'_>) -> Option<ExtensionMsg> {
        self.note(Kind::Escape, cx);
        None
    }
}

impl TitleBarView for Watch {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        self.note(Kind::TitleBarItem, cx);
        Space::new().boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        self.note(Kind::TitleBarPopover, cx);
        Space::new().boxed()
    }
}

impl ProjectDataView for Watch {
    fn view<'a>(
        &'a self,
        cx: ViewContext<'a>,
        _value: Option<&serde_json::Value>,
    ) -> Element<'a, serde_json::Value> {
        self.note(self.kind, cx);
        Space::new().boxed()
    }
}

/// One view of every kind.
struct Reader(Reads);

impl Extension for Reader {
    fn name(&self) -> &str {
        NAME
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let watch = |kind| Watch {
            kind,
            reads: Arc::clone(&self.0),
        };
        let right = PanelPosition::Right;
        points
            .panels
            .add(PANEL, TITLE, right, watch(Kind::Panel))
            .expect("the panel");
        points
            .full_window
            .add(SURFACE, TITLE, watch(Kind::Surface))
            .expect("the surface");
        let (top, end) = (StartScreenSlot::HomeTop, StartScreenSlot::HomeEnd);
        points
            .start_screen
            .add(TOP_ROW, TITLE, top, watch(Kind::StartTopRow))
            .expect("the top row");
        points
            .start_screen
            .add(END_SECTION, TITLE, end, watch(Kind::StartEndSection))
            .expect("the end section");
        points
            .title_bar
            .add(ITEM, TITLE, watch(Kind::TitleBarItem))
            .expect("the item");
        points
            .new_project
            .add(STEP, TITLE, watch(Kind::NewProjectStep))
            .expect("the step");
        points
            .project_options
            .add(OPTIONS, TITLE, watch(Kind::ProjectOptionsSection))
            .expect("the section");
    }
}

fn host(reads: &Reads) -> ExtensionHost {
    ExtensionHost::install(vec![Box::new(Reader(Arc::clone(reads)))]).expect("installs")
}

/// The setting on, the listener up and its registry entries written.
fn listen(app: &mut Signex) {
    app.ui_state.first_run_tour_open = false;
    app.ui_state.agent_connections_enabled = true;
    app.ui_state.preferences_draft_agent_connections_enabled = true;
    app.agent.lists_projects = true;
    let _ = app.update(Message::noop());
    let (boot_id, _) = app.agent.registry_write_for_tests();
    let _ = app.update(Message::Agent(AgentMsg::ListenerStarted {
        boot_id,
        endpoint: "/4179-views.sock".into(),
    }));
    let (boot_id, seq) = app.agent.registry_write_for_tests();
    let _ = app.update(Message::Agent(AgentMsg::RegistrySynced {
        boot_id,
        seq,
        result: Ok(()),
    }));
    assert_eq!(
        app.extensions.agent_connections(),
        on_and_listening(),
        "fixture: on and listening"
    );
}

fn on_and_listening() -> AgentConnections {
    AgentConnections::new(true, true)
}

/// The app at the Start screen with the extension installed, on and
/// listening.
fn app() -> (Signex, Reads) {
    let reads = Reads::default();
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host(&reads));
    listen(&mut app);
    (app, reads)
}

/// What the view of `kind` read when last drawn or asked.
fn read(reads: &Reads, kind: Kind) -> AgentConnections {
    reads
        .lock()
        .expect("reads")
        .iter()
        .rev()
        .find(|(read, _)| *read == kind)
        .map(|(_, now)| *now)
        .unwrap_or_else(|| panic!("the {kind:?} view was not drawn"))
}

fn enter_surface(app: &mut Signex) {
    let kind = app
        .extensions
        .full_window_surface(SURFACE)
        .expect("registered");
    let _ = app.update(kind.enter_message());
    assert!(app.full_window_surface().is_some(), "fixture: surface up");
}

fn settle(app: &mut Signex, message: Message) {
    let task = app.update(message);
    TaskDriver::new().settle(app, task).expect("settled");
}

#[test]
fn a_dock_panel_reads_on_and_listening() {
    let (app, reads) = app();
    let kind = app.extensions.panel(PANEL).expect("registered");
    drop(crate::dock::panel_body_with(
        PanelKind::Extension(kind),
        &app.document_view.panel_ctx,
        &app.library,
        &app.extensions,
        app.sheet_grid(),
    ));
    assert_eq!(read(&reads, Kind::Panel), on_and_listening());
}

#[test]
fn a_full_window_surface_reads_on_and_listening() {
    let (mut app, reads) = app();
    enter_surface(&mut app);
    let drawn = app.view_full_window_surface();
    drop(drawn.expect("the surface is drawn"));
    assert_eq!(read(&reads, Kind::Surface), on_and_listening());
}

#[test]
fn a_surface_status_readout_reads_on_and_listening() {
    let (mut app, reads) = app();
    let window = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(window);
    enter_surface(&mut app);
    let _ = app.status_zoom(window);
    assert_eq!(read(&reads, Kind::StatusReadout), on_and_listening());
}

#[test]
fn an_esc_asked_of_a_surface_reads_on_and_listening() {
    let (mut app, reads) = app();
    enter_surface(&mut app);
    let _ = app.full_window_escape();
    assert_eq!(read(&reads, Kind::Escape), on_and_listening());
}

#[test]
fn the_start_screen_row_and_section_read_on_and_listening() {
    let (mut app, reads) = app();
    let main = iced::window::Id::unique();
    app.ui_state.main_window_id = Some(main);
    assert!(app.start_screen_shown(), "fixture: the Start screen is up");
    drop(lay_out_texts(app.view(main), WINDOW));
    assert_eq!(read(&reads, Kind::StartTopRow), on_and_listening());
    assert_eq!(read(&reads, Kind::StartEndSection), on_and_listening());
}

#[test]
fn a_title_bar_item_reads_on_and_listening() {
    let (app, reads) = app();
    let item = app.extensions.title_bar_items()[0];
    assert_eq!(item.key, ITEM);
    drop(item.control(app.title_bar_view_context()));
    assert_eq!(read(&reads, Kind::TitleBarItem), on_and_listening());
}

#[test]
fn a_title_bar_popover_reads_on_and_listening() {
    let (app, reads) = app();
    let item = app.extensions.title_bar_items()[0];
    drop(item.popover(app.title_bar_view_context()));
    assert_eq!(read(&reads, Kind::TitleBarPopover), on_and_listening());
}

#[test]
fn a_new_project_step_reads_on_and_listening() {
    let tmp = tempfile::tempdir().expect("a temp dir");
    let (mut app, reads) = app();
    let task = app.open_new_project_dialog();
    TaskDriver::new().settle(&mut app, task).expect("settled");
    let location = NewProjectMsg::LocationEdited(tmp.path().display().to_string());
    settle(&mut app, Message::from(location));
    settle(&mut app, Message::from(NewProjectMsg::SubmitRequested));
    drop(lay_out_texts(app.view_new_project_window(), WINDOW));
    assert_eq!(read(&reads, Kind::NewProjectStep), on_and_listening());
}

#[test]
fn a_project_options_section_reads_on_and_listening() {
    let reads = Reads::default();
    let tmp = tempfile::tempdir().expect("a temp dir");
    let app = app_workspace(&tmp.path().to_string_lossy(), &["a.snxsch"]);
    let mut app = app.with_extensions(host(&reads));
    app.open_project_tab(0);
    let project_id = app.document_state.projects[0].id;
    listen(&mut app);
    let section = ProjectSection::Extension {
        key: OPTIONS,
        title: TITLE,
    };
    let _ = app.update(Message::Project(ProjectMsg::Tab(
        ProjectTabMsg::SectionSelected {
            project_id,
            section,
        },
    )));
    drop(lay_out_texts(app.view_project_tab(project_id), WINDOW));
    assert_eq!(
        read(&reads, Kind::ProjectOptionsSection),
        on_and_listening()
    );
}
