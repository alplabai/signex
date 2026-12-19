//! #4039: a full-window surface added with `SurfaceChrome::None` is drawn
//! as its body alone, with no title, Esc hint or Leave; Esc still leaves
//! it. A surface added with `add` keeps its header.

use iced::{Element, Size, Widget as _};
use signex_i18n::{MessageId, ids, t};
use signex_widgets::text;

use crate::app::{InputMsg, Message, Signex};
use crate::extension::points::{FullWindowSurfaceKind, SurfaceChrome};
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, ExtensionView, ViewContext,
};
use crate::layout_probe::lay_out_texts;

const BARE: &str = "ext.bare.review";
const FRAMED: &str = "ext.bare.framed";
const TITLE: MessageId = ids::PANELS_KIND_TODO;
const BODY: MessageId = ids::PANELS_KIND_FILTER;

struct Body;

impl ExtensionView for Body {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        text(t!(cx.i18n, BODY)).boxed()
    }
}

struct Bare;

impl Extension for Bare {
    fn name(&self) -> &str {
        "bare"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .full_window
            .add_with(BARE, TITLE, SurfaceChrome::None, Body)
            .expect("the bare surface");
        points
            .full_window
            .add(FRAMED, TITLE, Body)
            .expect("the framed surface");
    }
}

fn app() -> Signex {
    let host = ExtensionHost::install(vec![Box::new(Bare)]).expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    app
}

fn kind(app: &Signex, key: &str) -> FullWindowSurfaceKind {
    app.extensions()
        .full_window_surface(key)
        .expect("registered")
}

fn says(id: MessageId) -> String {
    signex_i18n::I18n::en_us().message(id, &[]).into_string()
}

/// The texts the main window draws for the surface on screen.
fn drawn(app: &Signex) -> Vec<String> {
    let surface = app.view_full_window_surface().expect("a surface on screen");
    lay_out_texts(surface, Size::new(1280.0, 900.0))
        .into_iter()
        .map(|laid| laid.text)
        .collect()
}

#[test]
fn add_gives_the_header_and_add_with_the_chrome_asked_for() {
    let app = app();
    assert_eq!(SurfaceChrome::default(), SurfaceChrome::Header);
    assert_eq!(kind(&app, FRAMED).chrome(), SurfaceChrome::Header);
    assert_eq!(kind(&app, BARE).chrome(), SurfaceChrome::None);
}

#[test]
fn a_surface_without_chrome_is_its_body_alone() {
    let header = [
        says(TITLE),
        says(ids::WORKSPACE_LAYOUTS_FULL_WINDOW_HINT),
        says(ids::WORKSPACE_LAYOUTS_FULL_WINDOW_LEAVE),
    ];
    let mut app = app();
    let _ = app.update(kind(&app, FRAMED).enter_message());
    let framed = drawn(&app);
    assert!(framed.contains(&says(BODY)), "{framed:?}");
    for part in &header {
        assert!(
            framed.contains(part),
            "the header lost {part:?}: {framed:?}"
        );
    }

    let _ = app.update(kind(&app, BARE).enter_message());
    assert_eq!(app.full_window_surface(), Some(kind(&app, BARE)));
    let bare = drawn(&app);
    assert_eq!(bare, [says(BODY)], "only the body");
}

#[test]
fn escape_leaves_a_surface_without_chrome() {
    let mut app = app();
    let _ = app.update(kind(&app, BARE).enter_message());
    assert_eq!(app.full_window_surface(), Some(kind(&app, BARE)));
    let window = app.ui_state.main_window_id;
    let _ = app.update(Message::Input(InputMsg::EscapePressed { window }));
    assert_eq!(app.full_window_surface(), None);
}
