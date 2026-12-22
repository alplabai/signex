//! #4039: a title bar item and its popover read what is on screen, and every
//! view reads only its own extension's panels: another extension's panel
//! reads as not shown, even while it is on screen.

use std::sync::{Arc, Mutex};

use iced::widget::Space;
use iced::{Element, Widget as _};

use crate::app::{Message, Signex};
use crate::dock::PanelPosition;
use crate::extension::{
    Extension, ExtensionHost, ExtensionMsg, ExtensionPoints, ExtensionView, TitleBarView,
    ViewContext,
};

const MINE: &str = "ext.mine.panel";
const MINE_ITEM: &str = "ext.mine.status";
const MINE_SURFACE: &str = "ext.mine.review";
const THEIRS: &str = "ext.theirs.panel";
const TITLE: signex_i18n::MessageId = signex_i18n::ids::PANELS_KIND_TODO;

/// What a view read: whether `MINE` is shown, whether `THEIRS` is shown,
/// and the surface on screen.
type Read = (bool, bool, Option<&'static str>);
type Seen = Arc<Mutex<Vec<Read>>>;

fn record(seen: &Seen, cx: ViewContext<'_>) {
    let read = (cx.panel_shown(MINE), cx.panel_shown(THEIRS), cx.surface);
    seen.lock().expect("seen").push(read);
}

/// A panel, surface or item that records what its view context says.
struct Watch(Seen);

impl ExtensionView for Watch {
    fn view<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        record(&self.0, cx);
        Space::new().boxed()
    }
}

impl TitleBarView for Watch {
    fn control<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        record(&self.0, cx);
        Space::new().boxed()
    }

    fn popover<'a>(&'a self, cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        record(&self.0, cx);
        Space::new().boxed()
    }
}

/// A panel, a full-window surface and a title bar item.
struct Mine(Seen);

impl Extension for Mine {
    fn name(&self) -> &str {
        "mine"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let watch = || Watch(Arc::clone(&self.0));
        points
            .panels
            .add(MINE, TITLE, PanelPosition::Right, watch())
            .expect("the panel");
        points
            .full_window
            .add(MINE_SURFACE, TITLE, watch())
            .expect("the surface");
        points
            .title_bar
            .add(MINE_ITEM, TITLE, watch())
            .expect("the item");
    }
}

/// A panel in the same dock region.
struct Theirs(Seen);

impl Extension for Theirs {
    fn name(&self) -> &str {
        "theirs"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        points
            .panels
            .add(
                THEIRS,
                TITLE,
                PanelPosition::Right,
                Watch(Arc::clone(&self.0)),
            )
            .expect("the panel");
    }
}

struct Fixture {
    app: Signex,
    mine: Seen,
    theirs: Seen,
}

fn fixture() -> Fixture {
    let (mine, theirs): (Seen, Seen) = (Arc::default(), Arc::default());
    let host = ExtensionHost::install(vec![
        Box::new(Mine(Arc::clone(&mine))),
        Box::new(Theirs(Arc::clone(&theirs))),
    ])
    .expect("installs");
    let (app, _boot) = Signex::new();
    let mut app = app.with_extensions(host);
    app.ui_state.first_run_tour_open = false;
    Fixture { app, mine, theirs }
}

fn send(app: &mut Signex, message: Message) {
    let _ = app.update(message);
}

fn open(app: &mut Signex, key: &str) {
    let message = app
        .extensions()
        .panel(key)
        .expect("registered")
        .open_message();
    send(app, message);
}

fn last(seen: &Seen) -> Read {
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

/// What the title bar item's control and popover read, which must agree.
fn read_in_item(fx: &Fixture) -> Read {
    let item = fx.app.extensions.title_bar_items()[0];
    assert_eq!(item.key, MINE_ITEM);
    drop(item.control(cx(&fx.app)));
    let control = last(&fx.mine);
    drop(item.popover(cx(&fx.app)));
    assert_eq!(last(&fx.mine), control, "the popover reads as the control");
    control
}

/// The panel `key`'s view, drawn, and what it read.
fn read_in_panel(fx: &Fixture, key: &str, seen: &Seen) -> Read {
    let kind = fx.app.extensions().panel(key).expect("registered");
    drop(fx.app.extensions().view_panel(kind, cx(&fx.app)));
    last(seen)
}

#[test]
fn a_title_bar_item_reads_its_own_panels_and_the_surface_on_screen() {
    let mut fx = fixture();
    send(&mut fx.app, Message::noop());
    assert_eq!(read_in_item(&fx), (false, false, None), "nothing open");

    open(&mut fx.app, MINE);
    assert_eq!(
        read_in_item(&fx),
        (true, false, None),
        "its panel, in front"
    );

    let surface = fx
        .app
        .extensions()
        .full_window_surface(MINE_SURFACE)
        .expect("registered");
    send(&mut fx.app, surface.enter_message());
    assert_eq!(
        read_in_item(&fx),
        (false, false, Some(MINE_SURFACE)),
        "the surface takes the docks' place"
    );
}

#[test]
fn no_view_reads_another_extensions_panel() {
    let mut fx = fixture();
    open(&mut fx.app, MINE);
    open(&mut fx.app, THEIRS);
    assert!(
        fx.app.extensions.shown.panels.contains(&THEIRS),
        "fixture: their panel is on screen: {:?}",
        fx.app.extensions.shown
    );
    let (_, theirs_shown, _) = read_in_item(&fx);
    assert!(!theirs_shown, "the item read another extension's panel");
    let (_, theirs_shown, _) = read_in_panel(&fx, MINE, &fx.mine);
    assert!(!theirs_shown, "the panel read another extension's panel");
    // Their own view reads it.
    let (_, own, _) = read_in_panel(&fx, THEIRS, &fx.theirs);
    assert!(own, "their panel reads itself as shown");

    // The other way round: their view does not read this one's panel.
    open(&mut fx.app, MINE);
    assert!(
        fx.app.extensions.shown.panels.contains(&MINE),
        "fixture: this panel is on screen: {:?}",
        fx.app.extensions.shown
    );
    let (mine_shown, _, _) = read_in_panel(&fx, THEIRS, &fx.theirs);
    assert!(!mine_shown, "their panel read this extension's panel");
    let (own, _, _) = read_in_item(&fx);
    assert!(own, "the item reads its own panel as shown");
}
