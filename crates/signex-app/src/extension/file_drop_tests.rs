//! A file dropped on the window asks the extension view in front first (the
//! full-window surface, else a shown panel, as an Esc does); only a `None`
//! answer leaves the drop to the Gerber Viewer.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use iced::widget::Space;
use iced::{Element, Task, Widget as _};

use crate::app::{GerberViewerMsg, Message, Signex, WindowKind};
use crate::dock::PanelPosition;
use crate::extension::{
    Extension, ExtensionHost, ExtensionId, ExtensionMsg, ExtensionPoints, ExtensionView,
    ViewContext,
};
use crate::panels::PanelKind;

const SURFACE: &str = "ext.drop.surface";
const PANEL: &str = "ext.drop.panel";
/// A second panel in the same region, opened in front of `PANEL`.
const FRONT: &str = "ext.drop.front";
const TITLE: signex_i18n::MessageId = signex_i18n::ids::PANELS_KIND_TODO;

/// The message a view's answer to a drop carries: the file it was given.
#[derive(Debug)]
struct Dropped(PathBuf);

/// Which views were asked, and which received their answer.
#[derive(Debug, Default)]
struct Log {
    asked: Vec<&'static str>,
    taken: Vec<(&'static str, PathBuf)>,
}

type Shared = Arc<Mutex<Log>>;

/// Which dropped files a view takes.
type Takes = fn(&Path) -> bool;

/// A surface or panel that takes a dropped file when `takes` holds.
struct Answer {
    owner: ExtensionId,
    key: &'static str,
    takes: Takes,
    log: Shared,
}

impl ExtensionView for Answer {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        Space::new().boxed()
    }

    fn update(&mut self, message: ExtensionMsg) -> Task<Message> {
        if let Some(Dropped(path)) = message.payload::<Dropped>() {
            let taken = (self.key, path.clone());
            self.log.lock().expect("log").taken.push(taken);
        }
        Task::none()
    }

    fn file_dropped(&self, _cx: ViewContext<'_>, path: &Path) -> Option<ExtensionMsg> {
        self.log.lock().expect("log").asked.push(self.key);
        (self.takes)(path).then(|| {
            ExtensionMsg::for_view(self.owner.clone(), self.key, Dropped(path.to_path_buf()))
        })
    }
}

struct Taker {
    takes: Takes,
    log: Shared,
}

impl Extension for Taker {
    fn name(&self) -> &str {
        "drop"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let answer = |key| Answer {
            owner: points.owner().clone(),
            key,
            takes: self.takes,
            log: Arc::clone(&self.log),
        };
        let (surface, panel, front) = (answer(SURFACE), answer(PANEL), answer(FRONT));
        points
            .full_window
            .add(SURFACE, TITLE, surface)
            .expect("the surface");
        points
            .panels
            .add(PANEL, TITLE, PanelPosition::Right, panel)
            .expect("the panel");
        points
            .panels
            .add(FRONT, TITLE, PanelPosition::Right, front)
            .expect("the front panel");
    }
}

fn app(takes: bool) -> (Signex, Shared) {
    let takes: Takes = if takes {
        |_: &Path| true
    } else {
        |_: &Path| false
    };
    app_taking(takes)
}

fn app_taking(takes: Takes) -> (Signex, Shared) {
    let log = Shared::default();
    let host = ExtensionHost::install(vec![Box::new(Taker {
        takes,
        log: Arc::clone(&log),
    })])
    .expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    (app, log)
}

fn drop_file(app: &mut Signex, name: &str) {
    drop_file_on(app, iced::window::Id::unique(), name);
}

fn drop_file_on(app: &mut Signex, window: iced::window::Id, name: &str) {
    let _ = app.update(Message::from(GerberViewerMsg::FileDropped {
        window,
        path: PathBuf::from(name),
    }));
}

fn hover_file(app: &mut Signex, name: &str) {
    let _ = app.update(Message::from(GerberViewerMsg::FileHovered(PathBuf::from(
        name,
    ))));
}

/// A secondary window of `kind`, registered as the app does.
fn open_window(app: &mut Signex, kind: WindowKind) -> iced::window::Id {
    let window = iced::window::Id::unique();
    app.ui_state.windows.insert(window, kind);
    window
}

fn enter_surface(app: &mut Signex) {
    let kind = app
        .extensions()
        .full_window_surface(SURFACE)
        .expect("registered");
    let _ = app.update(kind.enter_message());
    assert!(app.full_window_surface().is_some(), "fixture: surface up");
}

fn open_panel(app: &mut Signex, key: &str) {
    let kind = app.extensions().panel(key).expect("registered");
    let _ = app.update(kind.open_message());
}

/// Takes the log so far, leaving it empty.
fn take(log: &Shared) -> Log {
    std::mem::take(&mut *log.lock().expect("log"))
}

#[test]
fn a_surface_that_takes_the_drop_gets_it_and_the_gerber_viewer_does_not() {
    let (mut app, log) = app(true);
    enter_surface(&mut app);
    drop_file(&mut app, "board.gbr");
    let seen = take(&log);
    assert_eq!(seen.asked, [SURFACE], "one ask per file");
    assert_eq!(
        seen.taken,
        [(SURFACE, PathBuf::from("board.gbr"))],
        "routed to the surface's update, with the file"
    );
    assert!(
        app.document_view.gerber_viewer.dropped.is_empty(),
        "the Gerber Viewer saw nothing"
    );
}

#[test]
fn with_the_default_hook_a_drop_opens_the_gerber_viewer_as_before() {
    let (mut app, log) = app(false);
    enter_surface(&mut app);
    drop_file(&mut app, "board.gbr");
    let seen = take(&log);
    assert_eq!(seen.asked, [SURFACE], "the surface was asked");
    assert!(seen.taken.is_empty(), "and left the file alone");
    assert_eq!(
        app.document_view.gerber_viewer.dropped,
        [PathBuf::from("board.gbr")],
        "the Gerber Viewer got the file"
    );
}

#[test]
fn a_panel_that_is_not_in_front_is_not_asked_for_the_drop() {
    let (mut app, log) = app(true);
    open_panel(&mut app, PANEL);
    open_panel(&mut app, FRONT);
    drop_file(&mut app, "board.gbr");
    let seen = take(&log);
    assert_eq!(seen.asked, [FRONT], "only the tab in front was asked");
    assert_eq!(seen.taken, [(FRONT, PathBuf::from("board.gbr"))]);
    assert!(app.document_view.gerber_viewer.dropped.is_empty());
}

/// A view that takes the last hovered file settles the files that landed
/// before it; they do not wait for a drop that never comes.
#[test]
fn a_taken_last_file_opens_the_files_dropped_before_it() {
    let takes_csv: Takes = |path| path.extension().is_some_and(|ext| ext == "csv");
    let (mut app, log) = app_taking(takes_csv);
    enter_surface(&mut app);
    hover_file(&mut app, "a.gbr");
    hover_file(&mut app, "b.csv");
    drop_file(&mut app, "a.gbr");
    drop_file(&mut app, "b.csv");
    let seen = take(&log);
    assert_eq!(seen.taken, [(SURFACE, PathBuf::from("b.csv"))]);
    let viewer = &app.document_view.gerber_viewer;
    assert!(viewer.dropped.is_empty(), "a.gbr is not left behind");
    assert!(viewer.hovered.is_empty());
    assert!(viewer.reading.is_some(), "a.gbr is being read");
    assert!(
        app.gerber_viewer_tab().is_some(),
        "the Gerber Viewer opened"
    );
}

#[test]
fn a_drop_on_an_undocked_tab_asks_no_main_window_view() {
    let (mut app, log) = app(true);
    enter_surface(&mut app);
    open_panel(&mut app, PANEL);
    let window = open_window(
        &mut app,
        WindowKind::UndockedTab {
            path: PathBuf::from("board.snxsch"),
            title: "board".to_owned(),
        },
    );
    drop_file_on(&mut app, window, "board.gbr");
    let seen = take(&log);
    assert!(seen.asked.is_empty(), "asked {:?}", seen.asked);
    assert_eq!(
        app.document_view.gerber_viewer.dropped,
        [PathBuf::from("board.gbr")],
        "the Gerber Viewer got the file"
    );
}

#[test]
fn a_drop_on_a_detached_panel_asks_only_that_panel() {
    let (mut app, log) = app(true);
    enter_surface(&mut app);
    open_panel(&mut app, PANEL);
    let kind = app.extensions().panel(PANEL).expect("registered");
    let window = open_window(
        &mut app,
        WindowKind::DetachedPanel(PanelKind::Extension(kind)),
    );
    drop_file_on(&mut app, window, "board.gbr");
    let seen = take(&log);
    assert_eq!(seen.asked, [PANEL], "not the surface");
    assert_eq!(seen.taken, [(PANEL, PathBuf::from("board.gbr"))]);
    assert!(app.document_view.gerber_viewer.dropped.is_empty());
}
