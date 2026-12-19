//! `PanelChrome::OwnHeader`: an extension panel that draws its own header
//! gets no title bar from the host, docked, floating or in a panel window,
//! and keeps one slim row of the host's controls. `Host` is the default and
//! draws the title bar as before.

use iced::{Element, Point, Size, Widget as _};

use super::panel_body_tests::{dock_with, grid, right_region};
use super::points::{ExtensionPanelKind, PanelChrome, Panels, RegisterError};
use super::*;
use crate::app::Signex;
use crate::dock::{DockArea, DockMessage, FloatingPanel, PanelPosition};
use crate::layout_probe::{lay_out_texts, messages_on_click_at};
use crate::panels::PanelKind;

const KEY: &str = "ext.headed.chat";
const TITLE: signex_i18n::MessageId = signex_i18n::ids::PANELS_KIND_HISTORY;
/// The body's one line of text.
const BODY: &str = "the panel's own header and body";
const REGION: Size = Size::new(300.0, 240.0);

struct Body;

impl ExtensionView for Body {
    fn view<'a>(&'a self, _cx: ViewContext<'a>) -> Element<'a, ExtensionMsg> {
        signex_widgets::text(signex_i18n::UserText::new(BODY)).boxed()
    }
}

struct Headed {
    chrome: Option<PanelChrome>,
}

impl Extension for Headed {
    fn name(&self) -> &str {
        "headed"
    }

    fn register(&mut self, points: &mut ExtensionPoints) {
        let added = points
            .panels
            .add(KEY, TITLE, PanelPosition::Right, Body)
            .expect("added");
        if let Some(chrome) = self.chrome {
            points.panels.set(added.with_chrome(chrome)).expect("set");
        }
    }
}

fn host(chrome: Option<PanelChrome>) -> (ExtensionHost, ExtensionPanelKind) {
    let host = ExtensionHost::install(vec![Box::new(Headed { chrome })]).expect("installs");
    let kind = host.panel(KEY).expect("the panel");
    (host, kind)
}

/// The panel's name, as the title bar and the tab write it.
fn title(app: &Signex) -> String {
    signex_i18n::t!(app.document_view.panel_ctx.i18n, TITLE).to_string()
}

fn count(texts: &[crate::layout_probe::LaidOutText], what: &str) -> usize {
    texts.iter().filter(|t| t.text == what).count()
}

/// The point just inside the right end of a slim row, over its last button.
fn last_button() -> Point {
    let xs = crate::styles::Spacing::DEFAULT.xs;
    Point::new(REGION.width - xs - 4.0, xs + 4.0)
}

fn blank_panels() -> Panels {
    let mut panels = Panels::for_tests(ExtensionId::new("headed").expect("valid name"));
    panels
        .add(KEY, TITLE, PanelPosition::Right, Body)
        .expect("added");
    panels
}

#[test]
fn the_default_chrome_is_the_hosts() {
    let (_, kind) = host(None);
    assert_eq!(kind.chrome(), PanelChrome::Host);
    assert_eq!(PanelChrome::default(), PanelChrome::Host);
}

#[test]
fn set_registers_the_chrome_and_it_is_not_the_identity() {
    let mut panels = blank_panels();
    let added = panels.find(KEY).expect("added");
    assert_eq!(panels.set(added.with_chrome(PanelChrome::OwnHeader)), Ok(()));
    let found = panels.find(KEY).expect("still there");
    assert_eq!(found.chrome(), PanelChrome::OwnHeader);
    assert_eq!(found, added);
    let (host, kind) = host(Some(PanelChrome::OwnHeader));
    assert_eq!(kind.chrome(), PanelChrome::OwnHeader);
    assert_eq!(host.panels(), [kind]);
}

#[test]
fn set_with_a_chrome_still_refuses_a_key_that_was_not_added() {
    let mut panels = blank_panels();
    let mut other = Panels::for_tests(ExtensionId::new("headed").expect("valid name"));
    let unknown = other
        .add("ext.headed.other", TITLE, PanelPosition::Right, Body)
        .expect("added there");
    assert_eq!(
        panels.set(unknown.with_chrome(PanelChrome::OwnHeader)),
        Err(RegisterError::NotRegistered("ext.headed.other".to_owned()))
    );
    assert_eq!(
        panels.find(KEY).map(ExtensionPanelKind::chrome),
        Some(PanelChrome::Host)
    );
}

/// A copy of the kind taken before `set` draws the registered chrome.
#[test]
fn a_kind_copy_from_before_set_draws_the_registered_chrome() {
    let (host_own, _) = host(Some(PanelChrome::OwnHeader));
    let (_, plain) = host(None);
    assert!(crate::dock::has_own_header(&host_own, PanelKind::Extension(plain)));
    assert!(!crate::dock::has_own_header(&host_own, PanelKind::Projects));
}

/// Docked: the host's title bar names the panel once (and the tab names it
/// once); with its own header the panel's name is on the tab only.
#[test]
fn a_docked_panel_with_its_own_header_has_no_title_bar() {
    let (app, _boot) = Signex::new();
    let name = title(&app);
    let drawn = |chrome| {
        let (host, kind) = host(chrome);
        let dock = dock_with(kind);
        let texts = lay_out_texts(right_region(&dock, &app, &host), REGION);
        assert_eq!(count(&texts, BODY), 1, "the body is drawn: {texts:#?}");
        count(&texts, &name)
    };
    let host_names = drawn(None);
    let own_names = drawn(Some(PanelChrome::OwnHeader));
    assert_eq!(host_names, own_names + 1, "host {host_names}, own {own_names}");
}

/// The close stays reachable when docked: the slim row ends in it.
#[test]
fn a_docked_panel_with_its_own_header_keeps_close_in_the_slim_row() {
    let (app, _boot) = Signex::new();
    let (host, kind) = host(Some(PanelChrome::OwnHeader));
    let dock = dock_with(kind);
    let sent = messages_on_click_at(
        right_region(&dock, &app, &host),
        REGION,
        None,
        last_button(),
    );
    assert!(
        sent.iter()
            .any(|m| matches!(m, DockMessage::ClosePanel(PanelPosition::Right, 0))),
        "{sent:?}"
    );
}

fn floating(kind: ExtensionPanelKind) -> DockArea {
    let mut dock = DockArea::new();
    dock.floating.push(FloatingPanel {
        kind: PanelKind::Extension(kind),
        x: 0.0,
        y: 0.0,
        width: REGION.width,
        height: REGION.height,
        dragging: false,
    });
    dock
}

/// Floating: no title text with its own header, and the slim row is still
/// the drag handle and holds the close.
#[test]
fn a_floating_panel_with_its_own_header_has_no_title_bar_but_drags_and_closes() {
    let (app, _boot) = Signex::new();
    let name = title(&app);
    let card = |chrome| {
        let (host, kind) = host(chrome);
        let dock = floating(kind);
        let ctx = &app.document_view.panel_ctx;
        let element = dock
            .view_floating_panel(0, ctx, &app.library, &host, grid())
            .expect("the card");
        // The element borrows the dock and host: read what is needed here.
        let size = Size::new(REGION.width, REGION.height + 28.0);
        let texts = lay_out_texts(element, size);
        let drag = messages_on_click_at(
            dock.view_floating_panel(0, ctx, &app.library, &host, grid())
                .expect("the card"),
            size,
            None,
            Point::new(8.0, 8.0),
        );
        let close = messages_on_click_at(
            dock.view_floating_panel(0, ctx, &app.library, &host, grid())
                .expect("the card"),
            size,
            None,
            last_button(),
        );
        (count(&texts, &name), count(&texts, BODY), drag, close)
    };
    let (host_names, host_body, host_drag, _) = card(None);
    let (own_names, own_body, own_drag, own_close) = card(Some(PanelChrome::OwnHeader));
    assert_eq!((host_names, own_names), (1, 0));
    assert_eq!((host_body, own_body), (1, 1));
    let drags = |sent: &[DockMessage]| {
        sent.iter()
            .any(|m| matches!(m, DockMessage::StartDragFloating(0)))
    };
    assert!(drags(&host_drag), "{host_drag:?}");
    assert!(drags(&own_drag), "{own_drag:?}");
    assert!(
        own_close
            .iter()
            .any(|m| matches!(m, DockMessage::DockFloating(0))),
        "{own_close:?}"
    );
}
